//! Kernel state of the managed resources: interfaces, policy rules, routes,
//! firewall and WireGuard. `ip`, `nft` and `wg` run with fixed argument
//! lists, never through a shell. Keys go to `wg` on standard input.
//!
//! Order matters: both guards of ADR 0056 exist before an address appears,
//! and they stay until the address is gone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use uuid::Uuid;

use crate::proto::{Cidr, Connection, HostPort, Names};

/// Priority of all managed policy rules. It is before the rules of common
/// VPN software (Tailscale uses 5210 and higher).
const RULE_PRIORITY: u32 = 700;
/// Metric of the `unreachable` route, higher than the tunnel route.
const GUARD_METRIC: &str = "4278198272";
const TUNNEL_METRIC: &str = "100";
const NFT_TABLE: &str = "talkops_vpn";
/// WireGuard makes a new handshake after 120 s. After this time without one,
/// the endpoint address can be old (same value as `reresolve-dns`).
pub const HANDSHAKE_STALE: u64 = 135;
const RESOLVE_INTERVAL: Duration = Duration::from_secs(30);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

/// Runs one program. A trait, so tests can record the commands.
pub trait Runner: Send + Sync {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> impl Future<Output = Result<String, String>> + Send;
}

pub struct System;

impl Runner for System {
    async fn run(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> Result<String, String> {
        use std::process::Stdio;
        use tokio::io::AsyncWriteExt;

        let mut child = tokio::process::Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("cannot start {program}: {e}"))?;
        let work = async {
            if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
                // The program can stop early; its exit status has the reason.
                let _ = pipe.write_all(text.as_bytes()).await;
            }
            child.wait_with_output().await
        };
        let out = tokio::time::timeout(COMMAND_TIMEOUT, work)
            .await
            .map_err(|_| format!("{program} did not finish in time"))?
            .map_err(|e| format!("{program}: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else if program == "wg" {
            // `wg` repeats a bad configuration line in its message. The line
            // can contain a key, so its message is not used.
            Err("WireGuard rejected the configuration".into())
        } else {
            let text = String::from_utf8_lossy(&out.stderr);
            let detail = text.lines().next().unwrap_or("no message");
            Err(format!("{program}: {detail}"))
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct Interface {
    ifname: String,
    addr_info: Vec<AddrInfo>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct AddrInfo {
    family: String,
    local: String,
    prefixlen: u8,
}

impl Interface {
    fn ipv4(&self) -> impl Iterator<Item = (Ipv4Addr, u8)> + '_ {
        self.addr_info
            .iter()
            .filter(|a| a.family == "inet")
            .filter_map(|a| Some((a.local.parse().ok()?, a.prefixlen)))
    }
}

#[derive(Debug, Deserialize)]
struct Rule {
    priority: u32,
    #[serde(default)]
    src: String,
    #[serde(default)]
    table: String,
}

/// Result of one reconciliation.
#[derive(Debug, Default, Clone)]
pub struct Outcome {
    /// The complete configuration failed.
    pub error: Option<String>,
    /// Errors of single connections.
    pub connections: HashMap<Uuid, String>,
}

struct Tunnel {
    config: String,
    resolved: Instant,
}

/// What WireGuard reports for a tunnel.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counters {
    pub endpoint: Option<String>,
    pub handshake_age_secs: Option<u64>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub struct Host<R> {
    runner: R,
    /// Firewall text that was loaded last, and how `nft` lists it.
    firewall: Option<(String, String)>,
    tunnels: HashMap<Uuid, Tunnel>,
}

impl<R: Runner> Host<R> {
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            firewall: None,
            tunnels: HashMap::new(),
        }
    }

    async fn ip(&self, args: &[&str]) -> Result<String, String> {
        self.runner.run("ip", args, None).await
    }

    async fn interfaces(&self) -> Result<Vec<Interface>, String> {
        let text = self.ip(&["-j", "addr", "show"]).await?;
        serde_json::from_str(&text).map_err(|e| format!("cannot read the interfaces: {e}"))
    }

    async fn rules(&self) -> Result<Vec<Rule>, String> {
        let text = self.ip(&["-4", "-j", "-N", "rule", "show"]).await?;
        serde_json::from_str(&text).map_err(|e| format!("cannot read the policy rules: {e}"))
    }

    /// Brings the kernel in line with the list. Safe to repeat.
    pub async fn reconcile(&mut self, wanted: &[Connection]) -> Outcome {
        let mut outcome = Outcome::default();
        if let Err(error) = self.try_reconcile(wanted, &mut outcome).await {
            outcome.error = Some(error);
        }
        outcome
    }

    async fn try_reconcile(
        &mut self,
        wanted: &[Connection],
        outcome: &mut Outcome,
    ) -> Result<(), String> {
        let interfaces = self.interfaces().await?;
        let rules = self.rules().await?;
        let mut active: Vec<&Connection> = Vec::new();
        for c in wanted {
            match conflict(c, &active, &interfaces) {
                None => active.push(c),
                Some(error) => {
                    outcome.connections.insert(c.id, error);
                }
            }
        }
        self.tunnels
            .retain(|id, _| active.iter().any(|c| c.id == *id));

        // Guards for all wanted addresses and for those still to remove.
        let tables: BTreeSet<u32> = active.iter().map(|c| c.names().table).collect();
        let managed: Vec<(&Interface, Names)> = interfaces
            .iter()
            .filter_map(|i| Some((i, Names::from_interface(&i.ifname)?)))
            .collect();
        let active_guards: BTreeMap<Ipv4Addr, String> = active
            .iter()
            .map(|c| (c.local_address, c.names().wireguard))
            .collect();
        let mut guards = active_guards.clone();
        let mut old_addresses = Vec::new();
        for (interface, names) in &managed {
            for (addr, len) in interface.ipv4() {
                let keep = active.iter().any(|c| {
                    c.local_address == addr && c.names().dummy == interface.ifname && len == 32
                });
                if !keep {
                    guards
                        .entry(addr)
                        .or_insert_with(|| names.wireguard.clone());
                    old_addresses.push((addr, len, interface.ifname.clone()));
                }
            }
        }
        self.load_firewall(&firewall(&guards, &active)).await?;

        // Remove resources without a connection: addresses first.
        for (addr, len, interface) in &old_addresses {
            self.ip(&["addr", "del", &format!("{addr}/{len}"), "dev", interface])
                .await?;
        }
        for (interface, names) in &managed {
            if !tables.contains(&names.table) {
                self.ip(&["link", "del", "dev", &interface.ifname]).await?;
                self.flush_table(names.table).await;
            }
        }
        for rule in &rules {
            let Ok(table) = rule.table.parse::<u32>() else {
                continue;
            };
            let wanted = active
                .iter()
                .any(|c| c.names().table == table && c.local_address.to_string() == rule.src);
            if rule.priority == RULE_PRIORITY && Names::is_managed_table(table) && !wanted {
                self.rule("del", &rule.src, table).await?;
                if !tables.contains(&table) {
                    self.flush_table(table).await;
                }
            }
        }
        if !old_addresses.is_empty() {
            self.load_firewall(&firewall(&active_guards, &active))
                .await?;
        }

        for c in active {
            if let Err(error) = self.configure(c, &interfaces, &rules).await {
                outcome.connections.insert(c.id, error);
            }
        }
        Ok(())
    }

    async fn rule(&self, action: &str, src: &str, table: u32) -> Result<String, String> {
        let (priority, table) = (RULE_PRIORITY.to_string(), table.to_string());
        self.ip(&[
            "-4", "rule", action, "priority", &priority, "from", src, "lookup", &table,
        ])
        .await
    }

    /// An empty table is an error for `ip`; that is the wanted state here.
    async fn flush_table(&self, table: u32) {
        let _ = self
            .ip(&["-4", "route", "flush", "table", &table.to_string()])
            .await;
    }

    /// Loads the firewall table in one transaction. Skips the load while the
    /// kernel still has the same rules.
    async fn load_firewall(&mut self, text: &str) -> Result<(), String> {
        let list = ["-s", "list", "table", "inet", NFT_TABLE];
        if let Some((loaded, listing)) = &self.firewall
            && loaded == text
            && (listing.is_empty()
                || self.runner.run("nft", &list, None).await.as_ref() == Ok(listing))
        {
            return Ok(());
        }
        self.firewall = None;
        self.runner.run("nft", &["-f", "-"], Some(text)).await?;
        let listing = if text.contains("chain") {
            self.runner.run("nft", &list, None).await?
        } else {
            String::new()
        };
        self.firewall = Some((text.to_owned(), listing));
        Ok(())
    }

    async fn configure(
        &mut self,
        c: &Connection,
        interfaces: &[Interface],
        rules: &[Rule],
    ) -> Result<(), String> {
        let Names {
            wireguard,
            dummy,
            table,
        } = c.names();
        let exists = |name: &str| interfaces.iter().any(|i| i.ifname == name);
        let table_text = table.to_string();
        let src = c.local_address.to_string();

        self.ip(&[
            "-4",
            "route",
            "replace",
            "unreachable",
            "default",
            "metric",
            GUARD_METRIC,
            "table",
            &table_text,
        ])
        .await?;
        if !rules
            .iter()
            .any(|r| r.priority == RULE_PRIORITY && r.src == src && r.table == table_text)
        {
            self.rule("add", &src, table).await?;
        }
        if !exists(&dummy) {
            self.ip(&["link", "add", "name", &dummy, "type", "dummy"])
                .await?;
        }
        self.ip(&["link", "set", "dev", &dummy, "up"]).await?;
        self.ip(&["addr", "replace", &format!("{src}/32"), "dev", &dummy])
            .await?;

        let created = !exists(&wireguard);
        if created {
            self.ip(&["link", "add", "name", &wireguard, "type", "wireguard"])
                .await
                .map_err(|e| format!("cannot create the WireGuard interface: {e}"))?;
        }
        let config = wireguard_config(c);
        // The comment makes an endpoint change visible.
        let known = format!("{config}# {}\n", c.endpoint);
        let changed = created
            || self
                .tunnels
                .get(&c.id)
                .is_none_or(|tunnel| tunnel.config != known);
        if changed {
            self.tunnels.remove(&c.id);
            self.runner
                .run("wg", &["syncconf", &wireguard, "/dev/stdin"], Some(&config))
                .await?;
        }
        self.ip(&[
            "link",
            "set",
            "dev",
            &wireguard,
            "mtu",
            &c.mtu.to_string(),
            "up",
        ])
        .await?;
        self.ip(&[
            "-4",
            "route",
            "replace",
            "default",
            "dev",
            &wireguard,
            "metric",
            TUNNEL_METRIC,
            "table",
            &table_text,
        ])
        .await?;
        self.refresh_endpoint(c, &wireguard, known, changed).await
    }

    /// Resolves the endpoint name after a change, and again while the tunnel
    /// has no current handshake. WireGuard itself does not do this.
    async fn refresh_endpoint(
        &mut self,
        c: &Connection,
        interface: &str,
        known: String,
        changed: bool,
    ) -> Result<(), String> {
        if !changed {
            let age = self.counters(c).await.handshake_age_secs;
            let recent = self
                .tunnels
                .get(&c.id)
                .is_some_and(|t| t.resolved.elapsed() < RESOLVE_INTERVAL);
            if recent || age.is_some_and(|a| a < HANDSHAKE_STALE) {
                return Ok(());
            }
        }
        self.tunnels.insert(
            c.id,
            Tunnel {
                config: known,
                resolved: Instant::now(),
            },
        );
        let endpoint = resolve(&c.endpoint, false).await?.to_string();
        self.runner
            .run(
                "wg",
                &[
                    "set",
                    interface,
                    "peer",
                    c.peer_public_key.as_str(),
                    "endpoint",
                    &endpoint,
                ],
                None,
            )
            .await?;
        Ok(())
    }

    /// One value of the single peer: `<public key>\t<value>[\t<value>]`.
    /// `wg show … dump` contains the private key, so it is not used.
    async fn show(&self, interface: &str, what: &str) -> Vec<String> {
        let text = self
            .runner
            .run("wg", &["show", interface, what], None)
            .await
            .unwrap_or_default();
        text.lines()
            .next()
            .map(|l| l.split('\t').skip(1).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub async fn counters(&self, c: &Connection) -> Counters {
        let name = c.names().wireguard;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut out = Counters {
            endpoint: self.show(&name, "endpoints").await.into_iter().next(),
            ..Default::default()
        };
        out.endpoint = out.endpoint.filter(|e| e != "(none)");
        out.handshake_age_secs = self
            .show(&name, "latest-handshakes")
            .await
            .first()
            .and_then(|t| t.parse::<u64>().ok())
            .filter(|t| *t > 0)
            .map(|t| now.saturating_sub(t));
        if let [rx, tx] = self.show(&name, "transfer").await.as_slice() {
            out.rx_bytes = rx.parse().unwrap_or(0);
            out.tx_bytes = tx.parse().unwrap_or(0);
        }
        out
    }
}

/// Reason why a connection cannot be active, or `None`.
fn conflict(c: &Connection, active: &[&Connection], interfaces: &[Interface]) -> Option<String> {
    if let Err(error) = c.validate() {
        return Some(error.to_string());
    }
    let names = c.names();
    if active
        .iter()
        .any(|o| o.local_address == c.local_address || o.names() == names)
    {
        return Some("another VPN connection uses the same local address or ID".into());
    }
    let configured = interfaces
        .iter()
        .any(|i| i.ifname == names.dummy && i.ipv4().any(|(a, _)| a == c.local_address));
    for interface in interfaces {
        if Names::from_interface(&interface.ifname).is_some() {
            continue;
        }
        for (addr, len) in interface.ipv4() {
            // A policy rule for a host address would cut the host off.
            let inside = Cidr::new(addr, len).is_ok_and(|net| net.contains(c.local_address));
            if addr == c.local_address || (inside && !configured) {
                return Some(format!(
                    "the local VPN address is in use on this host or in a network of interface {}",
                    interface.ifname
                ));
            }
        }
    }
    None
}

/// The complete firewall table. The first two lines make the load work with
/// and without an existing table.
fn firewall(guards: &BTreeMap<Ipv4Addr, String>, active: &[&Connection]) -> String {
    let mut out = format!("table inet {NFT_TABLE} {{}}\ndelete table inet {NFT_TABLE}\n");
    if guards.is_empty() {
        return out;
    }
    let (mut output, mut input, mut forward) = (String::new(), String::new(), String::new());
    for (addr, wg) in guards {
        let _ = writeln!(
            output,
            "ip saddr {addr} oifname != {{ \"{wg}\", \"lo\" }} counter drop"
        );
        // Other interfaces must not reach the profile without SIP logins.
        let _ = writeln!(
            input,
            "ip daddr {addr} iifname != {{ \"{wg}\", \"lo\" }} counter drop"
        );
        let _ = writeln!(
            input,
            "iifname \"{wg}\" ip daddr {addr} ct state established,related accept"
        );
        let networks = active
            .iter()
            .find(|c| c.local_address == *addr)
            .map(|c| merge(&c.provider_networks))
            .unwrap_or_default();
        if !networks.is_empty() {
            let _ = writeln!(
                input,
                "iifname \"{wg}\" ip saddr {{ {} }} ip daddr {addr} meta l4proto {{ tcp, udp }} accept",
                networks.join(", ")
            );
        }
        let _ = writeln!(input, "iifname \"{wg}\" counter drop");
        // The host is not a router between the customer and other networks.
        let _ = writeln!(forward, "iifname \"{wg}\" counter drop");
        let _ = writeln!(forward, "oifname \"{wg}\" counter drop");
    }
    let _ = write!(
        out,
        "table inet {NFT_TABLE} {{\n\
         chain output {{\ntype filter hook output priority 0; policy accept;\n{output}}}\n\
         chain input {{\ntype filter hook input priority 0; policy accept;\n{input}}}\n\
         chain forward {{\ntype filter hook forward priority 0; policy accept;\n{forward}}}\n}}\n"
    );
    out
}

/// Removes networks that another one contains: `nft` rejects overlaps.
fn merge(networks: &[Cidr]) -> Vec<String> {
    let mut sorted = networks.to_vec();
    sorted.sort_by_key(Cidr::prefix_len);
    let mut out: Vec<Cidr> = Vec::new();
    for n in sorted {
        if !out.iter().any(|o| o.contains(n.network())) {
            out.push(n);
        }
    }
    out.iter().map(Cidr::to_string).collect()
}

/// Configuration for `wg syncconf`. `AllowedIPs` only selects the peer; the
/// service adds no route to the main table.
fn wireguard_config(c: &Connection) -> String {
    let mut out = format!(
        "[Interface]\nPrivateKey = {}\n[Peer]\nPublicKey = {}\n",
        c.private_key.as_str(),
        c.peer_public_key.as_str()
    );
    if let Some(key) = &c.preshared_key {
        let _ = writeln!(out, "PresharedKey = {}", key.as_str());
    }
    let _ = writeln!(
        out,
        "AllowedIPs = 0.0.0.0/0\nPersistentKeepalive = {}",
        c.keepalive
    );
    out
}

/// First address of a host, IPv4 before IPv6. `v4_only` for the inner path.
pub async fn resolve(target: &HostPort, v4_only: bool) -> Result<SocketAddr, String> {
    let lookup = tokio::net::lookup_host((target.host.as_str(), target.port));
    let addresses: Vec<SocketAddr> = tokio::time::timeout(Duration::from_secs(5), lookup)
        .await
        .ok()
        .and_then(Result::ok)
        .map(Iterator::collect)
        .unwrap_or_default();
    addresses
        .iter()
        .find(|a| a.is_ipv4())
        .or(addresses.first().filter(|_| !v4_only))
        .copied()
        .ok_or_else(|| format!("cannot resolve {}", target.host))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::proto::tests::{connection, key};

    /// Answers queries with fixed text and records all commands.
    #[derive(Default)]
    struct Fake {
        interfaces: &'static str,
        rules: &'static str,
        fail: &'static str,
        log: Mutex<Vec<String>>,
        stdin: Mutex<Vec<String>>,
    }

    impl Runner for Fake {
        async fn run(&self, p: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
            let line = format!("{p} {}", args.join(" "));
            self.log.lock().unwrap().push(line.clone());
            self.stdin.lock().unwrap().extend(stdin.map(str::to_owned));
            if !self.fail.is_empty() && line.contains(self.fail) {
                return Err("failed".into());
            }
            Ok(match line.as_str() {
                "ip -j addr show" => self.interfaces,
                "ip -4 -j -N rule show" => self.rules,
                _ => "",
            }
            .to_owned())
        }
    }

    const LAN: &str = r#"[{},{"ifname":"eth0","addr_info":[
        {"family":"inet","local":"192.168.10.2","prefixlen":24},
        {"family":"inet6","local":"fe80::1","prefixlen":64}]}]"#;

