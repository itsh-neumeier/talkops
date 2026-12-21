//! DECT systems with several base stations and IPUI-registered handsets
//! (Gigaset N670 IP PRO, ADR 0054).
//!
//! A DECT system is a phone row. Its cells are the base stations. Exactly one
//! cell has the role `manager` (the DECT manager, DM); its MAC is the MAC of
//! the phone, because only the DM fetches the provisioning file. A handset is
//! the registration data (IPUI, access code) of a device that is placed on
//! the system.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgExecutor, PgPool};
use uuid::Uuid;

use crate::crypto::{self, SecretBox};
use crate::error::{CoreError, CoreResult};
use crate::phones::normalize_mac;
use crate::tenant::TenantId;

/// Role of a base station in its DECT system.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "dect_cell_role", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum CellRole {
    /// Integrator + DECT manager + base: fetches the configuration of the system.
    Manager,
    /// Base station only: gets its settings from the DECT manager.
    Base,
}

/// A base station (cell) of a DECT system.
#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct DectCell {
    pub id: Uuid,
    pub mac: String,
    pub name: String,
    pub role: CellRole,
    /// Cluster 1-10.
    pub cluster: i16,
    /// Synchronization level 0-15 (1 = synchronization source).
    pub sync_level: i16,
    /// The cell gives the LAN synchronization clock.
    pub sync_lan_master: bool,
    pub active: bool,
}

/// A base station as the administrator enters it.
#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CellInput {
    pub mac: String,
    #[serde(default)]
    pub name: String,
    pub role: CellRole,
    #[serde(default = "one")]
    pub cluster: i16,
    #[serde(default = "one")]
    pub sync_level: i16,
    #[serde(default)]
    pub sync_lan_master: bool,
    #[serde(default = "yes")]
    pub active: bool,
}

fn one() -> i16 {
    1
}
fn yes() -> bool {
    true
}

const CELL_COLUMNS: &str = "id, mac, name, role, cluster, sync_level, sync_lan_master, active";

/// Cells of a system: the DECT manager first, then by name and MAC.
pub async fn cells<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    phone: Uuid,
) -> CoreResult<Vec<DectCell>> {
    let sql = format!(
        "SELECT {CELL_COLUMNS} FROM dect_cells WHERE tenant_id = $1 AND phone_id = $2
         ORDER BY role, lower(name), mac"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(phone)
        .fetch_all(db)
        .await?)
}

/// SIP accounts of a base in the role "All in one + internal telephony"
/// (`trunk_0000` to `trunk_0007`).
pub const INTERNAL_TELEPHONY_ACCOUNTS: i16 = 8;

fn check_internal_account(index: Option<i16>) -> CoreResult<()> {
    if index.is_some_and(|i| i > INTERNAL_TELEPHONY_ACCOUNTS) {
        return Err(CoreError::Validation(format!(
            "a base with internal telephony supports only accounts 1 to {INTERNAL_TELEPHONY_ACCOUNTS}"
        )));
    }
    Ok(())
}

