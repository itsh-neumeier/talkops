//! Provisioned phones (Yealink desk phones and DECT bases), firmware images,
//! ringtones and wallpapers, and the shared phone book with its sections.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgExecutor, PgPool};
use uuid::Uuid;

use crate::crypto::{self, SecretBox};
use crate::error::{CoreError, CoreResult};
use crate::extensions::{CodecProfile, DeviceKind};
use crate::tenant::TenantId;

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Phone {
    pub id: Uuid,
    pub mac: String,
    pub model: String,
    pub name: String,
    /// Programmable keys, see `talkops_provisioning::yealink::LineKey`.
    #[schema(value_type = Vec<Object>)]
    pub line_keys: serde_json::Value,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub last_ip: Option<String>,
    pub last_firmware: Option<String>,
    /// Uploaded ringtone the phone uses (none = the phone's own setting).
    pub ringtone_id: Option<Uuid>,
    /// Uploaded wallpaper the phone shows (none = the phone's own setting).
    pub wallpaper_id: Option<Uuid>,
    /// Phone book sections shown on the phone besides the global contacts.
    pub phonebook_sections: Vec<Uuid>,
    /// Comfort settings of this phone (`{"key_tone": "0"}`); unset keys use
    /// the tenant-wide value, see [`phone_defaults`].
    #[schema(value_type = Object)]
    pub settings: serde_json::Value,
    #[schema(value_type = Object)]
    #[serde(serialize_with = "serialize_provisioning")]
    pub provisioning: serde_json::Value,
}

fn serialize_provisioning<S: serde::Serializer>(
    value: &serde_json::Value,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut value = value.clone();
    for map in ["vendor_settings", "parameters"] {
        if let Some(settings) = value
            .get_mut(map)
            .and_then(serde_json::Value::as_object_mut)
        {
            for secret in settings.values_mut() {
                if secret.as_str().is_some_and(|v| v.starts_with("v1:")) {
                    *secret = serde_json::json!("REDACTED");
                }
            }
        }
    }
    value.serialize(serializer)
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PhoneInput {
    pub mac: String,
    pub model: String,
    pub name: String,
    #[serde(default = "empty_array")]
    #[schema(value_type = Vec<Object>)]
    pub line_keys: serde_json::Value,
    #[serde(default)]
    pub ringtone_id: Option<Uuid>,
    #[serde(default)]
    pub wallpaper_id: Option<Uuid>,
    #[serde(default)]
    pub phonebook_sections: Vec<Uuid>,
    #[serde(default = "empty_object")]
    #[schema(value_type = Object)]
    pub settings: serde_json::Value,
    /// Absent on old clients: keep the saved provisioning overrides on update.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub provisioning: Option<serde_json::Value>,
}

/// Phone book sections a phone can show (remote phone books 3–5; 1 and 2 are
/// the internal and the global phone book).
pub const MAX_PHONE_SECTIONS: usize = 3;

fn empty_array() -> serde_json::Value {
    serde_json::json!([])
}

fn empty_object() -> serde_json::Value {
    serde_json::json!({})
}

/// Comfort settings must be an object of strings (checked against the
/// phone catalog by the API).
pub fn check_settings_shape(settings: &serde_json::Value) -> CoreResult<()> {
    match settings.as_object() {
        Some(map) if map.values().all(|v| v.is_string()) && map.len() <= 100 => Ok(()),
        _ => Err(CoreError::Validation(
            "settings must be an object of strings".into(),
        )),
    }
}

/// Tenant-wide comfort settings for all phones.
pub async fn phone_defaults<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<serde_json::Value> {
    let value: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT phone_settings FROM tenant_settings WHERE tenant_id = $1")
            .bind(tenant)
            .fetch_optional(db)
            .await?;
    Ok(value.unwrap_or_else(empty_object))
}

pub async fn set_phone_defaults<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    settings: &serde_json::Value,
) -> CoreResult<()> {
    check_settings_shape(settings)?;
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, phone_settings) VALUES ($1, $2)
         ON CONFLICT (tenant_id) DO UPDATE SET phone_settings = EXCLUDED.phone_settings",
    )
    .bind(tenant)
    .bind(settings)
    .execute(db)
    .await?;
    Ok(())
}

