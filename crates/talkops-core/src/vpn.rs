//! WireGuard connections for SIP trunks (ADR 0056). Keys are stored
//! encrypted (ADR 0008) and never returned.

use std::net::Ipv4Addr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use talkops_net::proto::{
    Cidr, Connection, HostPort, Invalid, Key, check_local_address, check_mtu,
    check_provider_networks,
};
use uuid::Uuid;

use crate::crypto::SecretBox;
use crate::error::{CoreError, CoreResult};
use crate::tenant::TenantId;

pub const DEFAULT_MTU: i32 = 1432;
pub const DEFAULT_KEEPALIVE: i32 = 25;

impl From<Invalid> for CoreError {
    fn from(err: Invalid) -> Self {
        CoreError::Validation(err.0)
    }
}

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct VpnConnection {
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
    /// Host and port of the customer gateway.
    pub endpoint: String,
    pub peer_public_key: String,
    pub has_preshared_key: bool,
    pub local_address: String,
    pub mtu: i32,
    pub keepalive: i32,
    pub provider_networks: Vec<String>,
    pub stun_server: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Deserialize, utoipa::ToSchema)]
pub struct VpnInput {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Host and port of the customer gateway, e.g. `vpn.example.com:51820`.
    pub endpoint: String,
    pub peer_public_key: String,
    /// `null` or empty keeps the stored key.
    #[serde(default)]
    pub private_key: Option<String>,
    /// `null` keeps the stored key; an empty text removes it.
    #[serde(default)]
    pub preshared_key: Option<String>,
    /// Private IPv4 address of TalkOps in the tunnel.
    pub local_address: String,
    #[serde(default = "default_mtu")]
    pub mtu: i32,
    /// Seconds; 0 switches it off.
    #[serde(default = "default_keepalive")]
    pub keepalive: i32,
    /// IPv4 networks that can start SIP or RTP traffic to TalkOps. Answers to
    /// traffic from TalkOps always pass.
    #[serde(default)]
    pub provider_networks: Vec<String>,
    /// STUN server for the check of the Internet path; empty: no check.
    #[serde(default)]
    pub stun_server: String,
}

fn yes() -> bool {
    true
}

fn default_mtu() -> i32 {
    DEFAULT_MTU
}

fn default_keepalive() -> i32 {
    DEFAULT_KEEPALIVE
}

impl std::fmt::Debug for VpnInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VpnInput")
            .field("name", &self.name)
            .field("endpoint", &self.endpoint)
            .field("local_address", &self.local_address)
            .finish_non_exhaustive()
    }
}

impl VpnInput {
    /// Checks all values and writes them in one form.
    fn normalize(mut self) -> CoreResult<Self> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty()
            || self.name.chars().count() > 64
            || self.name.chars().any(char::is_control)
        {
            return Err(CoreError::Validation(
                "enter a name (1-64 characters)".into(),
            ));
        }
        self.endpoint = HostPort::parse(&self.endpoint)?.to_string();
        self.peer_public_key = Key::parse(&self.peer_public_key)?.as_str().to_owned();
        self.private_key = match self.private_key.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(key) => Some(Key::parse(key)?.as_str().to_owned()),
        };
        self.preshared_key = match self.preshared_key.as_deref().map(str::trim) {
            None => None,
            Some("") => Some(String::new()),
            Some(key) => Some(Key::parse(key)?.as_str().to_owned()),
        };
        let address: Ipv4Addr = self
            .local_address
            .trim()
            .parse()
            .map_err(|_| CoreError::Validation("invalid local VPN address".into()))?;
        check_local_address(address)?;
        self.local_address = address.to_string();
        check_mtu(u16::try_from(self.mtu).unwrap_or(0))?;
        if u16::try_from(self.keepalive).is_err() {
            return Err(CoreError::Validation("invalid keepalive interval".into()));
        }
        let networks = parse_networks(&self.provider_networks)?;
        check_provider_networks(&networks)?;
        self.provider_networks = networks.iter().map(Cidr::to_string).collect();
        self.stun_server = match self.stun_server.trim() {
            "" => String::new(),
            server => HostPort::parse(server)?.to_string(),
        };
        Ok(self)
    }
}

fn parse_networks(networks: &[String]) -> Result<Vec<Cidr>, Invalid> {
    let mut out = networks
        .iter()
        .map(|n| Cidr::parse(n))
        .collect::<Result<Vec<_>, _>>()?;
    out.sort();
    out.dedup();
    Ok(out)
}