/// `true` if the base has the role "All in one + internal telephony".
pub async fn internal_telephony<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    phone: Uuid,
) -> CoreResult<bool> {
    sqlx::query_scalar(
        "SELECT dect_internal_telephony FROM phones WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(phone)
    .fetch_optional(db)
    .await?
    .ok_or(CoreError::NotFound)
}

/// Records the role of the base. This does not change the role on the device.
pub async fn set_internal_telephony(
    pool: &PgPool,
    tenant: TenantId,
    phone: Uuid,
    enabled: bool,
) -> CoreResult<()> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE phones SET dect_internal_telephony = $3, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(phone)
    .bind(enabled)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    if enabled {
        if cells(&mut *tx, tenant, phone).await?.len() > 1 {
            return Err(CoreError::Validation(
                "a base with internal telephony cannot have more base stations".into(),
            ));
        }
        for handset in handsets(&mut *tx, tenant, phone).await? {
            check_internal_account(handset.account_index)?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Checks a cell list and returns it with normalized MACs.
pub fn validate_cells(inputs: &[CellInput], max_cells: usize) -> CoreResult<Vec<CellInput>> {
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    if inputs.len() > max_cells {
        return Err(CoreError::Validation(format!(
            "this system supports at most {max_cells} base stations"
        )));
    }
    if inputs
        .iter()
        .filter(|c| c.role == CellRole::Manager)
        .count()
        != 1
    {
        return Err(CoreError::Validation(
            "exactly one base station must be the DECT manager".into(),
        ));
    }
    if inputs.iter().filter(|c| c.sync_lan_master).count() > 1 {
        return Err(CoreError::Validation(
            "only one base station can be the LAN synchronization master".into(),
        ));
    }
    let mut out: Vec<CellInput> = Vec::with_capacity(inputs.len());
    for input in inputs {
        let mac = normalize_mac(&input.mac)?;
        if out.iter().any(|c| c.mac == mac) {
            return Err(CoreError::Validation(format!(
                "base station {mac} is listed twice"
            )));
        }
        let name = input.name.trim();
        if name.chars().count() > 32 || name.chars().any(char::is_control) {
            return Err(CoreError::Validation(
                "base station names have at most 32 printable characters".into(),
            ));
        }
        if !(1..=10).contains(&input.cluster) || !(0..=15).contains(&input.sync_level) {
            return Err(CoreError::Validation(
                "cluster must be 1-10 and synchronization level 0-15".into(),
            ));
        }
        out.push(CellInput {
            mac,
            name: name.to_owned(),
            ..input.clone()
        });
    }
    Ok(out)
}

/// Replaces the cells of a system in one transaction. When the DECT manager
/// changes, the phone gets the MAC of the new manager: only the manager
/// fetches the configuration. An empty list makes the phone a single cell.
/// Returns the new cells and the MAC of the phone.
pub async fn replace_cells(
    pool: &PgPool,
    tenant: TenantId,
    phone: Uuid,
    inputs: &[CellInput],
    max_cells: usize,
) -> CoreResult<(Vec<DectCell>, String)> {
    let cells_in = validate_cells(inputs, max_cells)?;
    let mut tx = pool.begin().await?;
    let mut mac: String =
        sqlx::query_scalar("SELECT mac FROM phones WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
            .bind(tenant)
            .bind(phone)
            .fetch_one(&mut *tx)
            .await?;
    if cells_in.len() > 1 && internal_telephony(&mut *tx, tenant, phone).await? {
        return Err(CoreError::Validation(
            "a base with internal telephony cannot have more base stations".into(),
        ));
    }
    let macs: Vec<String> = cells_in.iter().map(|c| c.mac.clone()).collect();
    let foreign: Option<String> =
        sqlx::query_scalar("SELECT mac FROM phones WHERE mac = ANY($1) AND id <> $2 LIMIT 1")
            .bind(&macs)
            .bind(phone)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(foreign) = foreign {
        return Err(CoreError::Conflict(format!(
            "MAC {foreign} belongs to another phone"
        )));
    }
    sqlx::query("DELETE FROM dect_cells WHERE tenant_id = $1 AND phone_id = $2")
        .bind(tenant)
        .bind(phone)
        .execute(&mut *tx)
        .await?;
    if let Some(manager) = cells_in.iter().find(|c| c.role == CellRole::Manager)
        && manager.mac != mac
    {
        sqlx::query(
            "UPDATE phones SET mac = $3, updated_at = now() WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(phone)
        .bind(&manager.mac)
        .execute(&mut *tx)
        .await?;
        mac = manager.mac.clone();
    }
    for c in &cells_in {
        sqlx::query(
            "INSERT INTO dect_cells (tenant_id, phone_id, mac, name, role, cluster, sync_level,
                                     sync_lan_master, active)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(tenant)
        .bind(phone)
        .bind(&c.mac)
        .bind(&c.name)
        .bind(c.role)
        .bind(c.cluster)
        .bind(c.sync_level)
        .bind(c.sync_lan_master)
        .bind(c.active)
        .execute(&mut *tx)
        .await?;
    }
    let result = cells(&mut *tx, tenant, phone).await?;
    tx.commit().await?;
    Ok((result, mac))
}

/// Rejects a phone MAC that is a base station of another system.
pub async fn check_phone_mac<'e>(
    db: impl PgExecutor<'e>,
    mac: &str,
    phone: Option<Uuid>,
) -> CoreResult<()> {
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM dect_cells
                        WHERE mac = $1 AND ($2::uuid IS NULL OR phone_id <> $2))",
    )
    .bind(mac)
    .bind(phone)
    .fetch_one(db)
    .await?;
    if used {
        return Err(CoreError::Conflict(format!(
            "MAC {mac} is a base station of a DECT system"
        )));
    }
    Ok(())
}

/// Keeps the DECT manager cell on the MAC of its phone after a phone edit.
pub async fn sync_manager_mac<'e>(
    db: impl PgExecutor<'e>,
    phone: Uuid,
    mac: &str,
) -> CoreResult<()> {
    sqlx::query(
        "UPDATE dect_cells SET mac = $2, updated_at = now()
         WHERE phone_id = $1 AND role = 'manager' AND mac <> $2",
    )
    .bind(phone)
    .bind(mac)
    .execute(db)
    .await?;
    Ok(())
}

/// Registration request for a handset.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "dect_registration", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Registration {
    /// The base accepts a registration of the handset with the access code.
    Register,
    /// The base removes the handset.
    Deregister,
}

