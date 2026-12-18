//! Messages between TalkOps and the network service. Each field has a type
//! that rejects invalid values, so the service does not trust its client.

use std::fmt;
use std::net::Ipv4Addr;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Default socket; the directory is a volume that both containers share.
pub const DEFAULT_SOCKET: &str = "/run/talkops-net/net.sock";

/// Largest message in bytes.
pub const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Invalid(pub String);

fn invalid<T>(text: impl Into<String>) -> Result<T, Invalid> {
    Err(Invalid(text.into()))
}

/// A WireGuard key (32 bytes, base64). `Debug` does not show the value.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key(String);

impl Key {
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let text = text.trim();
        match STANDARD.decode(text) {
            Ok(bytes) if bytes.len() == 32 => Ok(Self(STANDARD.encode(bytes))),
            _ => invalid("a WireGuard key must be 32 bytes in base64"),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl TryFrom<String> for Key {
    type Error = Invalid;
    fn try_from(text: String) -> Result<Self, Invalid> {
        Self::parse(&text)
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.0
    }
}

/// Host name or IPv4 address with a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HostPort {
    pub host: String,
    pub port: u16,
}

impl HostPort {
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let Some((host, port)) = text.trim().rsplit_once(':') else {
            return invalid(
                "the address needs a host and a port, for example vpn.example.com:51820",
            );
        };
        let port = match port.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => return invalid("invalid port"),
        };
        let label = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        if host.len() > 253 || !host.split('.').all(label) {
            return invalid("invalid host name or IPv4 address");
        }
        Ok(Self {
            host: host.to_ascii_lowercase(),
            port,
        })
    }
}

impl fmt::Display for HostPort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

impl TryFrom<String> for HostPort {
    type Error = Invalid;
    fn try_from(text: String) -> Result<Self, Invalid> {
        Self::parse(&text)
    }
}

impl From<HostPort> for String {
    fn from(v: HostPort) -> Self {
        v.to_string()
    }
}

/// IPv4 network. A single address has the prefix length 32.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cidr {
    addr: Ipv4Addr,
    len: u8,
}

impl Cidr {
    pub fn new(addr: Ipv4Addr, len: u8) -> Result<Self, Invalid> {
        if len > 32 {
            return invalid("invalid prefix length");
        }
        Ok(Self {
            addr: Ipv4Addr::from(u32::from(addr) & Self::mask(len)),
            len,
        })
    }

    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let text = text.trim();
        let (addr, len) = text.split_once('/').unwrap_or((text, "32"));
        match (addr.parse(), len.parse()) {
            (Ok(addr), Ok(len)) => Self::new(addr, len),
            _ => invalid(format!("not an IPv4 address or network: {text}")),
        }
    }

    fn mask(len: u8) -> u32 {
        u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0)
    }

    pub fn contains(&self, addr: Ipv4Addr) -> bool {
        u32::from(addr) & Self::mask(self.len) == u32::from(self.addr)
    }

    pub fn network(&self) -> Ipv4Addr {
        self.addr
    }

    pub fn prefix_len(&self) -> u8 {
        self.len
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.len)
    }
}

impl TryFrom<String> for Cidr {
    type Error = Invalid;
    fn try_from(text: String) -> Result<Self, Invalid> {
        Self::parse(&text)
    }
}

impl From<Cidr> for String {
    fn from(v: Cidr) -> Self {
        v.to_string()
    }
}

/// The local address must be private (RFC 1918 or 100.64.0.0/10), so a
/// connection cannot take over a public address.
pub fn check_local_address(addr: Ipv4Addr) -> Result<(), Invalid> {
    let shared = u32::from(addr) >> 22 == u32::from(Ipv4Addr::new(100, 64, 0, 0)) >> 22;
    if addr.is_private() || shared {
        Ok(())
    } else {
        invalid("the local VPN address must be a private IPv4 address")
    }
}