/// Values of a WireGuard client configuration that TalkOps does not use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportNote {
    /// The DNS settings of the host do not change.
    DnsIgnored,
    /// The first version uses only IPv4 in the tunnel.
    Ipv6Ignored,
    /// TalkOps always sends all trunk traffic through the tunnel.
    AllowedIpsIgnored,
}

/// Reads a WireGuard client configuration as data. Commands (`PostUp` and
/// similar) and unknown settings are an error. Messages never repeat a value.
pub fn parse_config(text: &str) -> CoreResult<(VpnInput, Vec<ImportNote>)> {
    let bad = |m: String| CoreError::Validation(m);
    if text.len() > 16 * 1024 {
        return Err(bad("the configuration is too large".into()));
    }
    let mut input = VpnInput {
        name: String::new(),
        enabled: true,
        endpoint: String::new(),
        peer_public_key: String::new(),
        private_key: None,
        preshared_key: None,
        local_address: String::new(),
        mtu: DEFAULT_MTU,
        keepalive: DEFAULT_KEEPALIVE,
        provider_networks: vec![],
        stun_server: String::new(),
    };
    let mut notes = Vec::new();
    let mut section = "";
    let mut seen: Vec<(&str, String)> = Vec::new();
    for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let number = number + 1;
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = match line.to_ascii_lowercase().as_str() {
                "[interface]" => "interface",
                "[peer]" => "peer",
                _ => return Err(bad(format!("line {number}: unknown section"))),
            };
            if seen.iter().any(|(s, k)| *s == section && k.is_empty()) {
                return Err(bad(
                    "the configuration must have one interface and one peer".into(),
                ));
            }
            seen.push((section, String::new()));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(bad(format!("line {number}: not a setting")));
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        let entry = (section, key);
        if seen.contains(&entry) {
            return Err(bad(format!("line {number}: the setting occurs twice")));
        }
        match (section, entry.1.as_str()) {
            (_, "preup" | "postup" | "predown" | "postdown") => {
                return Err(bad(format!(
                    "line {number}: the configuration contains a command (PreUp, PostUp, PreDown or PostDown); remove it"
                )));
            }
            ("interface", "privatekey") => input.private_key = Some(value.to_owned()),
            ("interface", "address") => {
                let (v6, v4): (Vec<&str>, Vec<&str>) = value
                    .split(',')
                    .map(str::trim)
                    .partition(|a| a.contains(':'));
                if !v6.is_empty() {
                    notes.push(ImportNote::Ipv6Ignored);
                }
                let [address] = v4[..] else {
                    return Err(bad(format!("line {number}: one IPv4 address is necessary")));
                };
                input.local_address = address.split('/').next().unwrap_or_default().to_owned();
            }
            ("interface", "dns") => notes.push(ImportNote::DnsIgnored),
            ("interface", "mtu") => input.mtu = value.parse().unwrap_or(0),
            // The kernel selects a free port.
            ("interface", "listenport") => {}
            ("peer", "publickey") => input.peer_public_key = value.to_owned(),
            ("peer", "presharedkey") => input.preshared_key = Some(value.to_owned()),
            ("peer", "endpoint") => input.endpoint = value.to_owned(),
            ("peer", "allowedips") => {
                if !value.split(',').any(|n| n.trim() == "0.0.0.0/0") {
                    notes.push(ImportNote::AllowedIpsIgnored);
                }
            }
            ("peer", "persistentkeepalive") => {
                input.keepalive = match value {
                    "off" => 0,
                    _ => value.parse().unwrap_or(-1),
                };
            }
            _ => return Err(bad(format!("line {number}: unsupported setting"))),
        }
        seen.push(entry);
    }
    for (value, what) in [
        (&input.endpoint, "Endpoint"),
        (&input.peer_public_key, "PublicKey"),
        (&input.local_address, "Address"),
    ] {
        if value.is_empty() {
            return Err(bad(format!("the configuration has no {what}")));
        }
    }
    if input.private_key.as_deref().is_none_or(str::is_empty) {
        return Err(bad("the configuration has no PrivateKey".into()));
    }
    Ok((input, notes))
}