/// Handset data of a device on a DECT system. The access code stays
/// encrypted; decrypt it with [`SecretBox`].
#[derive(Debug, Clone, FromRow)]
pub struct HandsetRow {
    pub device_id: Uuid,
    pub account_index: Option<i16>,
    pub ipui: String,
    pub access_code_enc: String,
    pub registration: Registration,
    /// Last change by the administrator; starts the registration window.
    pub updated_at: DateTime<Utc>,
    /// Phone book sections besides the global contacts; `None`: the sections
    /// of the base.
    pub phonebook_sections: Option<Vec<Uuid>>,
    /// Name of the phone book on the handset; empty: the default name.
    pub phonebook_name: String,
}

/// Handset data the administrator enters for a device.
#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct HandsetInput {
    /// IPUI of the handset: 10 hexadecimal digits (separators are ignored).
    pub ipui: String,
    /// Access code of 1-4 digits; omitted keeps the stored code or makes a
    /// random 4-digit code.
    #[serde(default)]
    pub access_code: Option<String>,
    #[serde(default = "register")]
    pub registration: Registration,
}

fn register() -> Registration {
    Registration::Register
}

/// Normalizes an IPUI to 10 lowercase hexadecimal digits.
pub fn normalize_ipui(ipui: &str) -> CoreResult<String> {
    let hex: String = ipui
        .chars()
        .filter(|c| !matches!(c, ' ' | ':' | '-' | '.'))
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.len() != 10 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(CoreError::Validation(
            "IPUI must have 10 hexadecimal digits".into(),
        ));
    }
    Ok(hex)
}

/// Checks an access code: 1-4 digits.
pub fn check_access_code(code: &str) -> CoreResult<()> {
    if code.is_empty() || code.len() > 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CoreError::Validation(
            "access code must have 1-4 digits".into(),
        ));
    }
    Ok(())
}

/// Random 4-digit access code.
pub fn random_access_code() -> CoreResult<String> {
    Ok(crypto::random_bytes(4)?
        .iter()
        .map(|b| char::from(b'0' + b % 10))
        .collect())
}

/// Handsets of the devices placed on a phone, in account order.
pub async fn handsets<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    phone: Uuid,
) -> CoreResult<Vec<HandsetRow>> {
    Ok(sqlx::query_as(
        "SELECT h.device_id, d.account_index, h.ipui, h.access_code_enc, h.registration,
                h.updated_at, h.phonebook_sections, h.phonebook_name
         FROM dect_handsets h JOIN devices d ON d.id = h.device_id AND d.tenant_id = h.tenant_id
         WHERE h.tenant_id = $1 AND d.phone_id = $2
         ORDER BY d.account_index NULLS LAST, h.ipui",
    )
    .bind(tenant)
    .bind(phone)
    .fetch_all(db)
    .await?)
}