/// 576 is the smallest IPv4 packet that each host accepts.
pub fn check_mtu(mtu: u16) -> Result<(), Invalid> {
    if (576..=1500).contains(&mtu) {
        Ok(())
    } else {
        invalid("the MTU must be between 576 and 1500")
    }
}

/// Provider networks that can start SIP or RTP traffic through the tunnel.
/// A very large network is an error: it would switch the filter off.
pub fn check_provider_networks(networks: &[Cidr]) -> Result<(), Invalid> {
    if networks.len() > 32 {
        return invalid("too many provider networks (maximum 32)");
    }
    if networks.iter().any(|n| n.prefix_len() < 8) {
        return invalid("a provider network needs a prefix length of 8 or more");
    }
    Ok(())
}

/// One enabled VPN connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub id: Uuid,
    pub endpoint: HostPort,
    pub peer_public_key: Key,
    pub private_key: Key,
    pub preshared_key: Option<Key>,
    pub local_address: Ipv4Addr,
    pub mtu: u16,
    /// Seconds; 0 switches it off.
    pub keepalive: u16,
    pub provider_networks: Vec<Cidr>,
    /// Server for the check of the Internet path and the public address.
    pub stun_server: Option<HostPort>,
}

impl Connection {
    pub fn validate(&self) -> Result<(), Invalid> {
        check_local_address(self.local_address)?;
        check_mtu(self.mtu)?;
        check_provider_networks(&self.provider_networks)
    }

    pub fn names(&self) -> Names {
        Names::new(self.id)
    }
}

/// Resource names of a connection. Users cannot select them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// WireGuard interface.
    pub wireguard: String,
    /// Dummy interface that has the local address.
    pub dummy: String,
    pub table: u32,
}

pub const WIREGUARD_PREFIX: &str = "talkwg-";
pub const DUMMY_PREFIX: &str = "talksip-";
/// The managed routing tables are `TABLE_BASE` plus 24 bits of the ID.
pub const TABLE_BASE: u32 = 0x5400_0000;

impl Names {
    pub fn new(id: Uuid) -> Self {
        let b = id.as_bytes();
        Self::from_tag(u32::from_be_bytes([0, b[0], b[1], b[2]]))
    }

    fn from_tag(tag: u32) -> Self {
        Self {
            wireguard: format!("{WIREGUARD_PREFIX}{tag:06x}"),
            dummy: format!("{DUMMY_PREFIX}{tag:06x}"),
            table: TABLE_BASE | tag,
        }
    }

    /// The names that belong to an existing managed interface.
    pub fn from_interface(name: &str) -> Option<Self> {
        let tag = name
            .strip_prefix(WIREGUARD_PREFIX)
            .or_else(|| name.strip_prefix(DUMMY_PREFIX))?;
        if tag.len() != 6 {
            return None;
        }
        let names = Self::from_tag(u32::from_str_radix(tag, 16).ok()?);
        (names.wireguard == name || names.dummy == name).then_some(names)
    }