const COLUMNS: &str = "id, name, enabled, endpoint, peer_public_key,
    preshared_key_enc IS NOT NULL AS has_preshared_key, local_address, mtu, keepalive,
    provider_networks, stun_server, created_at, updated_at";

pub async fn list(pool: &PgPool, tenant: TenantId) -> CoreResult<Vec<VpnConnection>> {
    let sql =
        format!("SELECT {COLUMNS} FROM vpn_connections WHERE tenant_id = $1 ORDER BY lower(name)");
    Ok(sqlx::query_as(&sql).bind(tenant).fetch_all(pool).await?)
}

pub async fn get(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<VpnConnection> {
    let sql = format!("SELECT {COLUMNS} FROM vpn_connections WHERE tenant_id = $1 AND id = $2");
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .fetch_one(pool)
        .await?)
}

pub async fn create(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    input: VpnInput,
) -> CoreResult<VpnConnection> {
    let input = input.normalize()?;
    let Some(private_key) = &input.private_key else {
        return Err(CoreError::Validation("enter the private key".into()));
    };
    let preshared = input.preshared_key.as_deref().filter(|k| !k.is_empty());
    let sql = format!(
        "INSERT INTO vpn_connections (tenant_id, name, enabled, endpoint, peer_public_key,
             private_key_enc, preshared_key_enc, local_address, mtu, keepalive,
             provider_networks, stun_server)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING {COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(&input.name)
        .bind(input.enabled)
        .bind(&input.endpoint)
        .bind(&input.peer_public_key)
        .bind(secrets.encrypt(private_key)?)
        .bind(preshared.map(|k| secrets.encrypt(k)).transpose()?)
        .bind(&input.local_address)
        .bind(input.mtu)
        .bind(input.keepalive)
        .bind(&input.provider_networks)
        .bind(&input.stun_server)
        .fetch_one(pool)
        .await?)
}