const PHONE_COLUMNS: &str = "id, mac, model, name, line_keys, last_seen_at, last_ip, last_firmware, \
     ringtone_id, wallpaper_id, phonebook_sections, settings, provisioning";

pub(crate) fn normalize_mac(mac: &str) -> CoreResult<String> {
    let hex: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_lowercase();
    let separators_ok = mac
        .trim()
        .chars()
        .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '-' | '.'));
    if hex.len() != 12 || !separators_ok {
        return Err(CoreError::Validation(
            "MAC address must have 12 hex digits".into(),
        ));
    }
    Ok(hex)
}

fn validate(input: &PhoneInput) -> CoreResult<String> {
    if input.name.trim().is_empty() {
        return Err(CoreError::Validation("name is required".into()));
    }
    if !input.line_keys.is_array() {
        return Err(CoreError::Validation("line_keys must be an array".into()));
    }
    check_settings_shape(&input.settings)?;
    if input
        .provisioning
        .as_ref()
        .is_some_and(|v| !v.is_object() || v.to_string().len() > 65536)
    {
        return Err(CoreError::Validation(
            "invalid provisioning overrides".into(),
        ));
    }
    normalize_mac(&input.mac)
}

/// Checks that the ringtone, wallpaper and phone book sections exist in the
/// tenant; returns the sections without duplicates.
pub async fn check_references(
    conn: &mut sqlx::PgConnection,
    tenant: TenantId,
    input: &PhoneInput,
) -> CoreResult<Vec<Uuid>> {
    for (id, kind) in [
        (input.ringtone_id, MediaKind::Ringtone),
        (input.wallpaper_id, MediaKind::Wallpaper),
    ] {
        if let Some(id) = id {
            let media = get_media(&mut *conn, tenant, id)
                .await
                .map_err(|e| match e {
                    CoreError::NotFound => {
                        CoreError::Validation(format!("unknown {}", kind.as_str()))
                    }
                    e => e,
                })?;
            if media.kind != kind {
                return Err(CoreError::Validation(format!("not a {}", kind.as_str())));
            }
        }
    }
    let mut sections = Vec::new();
    for id in &input.phonebook_sections {
        if !sections.contains(id) {
            sections.push(*id);
        }
    }
    if sections.len() > MAX_PHONE_SECTIONS {
        return Err(CoreError::Validation(format!(
            "at most {MAX_PHONE_SECTIONS} phone book sections per phone"
        )));
    }
    let known: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM phonebook_sections WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant)
    .bind(&sections)
    .fetch_one(&mut *conn)
    .await?;
    if known != sections.len() as i64 {
        return Err(CoreError::Validation("unknown phone book section".into()));
    }
    Ok(sections)
}

pub async fn list<'e>(db: impl PgExecutor<'e>, tenant: TenantId) -> CoreResult<Vec<Phone>> {
    let sql =
        format!("SELECT {PHONE_COLUMNS} FROM phones WHERE tenant_id = $1 ORDER BY lower(name)");
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(db).await?)
}

pub async fn get<'e>(db: impl PgExecutor<'e>, tenant: TenantId, id: Uuid) -> CoreResult<Phone> {
    let sql = format!("SELECT {PHONE_COLUMNS} FROM phones WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(db)
        .await?)
}

/// Looks up a phone by MAC across tenants (provisioning requests).
pub async fn find_by_mac(pool: &PgPool, mac: &str) -> CoreResult<Option<(TenantId, Phone)>> {
    #[derive(FromRow)]
    struct Row {
        tenant_id: TenantId,
        #[sqlx(flatten)]
        phone: Phone,
    }
    let sql = format!("SELECT tenant_id, {PHONE_COLUMNS} FROM phones WHERE mac = $1");
    let row: Option<Row> = sqlx::query_as(&sql).bind(mac).fetch_optional(pool).await?;
    Ok(row.map(|r| (r.tenant_id, r.phone)))
}

pub async fn create(pool: &PgPool, tenant: TenantId, input: &PhoneInput) -> CoreResult<Phone> {
    create_on(&mut *pool.acquire().await?, tenant, input).await
}

