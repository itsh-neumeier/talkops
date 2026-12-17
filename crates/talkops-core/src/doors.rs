//! Door stations: the station is the device of an extension, so it
//! registers and calls like a phone. The vendor selects the HTTP integration
//! (ADR 0026); TalkOps supports Dahua VTO stations. TalkOps routes its rings, opens the
//! door through the station's HTTP API and keeps an event log with
//! snapshots.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{FromRow, PgExecutor, PgPool};
use uuid::Uuid;

use crate::crypto::{self, SecretBox};
use crate::error::{CoreError, CoreResult};
use crate::numbering;
use crate::tenant::TenantId;
use crate::trunks::NumberDestination;

/// A button of a multi-button station: the number it dials and where that goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Button {
    pub number: String,
    #[serde(rename = "type")]
    pub kind: NumberDestination,
    #[serde(default)]
    pub id: Option<Uuid>,
}

/// Manufacturer of a door station. It selects the HTTP integration (door
/// opener, snapshots, events) and the setup guide (ADR 0026). SIP, ring
/// routing and DTMF unlock codes are the same for all vendors.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "door_vendor", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum DoorVendor {
    /// Dahua VTO door stations and VTH indoor monitors.
    #[default]
    Dahua,
}

impl DoorVendor {
    pub fn as_str(self) -> &'static str {
        match self {
            DoorVendor::Dahua => "dahua",
        }
    }
}

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct DoorStation {
    pub id: Uuid,
    pub name: String,
    pub vendor: DoorVendor,
    pub extension_id: Uuid,
    pub host: String,
    pub port: i32,
    pub username: String,
    pub has_password: bool,
    pub doors: i16,
    pub destination_type: NumberDestination,
    pub destination_id: Option<Uuid>,
    #[schema(value_type = Vec<Button>)]
    pub buttons: Json<Vec<Button>>,
    pub events_enabled: bool,
    pub snapshots: bool,
    pub has_webhook: bool,
    pub has_api_token: bool,
    /// A DTMF unlock code is stored for door 1 / door 2 (never returned).
    pub has_unlock_code_1: bool,
    pub has_unlock_code_2: bool,
    /// External numbers (E.164) that may open with the unlock codes, e.g. a
    /// forwarded mobile phone. Internal phones always may.
    pub dtmf_allowed_numbers: Vec<String>,
    /// Calls from this station exchange RTP directly between SIP devices (ADR 0053).
    pub direct_media: bool,
    pub online: bool,
    pub model: String,
    pub last_seen: Option<DateTime<Utc>>,
    pub enabled: bool,
}

impl DoorStation {
    /// Has an HTTP API to talk to (door opener, snapshots, events).
    pub fn has_api(&self) -> bool {
        !self.host.is_empty()
    }

    /// TalkOps listens for DTMF unlock codes in calls with this station.
    pub fn detects_unlock_codes(&self) -> bool {
        self.enabled && self.has_api() && (self.has_unlock_code_1 || self.has_unlock_code_2)
    }

    /// Destination for a ring: the button whose number was dialed, else the
    /// station's default. Dahua stations dial e.g. `9901` or `9901#0`.
    pub fn route(&self, dialed: &str) -> (NumberDestination, Option<Uuid>) {
        let base = |n: &str| n.split('#').next().unwrap_or(n).to_owned();
        self.buttons
            .iter()
            .find(|b| b.number == dialed)
            .or_else(|| {
                self.buttons
                    .iter()
                    .find(|b| base(&b.number) == base(dialed))
            })
            .map(|b| (b.kind, b.id))
            .unwrap_or((self.destination_type, self.destination_id))
    }
}