/// Sets the handset data of a device that is placed on the phone.
pub async fn set_handset(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    phone: Uuid,
    device: Uuid,
    input: &HandsetInput,
) -> CoreResult<HandsetRow> {
    let ipui = normalize_ipui(&input.ipui)?;
    let mut tx = pool.begin().await?;
    let placed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM devices WHERE tenant_id = $1 AND id = $2 AND phone_id = $3)",
    )
    .bind(tenant)
    .bind(device)
    .bind(phone)
    .fetch_one(&mut *tx)
    .await?;
    if !placed {
        return Err(CoreError::NotFound);
    }
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT access_code_enc FROM dect_handsets WHERE tenant_id = $1 AND device_id = $2",
    )
    .bind(tenant)
    .bind(device)
    .fetch_optional(&mut *tx)
    .await?;
    let code_enc = match (input.access_code.as_deref().map(str::trim), stored) {
        (Some(code), _) if !code.is_empty() => {
            check_access_code(code)?;
            secrets.encrypt(code)?
        }
        (_, Some(stored)) => stored,
        (_, None) => secrets.encrypt(&random_access_code()?)?,
    };
    sqlx::query(
        "INSERT INTO dect_handsets (device_id, tenant_id, ipui, access_code_enc, registration)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (device_id) DO UPDATE SET ipui = EXCLUDED.ipui,
             access_code_enc = EXCLUDED.access_code_enc,
             registration = EXCLUDED.registration, updated_at = now()",
    )
    .bind(device)
    .bind(tenant)
    .bind(&ipui)
    .bind(&code_enc)
    .bind(input.registration)
    .execute(&mut *tx)
    .await?;
    let row: HandsetRow = sqlx::query_as(
        "SELECT h.device_id, d.account_index, h.ipui, h.access_code_enc, h.registration,
                h.updated_at, h.phonebook_sections, h.phonebook_name
         FROM dect_handsets h JOIN devices d ON d.id = h.device_id
         WHERE h.tenant_id = $1 AND h.device_id = $2",
    )
    .bind(tenant)
    .bind(device)
    .fetch_one(&mut *tx)
    .await?;
    if internal_telephony(&mut *tx, tenant, phone).await? {
        check_internal_account(row.account_index)?;
    }
    tx.commit().await?;
    Ok(row)
}

/// Maximum length of a directory name on Gigaset handsets.
pub const PHONEBOOK_NAME_CHARS: usize = 20;

/// Phone book of one handset (ADR 0062).
#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct HandsetPhonebook {
    /// Sections besides the global contacts; `null`: the sections of the base.
    #[serde(default)]
    pub sections: Option<Vec<Uuid>>,
    /// Name on the handset, up to 20 characters; empty: the default name.
    #[serde(default)]
    pub name: String,
}

/// Whether the handsets have separate phone books. `None`: never switched on.
pub async fn handset_phonebooks<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    phone: Uuid,
) -> CoreResult<Option<bool>> {
    sqlx::query_scalar(
        "SELECT dect_handset_phonebooks FROM phones WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(phone)
    .fetch_optional(db)
    .await?
    .ok_or(CoreError::NotFound)
}

/// Switches separate phone books for the handsets of a base on or off.
pub async fn set_handset_phonebooks<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    phone: Uuid,
    enabled: bool,
) -> CoreResult<()> {
    let updated = sqlx::query(
        "UPDATE phones SET dect_handset_phonebooks = $3, updated_at = now()
         WHERE tenant_id = $1 AND id = $2
           AND ($3 OR dect_handset_phonebooks IS NOT NULL)",
    )
    .bind(tenant)
    .bind(phone)
    .bind(enabled)
    .execute(db)
    .await?;
    // Switching off what was never on changes nothing.
    if updated.rows_affected() == 0 && enabled {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

/// Sets the phone book of a handset. `updated_at` stays: it would open the
/// registration window of the base.
pub async fn set_handset_phonebook(
    pool: &PgPool,
    tenant: TenantId,
    phone: Uuid,
    device: Uuid,
    input: &HandsetPhonebook,
) -> CoreResult<HandsetPhonebook> {
    let name = input.name.trim().to_owned();
    if name.chars().count() > PHONEBOOK_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(CoreError::Validation(format!(
            "the phone book name must have at most {PHONEBOOK_NAME_CHARS} characters"
        )));
    }
    let sections = input.sections.clone().map(|mut ids| {
        ids.sort_unstable();
        ids.dedup();
        ids
    });
    if let Some(ids) = &sections {
        let known: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM phonebook_sections WHERE tenant_id = $1 AND id = ANY($2)",
        )
        .bind(tenant)
        .bind(ids)
        .fetch_one(pool)
        .await?;
        if usize::try_from(known) != Ok(ids.len()) {
            return Err(CoreError::Validation("unknown phone book section".into()));
        }
    }
    let updated = sqlx::query(
        "UPDATE dect_handsets h SET phonebook_sections = $4, phonebook_name = $5
         FROM devices d
         WHERE d.id = h.device_id AND h.tenant_id = $1 AND d.phone_id = $2 AND h.device_id = $3",
    )
    .bind(tenant)
    .bind(phone)
    .bind(device)
    .bind(&sections)
    .bind(&name)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(HandsetPhonebook { sections, name })
}