/// Create a phone on the caller's transaction connection.
pub async fn create_on(
    conn: &mut sqlx::PgConnection,
    tenant: TenantId,
    input: &PhoneInput,
) -> CoreResult<Phone> {
    let mac = validate(input)?;
    crate::dect::check_phone_mac(&mut *conn, &mac, None).await?;
    let sections = check_references(conn, tenant, input).await?;
    let sql = format!(
        "INSERT INTO phones (tenant_id, mac, model, name, line_keys, ringtone_id, wallpaper_id,
                             phonebook_sections, settings, provisioning)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, COALESCE($10, '{{}}'::jsonb))
         RETURNING {PHONE_COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(mac)
        .bind(input.model.trim())
        .bind(input.name.trim())
        .bind(&input.line_keys)
        .bind(input.ringtone_id)
        .bind(input.wallpaper_id)
        .bind(&sections)
        .bind(&input.settings)
        .bind(&input.provisioning)
        .fetch_one(conn)
        .await?)
}

pub async fn update(
    pool: &PgPool,
    tenant: TenantId,
    id: Uuid,
    input: &PhoneInput,
) -> CoreResult<Phone> {
    let mac = validate(input)?;
    crate::dect::check_phone_mac(pool, &mac, Some(id)).await?;
    let sections = check_references(&mut *pool.acquire().await?, tenant, input).await?;
    let sql = format!(
        "UPDATE phones SET mac = $3, model = $4, name = $5, line_keys = $6, ringtone_id = $7,
             wallpaper_id = $8, phonebook_sections = $9, settings = $10,
             provisioning = COALESCE($11, provisioning), updated_at = now()
         WHERE tenant_id = $1 AND id = $2 RETURNING {PHONE_COLUMNS}"
    );
    let mut tx = pool.begin().await?;
    let phone: Phone = sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .bind(mac)
        .bind(input.model.trim())
        .bind(input.name.trim())
        .bind(&input.line_keys)
        .bind(input.ringtone_id)
        .bind(input.wallpaper_id)
        .bind(&sections)
        .bind(&input.settings)
        .bind(&input.provisioning)
        .fetch_one(&mut *tx)
        .await?;
    // The DECT manager of a multicell system is the phone itself.
    crate::dect::sync_manager_mac(&mut *tx, id, &phone.mac).await?;
    tx.commit().await?;
    Ok(phone)
}

