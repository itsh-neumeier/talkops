//! Sealed Gigaset policies and system-scoped assets. No device acknowledgement is inferred.
use crate::{
    crypto::SecretBox,
    error::{CoreError, CoreResult},
    tenant::TenantId,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub const MAX_ASSET: usize = 64 * 1024 * 1024;
#[derive(Serialize)]
pub struct Policy {
    pub revision: i64,
    pub policy: Value,
    pub downloaded: Value,
}

pub async fn get(
    db: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    phone: Option<Uuid>,
) -> CoreResult<Policy> {
    let row: Option<(i64, String, Value)> = sqlx::query_as("SELECT revision, policy_enc, downloaded FROM gigaset_policies WHERE tenant_id=$1 AND phone_id IS NOT DISTINCT FROM $2")
        .bind(tenant).bind(phone).fetch_optional(db).await?;
    match row {
        None => Ok(Policy {
            revision: 0,
            policy: json!({}),
            downloaded: json!({}),
        }),
        Some((revision, enc, downloaded)) => Ok(Policy {
            revision,
            policy: serde_json::from_str(&secrets.decrypt(&enc)?)
                .map_err(|_| CoreError::Validation("invalid stored Gigaset policy".into()))?,
            downloaded,
        }),
    }
}

/// The tenant lock serializes create/update and quota checks, including the first policy write.
pub async fn save(
    db: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    phone: Option<Uuid>,
    expected: i64,
    policy: &Value,
) -> CoreResult<Policy> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM tenants WHERE id=$1 FOR UPDATE")
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await?;
    if let Some(phone) = phone {
        sqlx::query("SELECT id FROM phones WHERE tenant_id=$1 AND id=$2 FOR UPDATE")
            .bind(tenant)
            .bind(phone)
            .fetch_one(&mut *tx)
            .await?;
    }
    if let Some(phone) = phone {
        let refs = asset_references(policy)?;
        let existing: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM gigaset_assets WHERE tenant_id=$1 AND phone_id=$2 AND id=ANY($3)",
        )
        .bind(tenant)
        .bind(phone)
        .bind(&refs)
        .fetch_all(&mut *tx)
        .await?;
        if refs.iter().any(|id| !existing.contains(id)) {
            return Err(CoreError::Validation(
                "Gigaset policy references a missing system asset".into(),
            ));
        }
    }
    let old: Option<(i64, String)> = sqlx::query_as("SELECT revision, policy_enc FROM gigaset_policies WHERE tenant_id=$1 AND phone_id IS NOT DISTINCT FROM $2")
        .bind(tenant).bind(phone).fetch_optional(&mut *tx).await?;
    let revision = old.as_ref().map_or(0, |v| v.0);
    if revision != expected {
        return Err(CoreError::Conflict(
            "Gigaset policy changed; reload before saving".into(),
        ));
    }
    let serialized = serde_json::to_string(policy)
        .map_err(|_| CoreError::Validation("invalid policy".into()))?;
    let changed = match old {
        Some((_, enc)) => secrets.decrypt(&enc)? != serialized,
        None => true,
    };
    if changed {
        let enc = secrets.encrypt(&serialized)?;
        sqlx::query("INSERT INTO gigaset_policies (tenant_id, phone_id, revision, policy_enc) VALUES ($1,$2,$3,$4) ON CONFLICT (tenant_id,phone_id) DO UPDATE SET revision=EXCLUDED.revision, policy_enc=EXCLUDED.policy_enc, updated_at=now()")
            .bind(tenant).bind(phone).bind(revision + 1).bind(enc).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    get(db, secrets, tenant, phone).await
}

pub async fn record_download(
    db: &PgPool,
    tenant: TenantId,
    phone: Uuid,
    artifact: &str,
    revision: i64,
    defaults_revision: i64,
) -> CoreResult<()> {
    sqlx::query("UPDATE gigaset_policies SET downloaded=jsonb_set(downloaded,ARRAY[$3],jsonb_build_object('revision',$4::bigint,'defaults_revision',$5::bigint,'at',now()),true) WHERE tenant_id=$1 AND phone_id=$2 AND revision=$4")
        .bind(tenant).bind(phone).bind(artifact).bind(revision).bind(defaults_revision).execute(db).await?;
    Ok(())
}

#[derive(Serialize, FromRow)]
pub struct Asset {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub model: String,
    pub version: String,
    pub size: i64,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
}
const COLUMNS: &str = "id,name,kind,model,version,size,sha256,created_at";
pub async fn assets(db: &PgPool, tenant: TenantId, phone: Uuid) -> CoreResult<Vec<Asset>> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM gigaset_assets WHERE tenant_id=$1 AND phone_id=$2 ORDER BY created_at,id"))
        .bind(tenant).bind(phone).fetch_all(db).await?)
}