pub async fn update(
    pool: &PgPool,
    tenant: TenantId,
    secrets: &SecretBox,
    id: Uuid,
    input: VpnInput,
) -> CoreResult<VpnConnection> {
    let input = input.normalize()?;
    let encrypt = |key: Option<&str>| {
        key.filter(|k| !k.is_empty())
            .map(|k| secrets.encrypt(k))
            .transpose()
    };
    let sql = format!(
        "UPDATE vpn_connections SET name = $3, enabled = $4, endpoint = $5, peer_public_key = $6,
             private_key_enc = COALESCE($7, private_key_enc),
             preshared_key_enc = CASE WHEN $8 THEN $9 ELSE preshared_key_enc END,
             local_address = $10, mtu = $11, keepalive = $12, provider_networks = $13,
             stun_server = $14, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 RETURNING {COLUMNS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(tenant)
        .bind(id)
        .bind(&input.name)
        .bind(input.enabled)
        .bind(&input.endpoint)
        .bind(&input.peer_public_key)
        .bind(encrypt(input.private_key.as_deref())?)
        .bind(input.preshared_key.is_some())
        .bind(encrypt(input.preshared_key.as_deref())?)
        .bind(&input.local_address)
        .bind(input.mtu)
        .bind(input.keepalive)
        .bind(&input.provider_networks)
        .bind(&input.stun_server)
        .fetch_one(pool)
        .await?)
}

pub async fn delete(pool: &PgPool, tenant: TenantId, id: Uuid) -> CoreResult<()> {
    let done = sqlx::query("DELETE FROM vpn_connections WHERE tenant_id = $1 AND id = $2")
        .bind(tenant)
        .bind(id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(CoreError::NotFound);
    }
    Ok(())
}

#[derive(FromRow)]
struct ActiveRow {
    id: Uuid,
    endpoint: String,
    peer_public_key: String,
    private_key_enc: String,
    preshared_key_enc: Option<String>,
    local_address: String,
    mtu: i32,
    keepalive: i32,
    provider_networks: Vec<String>,
    stun_server: String,
}

/// Enabled connections of all tenants for the network service. One bad row
/// is an error for the full list: the service removes connections that are
/// not in the list.
pub async fn active(pool: &PgPool, secrets: &SecretBox) -> CoreResult<Vec<Connection>> {
    let rows: Vec<ActiveRow> = sqlx::query_as(
        "SELECT id, endpoint, peer_public_key, private_key_enc, preshared_key_enc, local_address,
             mtu, keepalive, provider_networks, stun_server
         FROM vpn_connections WHERE enabled ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|r| {
            let number = |v: i32| {
                u16::try_from(v).map_err(|_| CoreError::Validation("invalid number".into()))
            };
            Ok(Connection {
                id: r.id,
                endpoint: HostPort::parse(&r.endpoint)?,
                peer_public_key: Key::parse(&r.peer_public_key)?,
                private_key: Key::parse(&secrets.decrypt(&r.private_key_enc)?)?,
                preshared_key: match r.preshared_key_enc {
                    Some(key) => Some(Key::parse(&secrets.decrypt(&key)?)?),
                    None => None,
                },
                local_address: r
                    .local_address
                    .parse()
                    .map_err(|_| CoreError::Validation("invalid local VPN address".into()))?,
                mtu: number(r.mtu)?,
                keepalive: number(r.keepalive)?,
                provider_networks: parse_networks(&r.provider_networks)?,
                stun_server: match r.stun_server.as_str() {
                    "" => None,
                    server => Some(HostPort::parse(server)?),
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test values only: 32 equal bytes.
    const KEY_A: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
    const KEY_B: &str = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";

    fn config(interface: &str, peer: &str) -> String {
        format!(
            "[Interface]\r\nPrivateKey = {KEY_A}\r\nAddress = 10.77.0.2/32, fd00::2/128\r\n{interface}\r\n\
             [Peer]\r\nPublicKey = {KEY_B} # gateway\r\nEndpoint = VPN.example.com:51820\r\n{peer}\r\n"
        )
    }

    #[test]
    fn imports_a_client_configuration() {
        let text = config(
            "DNS = 10.77.0.1",
            "AllowedIPs = 10.77.0.0/24\nPersistentKeepalive = 15",
        );
        let (mut input, notes) = parse_config(&text).unwrap();
        assert_eq!(
            notes,
            [
                ImportNote::Ipv6Ignored,
                ImportNote::DnsIgnored,
                ImportNote::AllowedIpsIgnored
            ]
        );
        assert!(!format!("{input:?}").contains(KEY_A));
        input.name = " Kunde A ".into();
        let input = input.normalize().unwrap();
        assert_eq!(input.name, "Kunde A");
        assert_eq!(input.endpoint, "vpn.example.com:51820");
        assert_eq!(input.local_address, "10.77.0.2");
        assert_eq!((input.mtu, input.keepalive), (DEFAULT_MTU, 15));
        assert_eq!(input.private_key.as_deref(), Some(KEY_A));
    }

    #[test]
    fn rejects_commands_and_unknown_settings() {
        for hook in ["PreUp", "PostUp", "predown", "POSTDOWN"] {
            let err = parse_config(&config(&format!("{hook} = reboot"), "")).unwrap_err();
            assert!(err.to_string().contains("contains a command"));
        }
        for (interface, peer) in [
            ("Table = 5", ""),
            ("FwMark = 1", ""),
            ("SaveConfig = true", ""),
            ("nonsense", ""),
            ("", "[Peer]"),
            ("", "Endpoint = other:1"),
            ("[Other]", ""),
        ] {
            assert!(
                parse_config(&config(interface, peer)).is_err(),
                "{interface} {peer}"
            );
        }
        assert!(parse_config("[Interface]\nPrivateKey = secret-value").is_err());
        // Messages do not repeat values.
        let err = parse_config("[Interface]\nsecret-value").unwrap_err();
        assert!(!err.to_string().contains("secret-value"));
    }

    #[test]
    fn rejects_bad_values() {
        let good = || {
            let mut input = parse_config(&config("", "")).unwrap().0;
            input.name = "A".into();
            input
        };
        assert!(good().normalize().is_ok());
        type Change = fn(&mut VpnInput);
        let changes: [Change; 9] = [
            |i| i.name = " ".into(),
            |i| i.endpoint = "host".into(),
            |i| i.peer_public_key = "abc".into(),
            |i| i.private_key = Some("abc".into()),
            |i| i.local_address = "203.0.113.9".into(),
            |i| i.mtu = 9000,
            |i| i.keepalive = -1,
            |i| i.provider_networks = vec!["0.0.0.0/0".into()],
            |i| i.stun_server = "stun".into(),
        ];
        for (n, change) in changes.iter().enumerate() {
            let mut input = good();
            change(&mut input);
            assert!(input.normalize().is_err(), "change {n}");
        }
    }
}