/// Phone book sections of a handset that is registered on a base with
/// separate phone books; `None` for each other IPUI.
pub async fn phonebook_of_ipui<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    ipui: &str,
) -> CoreResult<Option<Vec<Uuid>>> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(h.phonebook_sections, p.phonebook_sections)
         FROM dect_handsets h
         JOIN devices d ON d.id = h.device_id AND d.tenant_id = h.tenant_id
         JOIN phones p ON p.id = d.phone_id AND p.tenant_id = h.tenant_id
         WHERE h.tenant_id = $1 AND h.ipui = $2 AND h.registration = 'register'
           AND d.enabled AND p.dect_handset_phonebooks",
    )
    .bind(tenant)
    .bind(ipui)
    .fetch_optional(db)
    .await?)
}

/// Removes the handset data of a device on the phone. The base keeps a
/// registered handset: set [`Registration::Deregister`] first.
pub async fn delete_handset(
    pool: &PgPool,
    tenant: TenantId,
    phone: Uuid,
    device: Uuid,
) -> CoreResult<()> {
    let res = sqlx::query(
        "DELETE FROM dect_handsets h USING devices d
         WHERE d.id = h.device_id AND h.tenant_id = $1 AND h.device_id = $2 AND d.phone_id = $3",
    )
    .bind(tenant)
    .bind(device)
    .bind(phone)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(mac: &str, role: CellRole) -> CellInput {
        CellInput {
            mac: mac.into(),
            name: String::new(),
            role,
            cluster: 1,
            sync_level: 1,
            sync_lan_master: false,
            active: true,
        }
    }

    #[test]
    fn cell_lists_need_one_manager_and_unique_macs() {
        assert!(validate_cells(&[], 3).unwrap().is_empty());
        let ok = validate_cells(
            &[
                cell("7C:2F:80:00:00:01", CellRole::Manager),
                cell("7c2f80000002", CellRole::Base),
            ],
            3,
        )
        .unwrap();
        assert_eq!(ok[0].mac, "7c2f80000001");
        assert!(validate_cells(&[cell("7c2f80000002", CellRole::Base)], 3).is_err());
        assert!(
            validate_cells(
                &[
                    cell("7c2f80000001", CellRole::Manager),
                    cell("7c2f80000001", CellRole::Base)
                ],
                3
            )
            .is_err()
        );
        let four: Vec<_> = (1..=4)
            .map(|i| {
                cell(
                    &format!("7c2f8000000{i}"),
                    if i == 1 {
                        CellRole::Manager
                    } else {
                        CellRole::Base
                    },
                )
            })
            .collect();
        assert!(validate_cells(&four, 3).is_err());
        let mut bad = cell("7c2f80000001", CellRole::Manager);
        bad.sync_level = 16;
        assert!(validate_cells(&[bad], 3).is_err());
    }

    #[test]
    fn ipui_and_access_code_rules() {
        assert_eq!(normalize_ipui("02 9E 74 A5 99").unwrap(), "029e74a599");
        assert!(normalize_ipui("029e74a5").is_err());
        assert!(normalize_ipui("029e74a59g").is_err());
        assert!(check_access_code("0000").is_ok());
        assert!(check_access_code("12345").is_err());
        assert!(check_access_code("12a").is_err());
        let code = random_access_code().unwrap();
        assert_eq!(code.len(), 4);
        assert!(check_access_code(&code).is_ok());
    }
}