const COLUMNS: &str = "id, name, vendor, extension_id, host, port, username, password_enc IS NOT NULL AS has_password, \
     doors, destination_type, destination_id, buttons, events_enabled, snapshots, \
     webhook_url_enc IS NOT NULL AS has_webhook, api_token_hash IS NOT NULL AS has_api_token, \
     unlock_code_1_enc IS NOT NULL AS has_unlock_code_1, \
     unlock_code_2_enc IS NOT NULL AS has_unlock_code_2, dtmf_allowed_numbers, direct_media, online, model, last_seen, enabled";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct DoorStationInput {
    pub name: String,
    /// Manufacturer. On create, omitted = `dahua`; on update, omitted keeps
    /// the stored vendor.
    #[serde(default)]
    pub vendor: Option<DoorVendor>,
    pub extension_id: Uuid,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: i32,
    #[serde(default = "default_user")]
    pub username: String,
    /// `None` keeps the stored password, `""` removes it.
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default = "one")]
    pub doors: i16,
    #[serde(default = "no_destination")]
    pub destination_type: NumberDestination,
    #[serde(default)]
    pub destination_id: Option<Uuid>,
    #[serde(default)]
    pub buttons: Vec<Button>,
    #[serde(default = "yes")]
    pub events_enabled: bool,
    #[serde(default = "yes")]
    pub snapshots: bool,
    /// `None` keeps the stored webhook, `""` removes it.
    #[serde(default)]
    pub webhook_url: Option<String>,
    /// DTMF code that opens door 1 during a call with the station
    /// (2-8 characters of `0-9 * #`). `None` keeps the stored code, `""`
    /// removes it.
    #[serde(default)]
    pub unlock_code_1: Option<String>,
    /// The same for door 2 (only for stations with two doors).
    #[serde(default)]
    pub unlock_code_2: Option<String>,
    /// External numbers that may use the unlock codes (any usual format,
    /// stored as E.164). Empty: only internal phones.
    #[serde(default)]
    pub dtmf_allowed_numbers: Vec<String>,
    /// Direct media for calls from this station. Omitted on create: off.
    /// Omitted on update: keep the stored value.
    #[serde(default)]
    pub direct_media: Option<bool>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn default_port() -> i32 {
    80
}
fn default_user() -> String {
    "admin".into()
}
fn one() -> i16 {
    1
}
fn yes() -> bool {
    true
}
fn no_destination() -> NumberDestination {
    NumberDestination::None
}

fn valid_host(h: &str) -> bool {
    h.len() <= 253
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:-[]".contains(&b))
}

/// A DTMF unlock code: 2-8 characters of `0-9 * #`.
pub fn valid_unlock_code(c: &str) -> bool {
    (2..=8).contains(&c.len())
        && c.bytes()
            .all(|b| b.is_ascii_digit() || b == b'#' || b == b'*')
}

fn valid_dialed(n: &str) -> bool {
    (1..=16).contains(&n.len())
        && n.bytes()
            .all(|b| b.is_ascii_digit() || b == b'#' || b == b'*')
}

/// Checks the input; returns the allowed external numbers as E.164.
async fn validate(
    pool: &PgPool,
    tenant: TenantId,
    input: &DoorStationInput,
) -> CoreResult<Vec<String>> {
    let invalid = |m: &str| Err(CoreError::Validation(m.into()));
    if input.name.trim().is_empty() || input.name.len() > 64 {
        return invalid("name must have 1-64 characters");
    }
    if !valid_host(input.host.trim()) {
        return invalid("invalid host");
    }
    if !(1..=65535).contains(&input.port) {
        return invalid("invalid port");
    }
    if !(1..=2).contains(&input.doors) {
        return invalid("a station has one or two doors");
    }
    if input.username.len() > 64 {
        return invalid("user name too long");
    }
    if let Some(url) = input.webhook_url.as_deref().filter(|u| !u.is_empty()) {
        if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 2000 {
            return invalid("the webhook must be an http(s) URL");
        }
    }
    let codes = [&input.unlock_code_1, &input.unlock_code_2].map(|c| c.as_deref());
    for code in codes.into_iter().flatten().filter(|c| !c.is_empty()) {
        if !valid_unlock_code(code) {
            return invalid("unlock codes have 2-8 digits, * or #");
        }
    }
    if input.doors < 2 && codes[1].is_some_and(|c| !c.is_empty()) {
        return invalid("an unlock code for door 2 needs a station with two doors");
    }
    // One code must not end with the other: the shorter one would always
    // match first. Unchanged (`None`) codes are checked against the stored
    // ones by the caller.
    if let [Some(a), Some(b)] = codes {
        if !a.is_empty() && !b.is_empty() && (a.ends_with(b) || b.ends_with(a)) {
            return invalid("the unlock codes of the two doors must not end with each other");
        }
    }
    let ext: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM extensions WHERE tenant_id = $1 AND id = $2")
            .bind(tenant)
            .bind(input.extension_id)
            .fetch_optional(pool)
            .await?;
    if ext.is_none() {
        return invalid("unknown extension");
    }
    numbering::check_destination(pool, tenant, input.destination_type, input.destination_id)
        .await?;
    if input.buttons.len() > 40 {
        return invalid("at most 40 buttons");
    }
    for (i, b) in input.buttons.iter().enumerate() {
        if !valid_dialed(&b.number) {
            return invalid("button numbers have 1-16 digits, # or *");
        }
        if input.buttons[..i].iter().any(|o| o.number == b.number) {
            return invalid("duplicate button number");
        }
        numbering::check_destination(pool, tenant, b.kind, b.id).await?;
    }
    allowed_numbers(pool, tenant, &input.dtmf_allowed_numbers).await
}