pub async fn delete<'e>(db: impl PgExecutor<'e>, tenant: TenantId, id: Uuid) -> CoreResult<()> {
    let res = sqlx::query("DELETE FROM phones WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

/// Records that a phone contacted the provisioning server.
pub async fn record_seen(
    pool: &PgPool,
    id: Uuid,
    ip: Option<&str>,
    firmware: Option<&str>,
) -> CoreResult<()> {
    sqlx::query(
        "UPDATE phones SET last_seen_at = now(), last_ip = COALESCE($2, last_ip),
                           last_firmware = COALESCE($3, last_firmware)
         WHERE id = $1",
    )
    .bind(id)
    .bind(ip)
    .bind(firmware)
    .execute(pool)
    .await?;
    crate::unifi_changes::handset_fetched(pool, id).await?;
    Ok(())
}

/// Records a SIP registration as contact for the phone that carries the
/// device `sip_username`, if the phone model is one of `models`. Phones that
/// fetch their files outside TalkOps (TFTP) are seen only this way. Returns
/// the number of updated phones.
pub async fn record_registration(
    pool: &PgPool,
    sip_username: &str,
    models: &[&str],
    ip: &str,
    firmware: Option<&str>,
) -> CoreResult<u64> {
    let models: Vec<String> = models.iter().map(|m| (*m).to_owned()).collect();
    Ok(sqlx::query(
        "UPDATE phones p SET last_seen_at = now(), last_ip = $2,
                             last_firmware = COALESCE($3, p.last_firmware)
         FROM devices d
         WHERE d.phone_id = p.id AND lower(d.sip_username) = lower($1) AND p.model = ANY($4)",
    )
    .bind(sip_username)
    .bind(ip)
    .bind(firmware)
    .bind(&models)
    .execute(pool)
    .await?
    .rows_affected())
}

/// Sets (`Some`) or removes (`None`) one comfort setting of a phone and
/// returns the earlier value. The caller checks the value against the
/// catalog.
pub async fn set_setting(
    pool: &PgPool,
    tenant: TenantId,
    id: Uuid,
    key: &str,
    value: Option<&str>,
) -> CoreResult<Option<String>> {
    let mut tx = pool.begin().await?;
    let old: serde_json::Value = sqlx::query_scalar(
        "SELECT settings FROM phones WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CoreError::NotFound)?;
    sqlx::query(
        "UPDATE phones SET settings = CASE WHEN $4::text IS NULL THEN settings - $3
             ELSE jsonb_set(settings, ARRAY[$3], to_jsonb($4::text)) END
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(key)
    .bind(value)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(old
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned))
}

/// A SIP account placed on a phone, with everything needed for its config.
#[derive(Debug, Clone, FromRow)]
pub struct PhoneAccount {
    pub account_index: i16,
    pub device_id: Uuid,
    pub device_name: String,
    pub sip_username: String,
    pub sip_password_enc: String,
    pub extension_id: Uuid,
    pub extension_number: String,
    pub display_name: String,
    /// Label set for the account on the phone (empty = extension number).
    pub phone_label: String,
    /// Display name set for the account on the phone (empty = `display_name`).
    pub phone_display_name: String,
    pub kind: DeviceKind,
    pub codec_profile: Option<CodecProfile>,
}

impl PhoneAccount {
    /// The codec profile in use for the account's device.
    pub fn effective_codec_profile(&self) -> CodecProfile {
        CodecProfile::effective(self.kind, self.codec_profile)
    }

    /// Label the phone shows for the account.
    pub fn label(&self) -> &str {
        if self.phone_label.is_empty() {
            &self.extension_number
        } else {
            &self.phone_label
        }
    }

    /// Caller name the phone sends for the account.
    pub fn caller_name(&self) -> &str {
        if self.phone_display_name.is_empty() {
            &self.display_name
        } else {
            &self.phone_display_name
        }
    }
}

/// Enabled devices of enabled extensions placed on the phone.
pub async fn accounts(pool: &PgPool, phone: Uuid) -> CoreResult<Vec<PhoneAccount>> {
    Ok(sqlx::query_as(
        "SELECT d.account_index, d.id AS device_id, d.name AS device_name, d.sip_username, d.sip_password_enc,
                e.id AS extension_id, e.number AS extension_number, e.display_name,
                d.phone_label, d.phone_display_name, d.kind, d.codec_profile
         FROM devices d JOIN extensions e ON e.id = d.extension_id
         WHERE d.phone_id = $1 AND d.account_index IS NOT NULL AND d.enabled AND e.enabled
         ORDER BY d.account_index",
    )
    .bind(phone)
    .fetch_all(pool)
    .await?)
}

/// Extensions placed on the tenant's phones: (phone id, number, name), in
/// account order (for the phone list).
pub async fn assigned_extensions<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<Vec<(Uuid, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT d.phone_id, e.number, e.display_name
         FROM devices d JOIN extensions e ON e.id = d.extension_id
         WHERE e.tenant_id = $1 AND d.phone_id IS NOT NULL
         ORDER BY d.phone_id, d.account_index",
    )
    .bind(tenant)
    .fetch_all(db)
    .await?)
}

/// SIP usernames of all devices on the phone (resync via check-sync).
pub async fn device_usernames(pool: &PgPool, phone: Uuid) -> CoreResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT sip_username FROM devices WHERE phone_id = $1 ORDER BY account_index",
    )
    .bind(phone)
    .fetch_all(pool)
    .await?)
}

// --- provisioning credentials --------------------------------------------------

/// Credentials phones use to fetch configuration, and the phones' admin password.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ProvisioningSecrets {
    pub username: String,
    pub password: String,
    pub phone_admin_password: String,
}