    fn lan(fail: &'static str) -> Host<Fake> {
        Host::new(Fake {
            interfaces: LAN,
            rules: "[]",
            fail,
            ..Default::default()
        })
    }

    fn conn(tag: u8, addr: &str) -> Connection {
        let mut c = connection(tag, addr);
        // No name service in unit tests.
        c.endpoint = HostPort::parse("203.0.113.1:51820").unwrap();
        c
    }

    fn position(log: &[String], text: &str) -> usize {
        log.iter()
            .position(|l| l.contains(text))
            .unwrap_or_else(|| panic!("{text} not in {log:#?}"))
    }

    #[tokio::test]
    async fn guards_come_before_the_address() {
        let mut host = lan("");
        let outcome = host.reconcile(&[conn(1, "10.77.0.2")]).await;
        assert!(outcome.error.is_none() && outcome.connections.is_empty());
        let log = host.runner.log.lock().unwrap().clone();
        let address = position(&log, "addr replace 10.77.0.2/32 dev talksip-000001");
        assert!(position(&log, "nft -f -") < address);
        assert!(position(&log, "route replace unreachable default") < address);
        assert!(
            position(
                &log,
                "rule add priority 700 from 10.77.0.2 lookup 1409286145"
            ) < address
        );
        assert!(address < position(&log, "link add name talkwg-000001"));
        position(&log, "endpoint 203.0.113.1:51820");
        // No secret on a command line.
        let secret = key(2);
        assert!(!log.iter().any(|l| l.contains(secret.as_str())));
        let stdin = host.runner.stdin.lock().unwrap();
        assert!(stdin.iter().any(|s| s.contains(secret.as_str())));
    }