    pub fn is_managed_table(table: u32) -> bool {
        table & 0xff00_0000 == TABLE_BASE
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Replaces the complete list. Connections that are not in it are removed.
    Apply { connections: Vec<Connection> },
    /// Current state of all connections.
    Status,
    /// Checks the Internet path of one connection now.
    Check { id: Uuid },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    /// Error of the request or of the complete host configuration.
    pub error: Option<String>,
    /// False until the service has received a list after its start.
    pub configured: bool,
    pub connections: Vec<Status>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The host configuration failed.
    Error,
    /// The tunnel has no current handshake.
    NoHandshake,
    /// The handshake is current, but the Internet path is not checked.
    Handshake,
    /// The handshake is current, but the last Internet check failed.
    NoInternet,
    /// The tunnel and the Internet path work.
    Ready,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub id: Uuid,
    pub state: State,
    /// Endpoint address that WireGuard uses now.
    pub endpoint: Option<String>,
    pub handshake_age_secs: Option<u64>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Public address of the customer line from the last good check.
    pub public_address: Option<Ipv4Addr>,
    /// Age of the last check, good or bad.
    pub check_age_secs: Option<u64>,
    /// Last error of the configuration, the endpoint or the check.
    pub error: Option<String>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn key(byte: u8) -> Key {
        Key::parse(&STANDARD.encode([byte; 32])).unwrap()
    }

    pub fn connection(tag: u8, address: &str) -> Connection {
        let mut id = [0u8; 16];
        id[2] = tag;
        Connection {
            id: Uuid::from_bytes(id),
            endpoint: HostPort::parse("vpn.example.com:51820").unwrap(),
            peer_public_key: key(1),
            private_key: key(2),
            preshared_key: None,
            local_address: address.parse().unwrap(),
            mtu: 1432,
            keepalive: 25,
            provider_networks: vec![],
            stun_server: None,
        }
    }

    #[test]
    fn keys_are_checked_and_hidden() {
        assert!(Key::parse("abc").is_err());
        assert!(Key::parse(&STANDARD.encode([1; 31])).is_err());
        assert!(Key::parse("x\nPostUp = reboot").is_err());
        let c = connection(1, "10.0.0.2");
        assert!(!format!("{c:?}").contains(key(2).as_str()));
    }

    #[test]
    fn hosts_and_networks() {
        assert!(HostPort::parse("203.0.113.1:51820").is_ok());
        for bad in [
            "host", "a b:1", "-x:1", "a:0", "a:70000", "a;id:1", "a..b:1", "[::1]:1", ":1",
        ] {
            assert!(HostPort::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(
            Cidr::parse("217.0.5.9/16").unwrap().to_string(),
            "217.0.0.0/16"
        );
        assert_eq!(Cidr::parse("1.2.3.4").unwrap().to_string(), "1.2.3.4/32");
        assert!(
            Cidr::parse("0.0.0.0/0")
                .unwrap()
                .contains(Ipv4Addr::new(9, 9, 9, 9))
        );
        assert!(
            !Cidr::parse("10.0.0.0/24")
                .unwrap()
                .contains(Ipv4Addr::new(10, 0, 1, 1))
        );
        assert!(Cidr::parse("1.2.3.4/33").is_err());
        assert!(check_provider_networks(&[Cidr::parse("0.0.0.0/0").unwrap()]).is_err());
        assert!(check_local_address(Ipv4Addr::new(100, 127, 0, 1)).is_ok());
        assert!(check_local_address(Ipv4Addr::new(100, 128, 0, 1)).is_err());
        assert!(check_local_address(Ipv4Addr::new(8, 8, 8, 8)).is_err());
    }

    #[test]
    fn names_fit_and_convert_back() {
        let names = Names::new(Uuid::from_u128(u128::MAX));
        assert!(names.wireguard.len() <= 15 && names.dummy.len() <= 15);
        assert!(Names::is_managed_table(names.table));
        assert_eq!(Names::from_interface(&names.wireguard), Some(names.clone()));
        assert_eq!(Names::from_interface(&names.dummy), Some(names));
        for other in ["talkwg-1", "talkwg-zzzzzz", "wg0", "eth0", "talksip-ABCDEF"] {
            assert_eq!(Names::from_interface(other), None);
        }
        assert!(!Names::is_managed_table(254));
    }

    #[test]
    fn messages_reject_unknown_fields_and_bad_values() {
        let good = serde_json::to_value(Request::Apply {
            connections: vec![connection(1, "10.0.0.2")],
        })
        .unwrap();
        assert!(serde_json::from_value::<Request>(good.clone()).is_ok());
        let mut hook = good.clone();
        hook["connections"][0]["post_up"] = "reboot".into();
        assert!(serde_json::from_value::<Request>(hook).is_err());
        let mut host = good;
        host["connections"][0]["endpoint"] = "a$(id):1".into();
        assert!(serde_json::from_value::<Request>(host).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"op":"exec","cmd":"id"}"#).is_err());
    }
}