/// Returns the provisioning secrets, generating missing ones (or all of them
/// when `regenerate` is set).
pub async fn provisioning_secrets(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    regenerate: bool,
) -> CoreResult<ProvisioningSecrets> {
    let (username, password_enc, admin_enc): (String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT provisioning_username, provisioning_password_enc, phone_admin_password_enc
         FROM tenant_settings WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(pool)
        .await?;
    let decrypt = |enc: Option<String>| -> CoreResult<Option<String>> {
        enc.filter(|_| !regenerate)
            .map(|e| secrets.decrypt(&e))
            .transpose()
            .map_err(Into::into)
    };
    let (password, admin) = match (decrypt(password_enc)?, decrypt(admin_enc)?) {
        (Some(p), Some(a)) => (p, a),
        (p, a) => {
            let p = p.map_or_else(|| crypto::random_password(24), Ok)?;
            let a = a.map_or_else(|| crypto::random_password(16), Ok)?;
            sqlx::query(
                "UPDATE tenant_settings SET provisioning_password_enc = $2, phone_admin_password_enc = $3
                 WHERE tenant_id = $1",
            )
            .bind(tenant)
            .bind(secrets.encrypt(&p)?)
            .bind(secrets.encrypt(&a)?)
            .execute(pool)
            .await?;
            (p, a)
        }
    };
    Ok(ProvisioningSecrets {
        username,
        password,
        phone_admin_password: admin,
    })
}

// --- firmware ------------------------------------------------------------------

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Firmware {
    pub id: Uuid,
    pub model: String,
    pub filename: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub active: bool,
    pub uploaded_at: DateTime<Utc>,
}

const FW_COLUMNS: &str = "id, model, filename, size_bytes, sha256, active, uploaded_at";

pub async fn list_firmware<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<Vec<Firmware>> {
    let sql = format!(
        "SELECT {FW_COLUMNS} FROM firmware WHERE tenant_id = $1 ORDER BY model, uploaded_at DESC"
    );
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(db).await?)
}

pub async fn get_firmware<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<Firmware> {
    let sql = format!("SELECT {FW_COLUMNS} FROM firmware WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(db)
        .await?)
}

pub async fn create_firmware<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
    model: &str,
    filename: &str,
    size_bytes: i64,
    sha256: &str,
) -> CoreResult<Firmware> {
    let sql = format!(
        "INSERT INTO firmware (id, tenant_id, model, filename, size_bytes, sha256) VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {FW_COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(id)
        .bind(tenant)
        .bind(model)
        .bind(filename)
        .bind(size_bytes)
        .bind(sha256)
        .fetch_one(db)
        .await?)
}

/// Makes `id` the active image of its model (or deactivates it).
pub async fn set_firmware_active(
    pool: &PgPool,
    tenant: TenantId,
    id: Uuid,
    active: bool,
) -> CoreResult<Firmware> {
    let mut tx = pool.begin().await?;
    let fw = get_firmware(&mut *tx, tenant, id).await?;
    if active {
        sqlx::query(
            "UPDATE firmware SET active = false WHERE tenant_id = $1 AND model = $2 AND active",
        )
        .bind(tenant)
        .bind(&fw.model)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE firmware SET active = $3 WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .bind(active)
        .execute(&mut *tx)
        .await?;
    let fw = get_firmware(&mut *tx, tenant, id).await?;
    tx.commit().await?;
    Ok(fw)
}

pub async fn active_firmware<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    model: &str,
) -> CoreResult<Option<Firmware>> {
    let sql =
        format!("SELECT {FW_COLUMNS} FROM firmware WHERE tenant_id = $1 AND model = $2 AND active");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(model)
        .fetch_optional(db)
        .await?)
}

pub async fn delete_firmware<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<()> {
    let res = sqlx::query("DELETE FROM firmware WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

// --- ringtones and wallpapers ------------------------------------------------

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "phone_media_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Ringtone,
    Wallpaper,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Ringtone => "ringtone",
            MediaKind::Wallpaper => "wallpaper",
        }
    }
}

/// An uploaded ringtone or wallpaper.
#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct PhoneMedia {
    pub id: Uuid,
    pub kind: MediaKind,
    /// Name shown in TalkOps.
    pub name: String,
    /// File name on the phone (`talkops-<id>.wav` / `.jpg` / `.png`).
    pub filename: String,
    pub size_bytes: i64,
    pub uploaded_at: DateTime<Utc>,
}