/// Normalizes the external numbers that may use the unlock codes to E.164
/// with the tenant's dial plan (`0170…` → `+49170…`).
async fn allowed_numbers(
    pool: &PgPool,
    tenant: TenantId,
    raw: &[String],
) -> CoreResult<Vec<String>> {
    let raw: Vec<&str> = raw
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if raw.len() > 20 {
        return Err(CoreError::Validation("at most 20 allowed numbers".into()));
    }
    let dial_plan = crate::settings::get(pool, tenant).await?.dial_plan();
    let mut numbers: Vec<String> = Vec::new();
    for n in raw {
        let compact: String = n
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '/' | '(' | ')'))
            .collect();
        let e164 = dial_plan
            .normalize_incoming(&compact)
            .filter(|e| (6..=16).contains(&e.len()))
            .ok_or_else(|| {
                CoreError::Validation(format!("allowed number {n}: not a phone number"))
            })?;
        if !numbers.contains(&e164) {
            numbers.push(e164);
        }
    }
    Ok(numbers)
}

pub async fn list<'e>(db: impl PgExecutor<'e>, tenant: TenantId) -> CoreResult<Vec<DoorStation>> {
    let sql = format!("SELECT {COLUMNS} FROM door_stations WHERE tenant_id = $1 ORDER BY name");
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(db).await?)
}

pub async fn get<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<DoorStation> {
    let sql = format!("SELECT {COLUMNS} FROM door_stations WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(db)
        .await?)
}

/// The door station behind an extension (calls from it are rings).
pub async fn for_extension<'e>(
    db: impl PgExecutor<'e>,
    extension: Uuid,
) -> CoreResult<Option<DoorStation>> {
    let sql = format!("SELECT {COLUMNS} FROM door_stations WHERE extension_id = $1 AND enabled");
    Ok(sqlx::query_as(&sql)
        .bind(extension)
        .fetch_optional(db)
        .await?)
}

/// Enabled stations with an HTTP API, all tenants (event listeners).
pub async fn with_api(pool: &PgPool) -> CoreResult<Vec<(TenantId, DoorStation)>> {
    #[derive(FromRow)]
    struct Row {
        tenant_id: TenantId,
        #[sqlx(flatten)]
        station: DoorStation,
    }
    let sql = format!(
        "SELECT tenant_id, {COLUMNS} FROM door_stations WHERE enabled AND host <> '' ORDER BY id"
    );
    let rows: Vec<Row> = sqlx::query_as(&sql).fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| (r.tenant_id, r.station)).collect())
}

fn encrypt_opt(secrets: &SecretBox, v: Option<&str>) -> CoreResult<Option<Option<String>>> {
    Ok(match v {
        None => None,
        Some("") => Some(None),
        Some(v) => Some(Some(secrets.encrypt(v)?)),
    })
}

pub async fn create(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    input: &DoorStationInput,
) -> CoreResult<DoorStation> {
    let allowed = validate(pool, tenant, input).await?;
    let password = encrypt_opt(secrets, input.password.as_deref())?.flatten();
    let webhook = encrypt_opt(secrets, input.webhook_url.as_deref())?.flatten();
    let code_1 = encrypt_opt(secrets, input.unlock_code_1.as_deref())?.flatten();
    let code_2 = encrypt_opt(secrets, input.unlock_code_2.as_deref())?.flatten();
    let sql = format!(
        "INSERT INTO door_stations (tenant_id, name, extension_id, host, port, username, password_enc,
                                    doors, destination_type, destination_id, buttons, events_enabled,
                                    snapshots, webhook_url_enc, enabled, unlock_code_1_enc,
                                    unlock_code_2_enc, dtmf_allowed_numbers, vendor, direct_media)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
         RETURNING {COLUMNS}"
    );
    sqlx::query_as(&sql)
        .bind(tenant)
        .bind(input.name.trim())
        .bind(input.extension_id)
        .bind(input.host.trim())
        .bind(input.port)
        .bind(input.username.trim())
        .bind(password)
        .bind(input.doors)
        .bind(input.destination_type)
        .bind(input.destination_id)
        .bind(Json(&input.buttons))
        .bind(input.events_enabled)
        .bind(input.snapshots)
        .bind(webhook)
        .bind(input.enabled)
        .bind(code_1)
        .bind(code_2)
        .bind(&allowed)
        .bind(input.vendor.unwrap_or_default())
        .bind(input.direct_media.unwrap_or(false))
        .fetch_one(pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                CoreError::Validation("this extension is already a door station".into())
            }
            e => e.into(),
        })
}