    #[tokio::test]
    async fn no_address_without_guards() {
        for fail in ["nft -f", "unreachable", "rule add"] {
            let mut host = lan(fail);
            let outcome = host.reconcile(&[conn(1, "10.77.0.2")]).await;
            assert!(outcome.error.is_some() || !outcome.connections.is_empty());
            let log = host.runner.log.lock().unwrap();
            assert!(!log.iter().any(|l| l.contains("addr replace")), "{fail}");
        }
    }

    #[tokio::test]
    async fn removes_only_managed_resources() {
        let mut host = Host::new(Fake {
            interfaces: r#"[
                {"ifname":"wg0","addr_info":[{"family":"inet","local":"10.9.0.1","prefixlen":24}]},
                {"ifname":"talksip-000001","addr_info":[{"family":"inet","local":"10.77.0.2","prefixlen":32}]},
                {"ifname":"talkwg-000001","addr_info":[]}]"#,
            rules: r#"[{"priority":0,"src":"all","table":"255"},
                {"priority":700,"src":"10.77.0.2","table":"1409286145"},
                {"priority":700,"src":"10.9.0.1","table":"200"}]"#,
            ..Default::default()
        });
        assert!(host.reconcile(&[]).await.error.is_none());
        let log = host.runner.log.lock().unwrap().clone();
        let removed: Vec<_> = log.iter().filter(|l| l.contains(" del ")).collect();
        assert_eq!(
            removed,
            [
                "ip addr del 10.77.0.2/32 dev talksip-000001",
                "ip link del dev talksip-000001",
                "ip link del dev talkwg-000001",
                "ip -4 rule del priority 700 from 10.77.0.2 lookup 1409286145",
            ]
        );
        // The guard stays until the address is gone.
        let stdin = host.runner.stdin.lock().unwrap();
        assert!(stdin[0].contains("ip saddr 10.77.0.2 oifname"));
        assert!(!stdin.last().unwrap().contains("chain"));
        assert!(position(&log, "nft -f -") < position(&log, "addr del"));
    }

    #[tokio::test]
    async fn rejects_addresses_of_the_host() {
        let mut host = lan("");
        let list = [
            conn(1, "192.168.10.2"),
            conn(2, "192.168.10.77"),
            conn(3, "10.77.0.2"),
            conn(4, "10.77.0.2"),
        ];
        let errors = host.reconcile(&list).await.connections;
        for (c, bad) in list.iter().zip([true, true, false, true]) {
            assert_eq!(errors.contains_key(&c.id), bad, "{}", c.local_address);
        }
        let log = host.runner.log.lock().unwrap();
        assert!(!log.iter().any(|l| l.contains("192.168.10.")));
    }

    #[test]
    fn firewall_text() {
        let mut c = conn(1, "10.77.0.2");
        c.provider_networks = ["217.0.5.0/24", "217.0.0.0/16", "217.0.5.0/24"]
            .map(|n| Cidr::parse(n).unwrap())
            .to_vec();
        let guards = BTreeMap::from([(c.local_address, c.names().wireguard)]);
        let text = firewall(&guards, &[&c]);
        assert!(text.contains("ip saddr { 217.0.0.0/16 } ip daddr 10.77.0.2"));
        assert!(
            text.contains(
                "ip saddr 10.77.0.2 oifname != { \"talkwg-000001\", \"lo\" } counter drop"
            )
        );
        assert!(!firewall(&BTreeMap::new(), &[]).contains("chain"));
    }
}