const MEDIA_COLUMNS: &str = "id, kind, name, filename, size_bytes, uploaded_at";

pub async fn list_media<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<Vec<PhoneMedia>> {
    let sql = format!(
        "SELECT {MEDIA_COLUMNS} FROM phone_media WHERE tenant_id = $1 ORDER BY kind, lower(name)"
    );
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(db).await?)
}

pub async fn get_media<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<PhoneMedia> {
    let sql = format!("SELECT {MEDIA_COLUMNS} FROM phone_media WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(db)
        .await?)
}

pub async fn create_media<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
    kind: MediaKind,
    name: &str,
    filename: &str,
    size_bytes: i64,
) -> CoreResult<PhoneMedia> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(CoreError::Validation("name: 1-64 characters".into()));
    }
    let sql = format!(
        "INSERT INTO phone_media (id, tenant_id, kind, name, filename, size_bytes)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {MEDIA_COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(id)
        .bind(tenant)
        .bind(kind)
        .bind(name)
        .bind(filename)
        .bind(size_bytes)
        .fetch_one(db)
        .await?)
}

/// Deletes a ringtone or wallpaper; phones using it fall back to their own
/// setting.
pub async fn delete_media<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<()> {
    let res = sqlx::query("DELETE FROM phone_media WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

// --- phone book sections --------------------------------------------------------

/// A phone book section: its contacts appear only on the phones it is
/// assigned to.
#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct PhonebookSection {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SectionInput {
    pub name: String,
}

fn section_name(input: &SectionInput) -> CoreResult<&str> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 32 {
        return Err(CoreError::Validation("name: 1-32 characters".into()));
    }
    Ok(name)
}

pub async fn list_sections<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<Vec<PhonebookSection>> {
    Ok(sqlx::query_as(
        "SELECT id, name FROM phonebook_sections WHERE tenant_id = $1 ORDER BY lower(name)",
    )
    .bind(tenant)
    .fetch_all(db)
    .await?)
}

pub async fn get_section<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<PhonebookSection> {
    Ok(
        sqlx::query_as("SELECT id, name FROM phonebook_sections WHERE tenant_id = $1 AND id = $2")
            .bind(tenant)
            .bind(id)
            .fetch_one(db)
            .await?,
    )
}

pub async fn create_section<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    input: &SectionInput,
) -> CoreResult<PhonebookSection> {
    Ok(sqlx::query_as(
        "INSERT INTO phonebook_sections (tenant_id, name) VALUES ($1, $2) RETURNING id, name",
    )
    .bind(tenant)
    .bind(section_name(input)?)
    .fetch_one(db)
    .await?)
}

pub async fn update_section<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
    input: &SectionInput,
) -> CoreResult<PhonebookSection> {
    Ok(sqlx::query_as(
        "UPDATE phonebook_sections SET name = $3 WHERE tenant_id = $1 AND id = $2
         RETURNING id, name",
    )
    .bind(tenant)
    .bind(id)
    .bind(section_name(input)?)
    .fetch_one(db)
    .await?)
}