pub async fn update(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    id: Uuid,
    input: &DoorStationInput,
) -> CoreResult<DoorStation> {
    let allowed = validate(pool, tenant, input).await?;
    check_kept_codes(pool, secrets, tenant, id, input).await?;
    let password = encrypt_opt(secrets, input.password.as_deref())?;
    let webhook = encrypt_opt(secrets, input.webhook_url.as_deref())?;
    let code_1 = encrypt_opt(secrets, input.unlock_code_1.as_deref())?;
    // A station with one door keeps no code for door 2.
    let code_2 = if input.doors < 2 {
        Some(None)
    } else {
        encrypt_opt(secrets, input.unlock_code_2.as_deref())?
    };
    let sql = format!(
        "UPDATE door_stations SET name = $3, extension_id = $4, host = $5, port = $6, username = $7,
             password_enc = CASE WHEN $8 THEN $9 ELSE password_enc END,
             doors = $10, destination_type = $11, destination_id = $12, buttons = $13,
             events_enabled = $14, snapshots = $15,
             webhook_url_enc = CASE WHEN $16 THEN $17 ELSE webhook_url_enc END,
             enabled = $18,
             unlock_code_1_enc = CASE WHEN $19 THEN $20 ELSE unlock_code_1_enc END,
             unlock_code_2_enc = CASE WHEN $21 THEN $22 ELSE unlock_code_2_enc END,
             dtmf_allowed_numbers = $23, vendor = COALESCE($24, vendor),
             direct_media = COALESCE($25, direct_media), updated_at = now()
         WHERE tenant_id = $1 AND id = $2 RETURNING {COLUMNS}"
    );
    sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .bind(input.name.trim())
        .bind(input.extension_id)
        .bind(input.host.trim())
        .bind(input.port)
        .bind(input.username.trim())
        .bind(password.is_some())
        .bind(password.flatten())
        .bind(input.doors)
        .bind(input.destination_type)
        .bind(input.destination_id)
        .bind(Json(&input.buttons))
        .bind(input.events_enabled)
        .bind(input.snapshots)
        .bind(webhook.is_some())
        .bind(webhook.flatten())
        .bind(input.enabled)
        .bind(code_1.is_some())
        .bind(code_1.flatten())
        .bind(code_2.is_some())
        .bind(code_2.flatten())
        .bind(&allowed)
        .bind(input.vendor)
        .bind(input.direct_media)
        .fetch_one(pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                CoreError::Validation("this extension is already a door station".into())
            }
            e => e.into(),
        })
}