pub struct NewAsset<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub model: &'a str,
    pub version: &'a str,
    pub bytes: &'a [u8],
}
pub async fn add_asset(
    db: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    phone: Uuid,
    input: NewAsset<'_>,
) -> CoreResult<Asset> {
    let NewAsset {
        name,
        kind,
        model,
        version,
        bytes,
    } = input;
    if bytes.is_empty()
        || bytes.len() > MAX_ASSET
        || !matches!(kind, "firmware" | "certificate" | "private_key")
        || [name, model, version]
            .iter()
            .any(|v| v.len() > 128 || v.chars().any(char::is_control))
        || name.is_empty()
    {
        return Err(CoreError::Validation("invalid Gigaset asset".into()));
    }
    if kind != "firmware" {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| CoreError::Validation("certificate/key must use PEM".into()))?;
        if bytes.len() > 1024 * 1024
            || !text.contains("-----BEGIN ")
            || (kind == "certificate" && !text.contains("BEGIN CERTIFICATE"))
            || (kind == "private_key" && !text.contains("PRIVATE KEY-----"))
        {
            return Err(CoreError::Validation("invalid PEM asset".into()));
        }
    }
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM tenants WHERE id=$1 FOR UPDATE")
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("SELECT id FROM phones WHERE tenant_id=$1 AND id=$2 FOR UPDATE")
        .bind(tenant)
        .bind(phone)
        .fetch_one(&mut *tx)
        .await?;
    let (total,count): (i64,i64)=sqlx::query_as("SELECT COALESCE(sum(size),0)::bigint,count(*) FROM gigaset_assets WHERE tenant_id=$1 AND phone_id=$2").bind(tenant).bind(phone).fetch_one(&mut *tx).await?;
    if total + bytes.len() as i64 > 256 * 1024 * 1024 || count >= 32 {
        return Err(CoreError::Validation("Gigaset asset quota exceeded".into()));
    }
    let enc = secrets.encrypt(&STANDARD.encode(bytes))?;
    let row=sqlx::query_as(&format!("INSERT INTO gigaset_assets (tenant_id,phone_id,name,kind,model,version,size,sha256,content_enc) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {COLUMNS}"))
        .bind(tenant).bind(phone).bind(name).bind(kind).bind(model).bind(version).bind(bytes.len() as i64).bind(hex::encode(Sha256::digest(bytes))).bind(enc).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(row)
}
pub async fn asset_bytes(
    db: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    phone: Uuid,
    id: Uuid,
) -> CoreResult<Vec<u8>> {
    let enc: String = sqlx::query_scalar(
        "SELECT content_enc FROM gigaset_assets WHERE tenant_id=$1 AND phone_id=$2 AND id=$3",
    )
    .bind(tenant)
    .bind(phone)
    .bind(id)
    .fetch_one(db)
    .await?;
    STANDARD
        .decode(secrets.decrypt(&enc)?)
        .map_err(|_| CoreError::Validation("invalid stored asset".into()))
}
fn asset_references(policy: &Value) -> CoreResult<Vec<Uuid>> {
    let mut ids = Vec::new();
    if let Some(ca) = policy["ca_certificates"].as_array() {
        ids.extend(ca.iter().filter_map(Value::as_str));
    }
    if !policy["client_certificate"].is_null() {
        for key in ["certificate", "key"] {
            if let Some(id) = policy["client_certificate"][key].as_str() {
                ids.push(id);
            }
        }
    }
    if let Some(windows) = policy["update_windows"].as_array() {
        ids.extend(windows.iter().filter_map(|w| w["asset_id"].as_str()));
    }
    ids.into_iter()
        .map(|id| {
            Uuid::parse_str(id)
                .map_err(|_| CoreError::Validation("invalid Gigaset asset ID".into()))
        })
        .collect()
}
pub async fn delete_asset(
    db: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    phone: Uuid,
    id: Uuid,
) -> CoreResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM tenants WHERE id=$1 FOR UPDATE")
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await?;
    let policy: Option<String> = sqlx::query_scalar(
        "SELECT policy_enc FROM gigaset_policies WHERE tenant_id=$1 AND phone_id=$2",
    )
    .bind(tenant)
    .bind(phone)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(enc) = policy {
        let policy: Value = serde_json::from_str(&secrets.decrypt(&enc)?)
            .map_err(|_| CoreError::Validation("invalid stored Gigaset policy".into()))?;
        if asset_references(&policy)?.contains(&id) {
            return Err(CoreError::Validation(
                "remove the asset assignment before deletion".into(),
            ));
        }
    }
    if sqlx::query("DELETE FROM gigaset_assets WHERE tenant_id=$1 AND phone_id=$2 AND id=$3")
        .bind(tenant)
        .bind(phone)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 0
    {
        return Err(CoreError::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

/// Documented device encoding, retained only for interoperability with the web UI.
pub fn admin_password(value: &str) -> String {
    use sha1::{Digest, Sha1};
    hex::encode(Sha1::digest(value.as_bytes()))
}