/// Deletes a section with its contacts and removes it from all phones and
/// handsets.
pub async fn delete_section(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE phones SET phonebook_sections = array_remove(phonebook_sections, $2)
         WHERE tenant_id = $1 AND $2 = ANY(phonebook_sections)",
    )
    .bind(tenant)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE dect_handsets SET phonebook_sections = array_remove(phonebook_sections, $2)
         WHERE tenant_id = $1 AND $2 = ANY(phonebook_sections)",
    )
    .bind(tenant)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let res = sqlx::query("DELETE FROM phonebook_sections WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

// --- contacts -------------------------------------------------------------------

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Contact {
    pub id: Uuid,
    pub name: String,
    pub first_name: String,
    pub last_name: String,
    pub company: String,
    pub phone_work: String,
    pub phone_mobile: String,
    pub phone_other: String,
    /// Phone book section; none = global (shown on every phone).
    pub section_id: Option<Uuid>,
}

impl Contact {
    /// The same label used by the shared phonebook and live call overview.
    pub fn display_name(&self) -> String {
        let name = combined_name(&self.first_name, &self.last_name, &self.name);
        if self.company.is_empty() || name.is_empty() {
            format!("{}{}", name, self.company)
        } else {
            format!("{} ({})", name, self.company)
        }
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ContactInput {
    /// Legacy combined name. Used when separate names are omitted.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub first_name: Option<String>,
    #[serde(default)]
    pub last_name: Option<String>,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub phone_work: String,
    #[serde(default)]
    pub phone_mobile: String,
    #[serde(default)]
    pub phone_other: String,
    #[serde(default)]
    pub section_id: Option<Uuid>,
}

const CONTACT_COLUMNS: &str =
    "id, name, first_name, last_name, company, phone_work, phone_mobile, phone_other, section_id";

/// Best-effort conversion of old labels. A comma explicitly means last, first.
/// Without a comma, the first word is the given name and the rest the surname.
/// Single labels stay in the surname field. The migration uses the same rules.
pub fn split_contact_name(name: &str) -> (String, String) {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((last, first)) = name.split_once(',') {
        return (first.trim().to_owned(), last.trim().to_owned());
    }
    match name.split_once(' ') {
        Some((first, last)) => (first.to_owned(), last.to_owned()),
        None => (String::new(), name),
    }
}

fn combined_name(first: &str, last: &str, fallback: &str) -> String {
    let name = [first.trim(), last.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        fallback.trim().to_owned()
    } else {
        name
    }
}

impl ContactInput {
    pub(crate) fn names(&self) -> (String, String, String) {
        if self.first_name.is_some() || self.last_name.is_some() {
            let first = self
                .first_name
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_owned();
            let last = self
                .last_name
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_owned();
            // Explicit empty fields must not resurrect the old label on an edit.
            let name = combined_name(&first, &last, "");
            (name, first, last)
        } else {
            let (first, last) = split_contact_name(&self.name);
            (self.name.trim().to_owned(), first, last)
        }
    }
}

fn clean_number(n: &str) -> CoreResult<String> {
    let n = n.trim();
    // "+49 (0)89 …": the trunk prefix in brackets does not belong to the number.
    let without_trunk_zero = if n.starts_with('+') {
        n.replacen("(0)", "", 1)
    } else {
        n.to_owned()
    };
    let cleaned: String = without_trunk_zero
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '-' | '/' | '.' | '(' | ')'))
        .collect();
    if cleaned.starts_with("**") {
        return crate::numbering::explicit_internal_number(&cleaned)
            .map(|_| cleaned.clone())
            .ok_or_else(|| CoreError::Validation(format!("invalid internal phone number `{n}`")));
    }
    let digits = cleaned.strip_prefix('+').unwrap_or(&cleaned);
    if !cleaned.is_empty() && (!digits.bytes().all(|b| b.is_ascii_digit()) || digits.len() > 20) {
        return Err(CoreError::Validation(format!("invalid phone number `{n}`")));
    }
    Ok(cleaned)
}

pub(crate) fn validate_contact(c: &ContactInput) -> CoreResult<[String; 3]> {
    let (name, first, last) = c.names();
    if name.is_empty() {
        return Err(CoreError::Validation("name is required".into()));
    }
    if [&name, &first, &last, &c.company]
        .iter()
        .any(|s| s.trim().chars().count() > 100)
    {
        return Err(CoreError::Validation(
            "name and company: at most 100 characters".into(),
        ));
    }
    let numbers = [
        clean_number(&c.phone_work)?,
        clean_number(&c.phone_mobile)?,
        clean_number(&c.phone_other)?,
    ];
    if numbers.iter().all(String::is_empty) {
        return Err(CoreError::Validation(
            "at least one number is required".into(),
        ));
    }
    Ok(numbers)
}

pub async fn list_contacts<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
) -> CoreResult<Vec<Contact>> {
    let sql =
        format!("SELECT {CONTACT_COLUMNS} FROM contacts WHERE tenant_id = $1 ORDER BY lower(name)");
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(db).await?)
}