/// Deletes a station and returns the snapshot files of its events.
pub async fn delete(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<Vec<String>> {
    let mut tx = pool.begin().await?;
    let files: Vec<String> = sqlx::query_scalar(
        "SELECT snapshot FROM door_events WHERE door_station_id = $1 AND snapshot IS NOT NULL",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let n = sqlx::query("DELETE FROM door_stations WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(CoreError::NotFound);
    }
    tx.commit().await?;
    Ok(files)
}

/// HTTP API access of a station (password decrypted).
#[derive(Debug, Clone)]
pub struct Connection {
    pub vendor: DoorVendor,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

pub async fn connection(
    pool: &PgPool,
    secrets: &SecretBox,
    id: Uuid,
) -> CoreResult<Option<Connection>> {
    let row: Option<(DoorVendor, String, i32, String, Option<String>)> = sqlx::query_as(
        "SELECT vendor, host, port, username, password_enc FROM door_stations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((vendor, host, port, username, password)) = row.filter(|r| !r.1.is_empty()) else {
        return Ok(None);
    };
    Ok(Some(Connection {
        vendor,
        host,
        port: port as u16,
        username,
        password: password
            .map(|p| secrets.decrypt(&p))
            .transpose()?
            .unwrap_or_default(),
    }))
}

/// The decrypted DTMF unlock codes of door 1 and door 2 (`None` = no code).
/// Never log them.
pub async fn unlock_codes(
    pool: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    id: Uuid,
) -> CoreResult<[Option<String>; 2]> {
    let (c1, c2): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT unlock_code_1_enc, unlock_code_2_enc FROM door_stations
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .fetch_one(pool)
    .await?;
    let dec = |c: Option<String>| c.map(|c| secrets.decrypt(&c)).transpose();
    Ok([dec(c1)?, dec(c2)?])
}

/// On update, a code that is kept (`None`) must not end with a new code of
/// the other door either.
async fn check_kept_codes(
    pool: &PgPool,
    secrets: &SecretBox,
    tenant: TenantId,
    id: Uuid,
    input: &DoorStationInput,
) -> CoreResult<()> {
    if input.unlock_code_1.is_some() == input.unlock_code_2.is_some() || input.doors < 2 {
        return Ok(());
    }
    let [s1, s2] = unlock_codes(pool, secrets, tenant, id).await?;
    let a = input.unlock_code_1.clone().or(s1).unwrap_or_default();
    let b = input.unlock_code_2.clone().or(s2).unwrap_or_default();
    if !a.is_empty() && !b.is_empty() && (a.ends_with(&b) || b.ends_with(&a)) {
        return Err(CoreError::Validation(
            "the unlock codes of the two doors must not end with each other".into(),
        ));
    }
    Ok(())
}

pub async fn webhook_url(
    pool: &PgPool,
    secrets: &SecretBox,
    id: Uuid,
) -> CoreResult<Option<String>> {
    let enc: Option<Option<String>> =
        sqlx::query_scalar("SELECT webhook_url_enc FROM door_stations WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(enc.flatten().map(|e| secrets.decrypt(&e)).transpose()?)
}

/// Creates a new API token (shown once) that may open the door.
pub async fn new_api_token(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<String> {
    let token = crypto::random_token(24)?;
    let n = sqlx::query(
        "UPDATE door_stations SET api_token_hash = $3 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(crypto::token_digest(&token))
    .execute(pool)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(token)
}

pub async fn revoke_api_token(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<()> {
    sqlx::query("UPDATE door_stations SET api_token_hash = NULL WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The station a valid API token belongs to.
pub async fn by_api_token(
    pool: &PgPool,
    id: Uuid,
    token: &str,
) -> CoreResult<Option<(TenantId, DoorStation)>> {
    #[derive(FromRow)]
    struct Row {
        tenant_id: TenantId,
        #[sqlx(flatten)]
        station: DoorStation,
    }
    let sql = format!(
        "SELECT tenant_id, {COLUMNS} FROM door_stations
         WHERE id = $1 AND enabled AND api_token_hash = $2"
    );
    let row: Option<Row> = sqlx::query_as(&sql)
        .bind(id)
        .bind(crypto::token_digest(token))
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| (r.tenant_id, r.station)))
}

/// Records whether the event stream is connected; `true` if that changed.
pub async fn set_online(
    pool: &PgPool,
    id: Uuid,
    online: bool,
    model: Option<&str>,
) -> CoreResult<bool> {
    let changed: Option<bool> = sqlx::query_scalar(
        "UPDATE door_stations d SET online = $2, model = COALESCE($3, d.model),
             last_seen = CASE WHEN $2 THEN now() ELSE d.last_seen END
         FROM (SELECT online AS before FROM door_stations WHERE id = $1) old
         WHERE d.id = $1 RETURNING old.before <> $2",
    )
    .bind(id)
    .bind(online)
    .bind(model)
    .fetch_optional(pool)
    .await?;
    Ok(changed.unwrap_or(false))
}

// --- events ------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct DoorEvent {
    pub id: Uuid,
    pub door_station_id: Uuid,
    pub kind: String,
    pub detail: serde_json::Value,
    pub has_snapshot: bool,
    #[serde(skip)]
    pub snapshot: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub const EVENT_KINDS: &[&str] = &[
    "ring",
    "open_command",
    "opened",
    "door_open",
    "door_closed",
    "unlock_failed",
    "alarm",
    "online",
    "offline",
];

const E_COLUMNS: &str =
    "id, door_station_id, kind, detail, snapshot IS NOT NULL AS has_snapshot, snapshot, created_at";

/// Snapshot file of an event, relative to the snapshots volume.
pub fn snapshot_file(tenant: TenantId, now: DateTime<Utc>, event: Uuid) -> String {
    format!("{tenant}/{}/{event}.jpg", now.format("%Y-%m"))
}

pub async fn add_event(
    pool: &PgPool,
    tenant: TenantId,
    station: Uuid,
    kind: &str,
    detail: serde_json::Value,
) -> CoreResult<DoorEvent> {
    if !EVENT_KINDS.contains(&kind) {
        return Err(CoreError::Validation(format!("unknown event kind {kind}")));
    }
    let sql = format!(
        "INSERT INTO door_events (tenant_id, door_station_id, kind, detail)
         VALUES ($1, $2, $3, $4) RETURNING {E_COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(station)
        .bind(kind)
        .bind(detail)
        .fetch_one(pool)
        .await?)
}

pub async fn set_snapshot(pool: &PgPool, event: Uuid, file: &str) -> CoreResult<()> {
    sqlx::query("UPDATE door_events SET snapshot = $2 WHERE id = $1")
        .bind(event)
        .bind(file)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_event(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<DoorEvent> {
    let sql = format!("SELECT {E_COLUMNS} FROM door_events WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(pool)
        .await?)
}

/// Newest events first, optionally of one station.
pub async fn list_events(
    pool: &PgPool,
    tenant: TenantId,
    station: Option<Uuid>,
    limit: i64,
) -> CoreResult<Vec<DoorEvent>> {
    let sql = format!(
        "SELECT {E_COLUMNS} FROM door_events
         WHERE tenant_id = $1 AND ($2::uuid IS NULL OR door_station_id = $2)
         ORDER BY created_at DESC LIMIT $3"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(station)
        .bind(limit.clamp(1, 500))
        .fetch_all(pool)
        .await?)
}

/// Deletes events past the tenant's recording retention (snapshots show
/// people, like recordings); returns their snapshot files.
pub async fn purge_events(pool: &PgPool, limit: i64) -> CoreResult<Vec<String>> {
    let files: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM door_events WHERE id IN (
             SELECT e.id FROM door_events e
             JOIN tenant_settings s ON s.tenant_id = e.tenant_id
             WHERE s.recording_retention_days > 0
               AND e.created_at < now() - make_interval(days => s.recording_retention_days)
             ORDER BY e.created_at LIMIT $1)
         RETURNING snapshot",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(files.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(buttons: Vec<Button>) -> DoorStation {
        DoorStation {
            id: Uuid::nil(),
            name: "Door".into(),
            vendor: DoorVendor::Dahua,
            extension_id: Uuid::nil(),
            host: String::new(),
            port: 80,
            username: "admin".into(),
            has_password: false,
            doors: 1,
            destination_type: NumberDestination::RingGroup,
            destination_id: Some(Uuid::from_u128(1)),
            buttons: Json(buttons),
            events_enabled: true,
            snapshots: true,
            has_webhook: false,
            has_api_token: false,
            has_unlock_code_1: false,
            has_unlock_code_2: false,
            dtmf_allowed_numbers: vec![],
            direct_media: false,
            online: false,
            model: String::new(),
            last_seen: None,
            enabled: true,
        }
    }

    #[test]
    fn unlock_code_format() {
        for ok in ["12", "*1", "#9", "1234#", "*#0*#0*#"] {
            assert!(valid_unlock_code(ok), "{ok}");
        }
        for bad in ["", "1", "123456789", "12a", "1 2", "١٢"] {
            assert!(!valid_unlock_code(bad), "{bad}");
        }
        let mut s = station(vec![]);
        s.has_unlock_code_1 = true;
        assert!(!s.detects_unlock_codes(), "no HTTP API");
        s.host = "192.168.1.20".into();
        assert!(s.detects_unlock_codes());
        s.enabled = false;
        assert!(!s.detects_unlock_codes());
    }

    #[test]
    fn routes_buttons() {
        let s = station(vec![
            Button {
                number: "9902".into(),
                kind: NumberDestination::Extension,
                id: Some(Uuid::from_u128(2)),
            },
            Button {
                number: "9903#1".into(),
                kind: NumberDestination::Extension,
                id: Some(Uuid::from_u128(3)),
            },
        ]);
        assert_eq!(s.route("9901").1, Some(Uuid::from_u128(1)));
        assert_eq!(s.route("9902").1, Some(Uuid::from_u128(2)));
        assert_eq!(s.route("9902#0").1, Some(Uuid::from_u128(2)));
        assert_eq!(s.route("9903#1").1, Some(Uuid::from_u128(3)));
        assert_eq!(s.route("9903").1, Some(Uuid::from_u128(3)));
        assert!(!s.has_api());
        assert!(valid_dialed("9901#0") && !valid_dialed("99a") && !valid_dialed(""));
        assert!(valid_host("192.168.1.20") && valid_host("[fe80::1]") && !valid_host("a b"));
    }
}