/// Contacts of one section, or the global contacts (`None`).
pub async fn list_contacts_in<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    section: Option<Uuid>,
) -> CoreResult<Vec<Contact>> {
    let sql = format!(
        "SELECT {CONTACT_COLUMNS} FROM contacts
         WHERE tenant_id = $1 AND section_id IS NOT DISTINCT FROM $2 ORDER BY lower(name)"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(section)
        .fetch_all(db)
        .await?)
}

/// Name of the phone book entry with this number (E.164), if any. Entries
/// are compared after normalizing with the tenant's dial plan.
pub async fn contact_name<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    e164: &str,
    dial_plan: &crate::dialing::DialPlanSettings,
) -> CoreResult<Option<String>> {
    let contacts = list_contacts(db, tenant).await?;
    Ok(contacts.into_iter().find_map(|c| {
        [&c.phone_work, &c.phone_mobile, &c.phone_other]
            .into_iter()
            .filter(|n| !n.is_empty())
            .any(|n| dial_plan.normalize_incoming(n).as_deref() == Some(e164))
            .then_some(c.name)
    }))
}

async fn check_section(pool: &PgPool, tenant: TenantId, section: Option<Uuid>) -> CoreResult<()> {
    if let Some(id) = section {
        get_section(pool, tenant, id).await.map_err(|e| match e {
            CoreError::NotFound => CoreError::Validation("unknown phone book section".into()),
            e => e,
        })?;
    }
    Ok(())
}

pub async fn create_contact(
    pool: &PgPool,
    tenant: TenantId,
    c: &ContactInput,
) -> CoreResult<Contact> {
    let numbers = validate_contact(c)?;
    check_section(pool, tenant, c.section_id).await?;
    insert_contact(pool, tenant, c, &numbers).await
}

pub async fn update_contact(
    pool: &PgPool,
    tenant: TenantId,
    id: Uuid,
    c: &ContactInput,
) -> CoreResult<Contact> {
    let numbers = validate_contact(c)?;
    check_section(pool, tenant, c.section_id).await?;
    write_contact(pool, tenant, id, c, &numbers).await
}

/// Inserts a contact that passed [`validate_contact`] (`numbers` is its result).
pub(crate) async fn insert_contact<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    c: &ContactInput,
    [work, mobile, other]: &[String; 3],
) -> CoreResult<Contact> {
    let sql = format!(
        "INSERT INTO contacts (tenant_id, name, company, phone_work, phone_mobile, phone_other, section_id, first_name, last_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {CONTACT_COLUMNS}"
    );
    let (name, first, last) = c.names();
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(name)
        .bind(c.company.trim())
        .bind(work)
        .bind(mobile)
        .bind(other)
        .bind(c.section_id)
        .bind(first)
        .bind(last)
        .fetch_one(db)
        .await?)
}

/// Overwrites a contact with values that passed [`validate_contact`].
pub(crate) async fn write_contact<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
    c: &ContactInput,
    [work, mobile, other]: &[String; 3],
) -> CoreResult<Contact> {
    let sql = format!(
        "UPDATE contacts SET name = $3, company = $4, phone_work = $5, phone_mobile = $6, phone_other = $7,
             section_id = $8, first_name = $9, last_name = $10, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 RETURNING {CONTACT_COLUMNS}"
    );
    let (name, first, last) = c.names();
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .bind(name)
        .bind(c.company.trim())
        .bind(work)
        .bind(mobile)
        .bind(other)
        .bind(c.section_id)
        .bind(first)
        .bind(last)
        .fetch_one(db)
        .await?)
}

/// The contact with this name (case-insensitive) in a section or the global
/// phone book.
pub(crate) async fn find_contact<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    name: &str,
    section: Option<Uuid>,
) -> CoreResult<Option<Contact>> {
    let sql = format!(
        "SELECT {CONTACT_COLUMNS} FROM contacts
         WHERE tenant_id = $1
             AND (lower(name) = lower($2) OR lower(concat_ws(' ', nullif(first_name, ''), nullif(last_name, ''))) = lower($2))
             AND section_id IS NOT DISTINCT FROM $3
         ORDER BY id LIMIT 1"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(name)
        .bind(section)
        .fetch_optional(db)
        .await?)
}

pub async fn delete_contact<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<()> {
    let res = sqlx::query("DELETE FROM contacts WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}
