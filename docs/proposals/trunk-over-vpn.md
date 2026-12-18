# Trunk over VPN

- State: Work packages 2, 3 and 4 are complete. Work package 1 (pilot) and
  work packages 5 and 6 are open. Trunks cannot use a VPN yet.
- Date: 2026-12-17 (Europe/Berlin).
- Base: `origin/main`, `3738444` (1.8.25).
- Review: The first draft was checked against the code at this base commit.
  The findings are part of this version.

- Prototype: work package 2 passed in a simulated network on 2026-12-18. See
  the [results](../research/trunk-over-vpn-prototype.md) and the accepted
  [ADR 0056](../adr/0056-trunk-over-vpn-network-service.md).

## Goal

Connect a customer SIP account to talk.neumeier.cloud through the customer
Internet connection. TalkOps acts as a WireGuard client. The customer router
provides the WireGuard server and Internet access for the tunnel traffic.
UniFi is the first target platform. The gateway model and versions are pending.

Each trunk selects one connection path:

| Path | Provider-facing traffic |
| --- | --- |
| Direct (default) | TalkOps main Internet connection |
| WireGuard connection | Selected customer Internet connection |

All accounts of a trunk inherit its path. Several trunks can use one VPN.
Other trunks continue to use their selected path during VPN setup and failure.
The VPN carries provider-facing SIP and RTP/RTCP, including return traffic.
The endpoint-facing call leg continues to use the normal TalkOps device path.

```mermaid
flowchart LR
    F[TalkOps / FreeSWITCH]
    F --> D[Profile external]
    D --> W[TalkOps Internet connection]
    W --> P[Direct SIP providers]
    F --> V[Profile per VPN]
    V --> T[WireGuard tunnel]
    T --> U[Customer UniFi gateway]
    U --> C[Customer Internet connection]
    C --> S[Customer SIP provider]
```

The motivating use case is a Telekom IP access account with registrar
`tel.t-online.de`. The preset `presets/trunks/telekom-ip-anschluss.yaml`
states that registration works only through the line that owns the number.
That preset is marked `untested`. Its notes name the STUN server
`stun.t-online.de`, but TalkOps does not put this value into the FreeSWITCH
configuration. Confirm the actual product, account requirements, and
connection restriction in the pilot. Do not apply this assumption to every
Telekom product.

## Current implementation

These statements were checked at the base commit.

- `crates/talkops-core/src/trunks.rs` stores trunks, accounts, and numbers.
  A trunk has no connection path field. `active_gateways()` reads the
  gateways of all tenants without a tenant filter.
- `crates/talkops-api/src/fsxml/sofia.rs` puts all trunk gateways in the
  `external` profile. The `internal` and `external` profiles bind SIP and
  RTP to one specific IPv4 address: `sip_ip`, or `$${local_ip_v4}` when
  `sip_ip` is empty. They do not bind to `0.0.0.0`. The `external` profile
  gets `ext-sip-ip` and `ext-rtp-ip` from the tenant setting `external_ip`.
- `crates/talkops-api/src/telephony.rs` uses the profile name `external`
  for `killgw`, `rescan`, and `restart`.
- `crates/talkops-api/src/routes/diagnostics.rs` uses `external` for
  `unregister all` and `register all`.
- `crates/talkops-api/src/fsxml/dialplan.rs` bridges gateway calls with
  `sofia/gateway/<name>/…`. This string has no profile name. Calls to a SIP
  address without a gateway use `sofia/external/sip:…`. These calls always
  use the direct path.
- `docker/freeswitch/conf/autoload_configs/sofia.conf.xml` has no profiles.
  FreeSWITCH gets all profiles from TalkOps through `mod_xml_curl`.
- FreeSWITCH and TalkOps use host networking. Their containers use
  `cap_drop: ALL` and `no-new-privileges`. They have no network
  administration capability.
- ADR 0016 rejected firewall changes from a container with `NET_ADMIN`
  because of Portainer compatibility. A network service that changes
  interfaces, routes, and firewall rules needs a new ADR.
- ADR 0053 rejects direct media for external forwarding. No other code sets
  `bypass_media`. Media for trunk calls stays anchored in FreeSWITCH.
- Domain records use `tenant_id`. The current UI uses `TenantId::DEFAULT`.
  This feature does not establish a complete hosted customer isolation model.

## Proposed routing design

Use the existing FreeSWITCH process for the first prototype. Create one
additional Sofia profile for each VPN connection. Bind both SIP and RTP to
the local address of that VPN connection. Assign only the gateways of that
connection to the additional profile. Keep direct gateways in `external`.
Because the existing profiles bind to specific addresses, a VPN profile can
use the same SIP port as `external` on a different address.

The dialplan does not change for gateway calls. FreeSWITCH gateway names are
global, so `sofia/gateway/<name>/…` selects the correct profile.

### Profile lifecycle

`sofia profile external rescan` adds gateways. It does not create a profile.

1. TalkOps starts a new VPN profile with `sofia profile <name> start` after
   the local VPN address exists.
2. TalkOps restarts only the affected VPN profile when its own settings
   change, for example its local address or its advertised addresses.
3. TalkOps stops the VPN profile before it removes the VPN connection.
4. When a trunk moves between profiles, TalkOps sends `killgw` to the old
   profile first. Then it sends `rescan` to the new profile. Gateway names
   are global, so the old gateway must not stay active.

FreeSWITCH refuses `stop` and `restart` in the first 10 seconds after a
profile start. TalkOps must read the command result and try again.

Do not depend on the limited bind retries of Sofia at FreeSWITCH start.
TalkOps owns the start of VPN profiles. It starts them again after a
FreeSWITCH restart and after VPN recovery. `reload_gateways`, the gateway
status, and the diagnostics need the profile name of each gateway.

### Stable local address

Put the local VPN address on a persistent dummy interface that the network
service manages. Do not put it only on the WireGuard interface. If the
WireGuard interface disappears, the Sofia sockets keep a valid local address.
Routing then decides whether traffic can leave.

### Source policy routing

Use source policy routing on the Linux host. Each VPN address selects a
separate routing table. That table has the WireGuard interface as the
Internet path. The main routing table keeps its existing default route.

Do not route by provider destination alone. Two trunks can use the same
registrar address but require different customer Internet connections.
Do not use the process UID as the selector. One FreeSWITCH process serves
both direct trunks and VPN trunks.

An `AllowedIPs` value of `0.0.0.0/0` can be necessary to reach provider and
media addresses through a peer. It must not install a host-wide default
route. Use one WireGuard interface with one peer for each VPN connection.
If the implementation uses `wg-quick`, set `Table = off` and manage the
policy tables directly. Keep the encrypted WireGuard transport on the normal
host Internet path.

FreeSWITCH computes `$${local_ip_v4}` from the default route. A wrong default
route through a tunnel would move the bind address of `internal` and
`external`. Test this case explicitly.

### Failure guard (kill switch)

An `ip rule from <address> lookup <table>` continues to the next rules when
the table has no matching route. Without a guard, traffic then uses the main
default route.

The prototype needed both guards. The route did not help after the table or
the policy rule was removed.

1. Add `unreachable default` with a high metric to each VPN table. The
   WireGuard default route has a lower metric.
2. Add a firewall rule as a second check. It drops traffic from each managed
   source address that does not leave through its WireGuard interface.
3. Apply both guards before the profile starts. Keep them during shutdown,
   recovery, and removal until the profile has stopped.
4. Include reverse-path filtering (`rp_filter`) in the routing tests.

### Address conflicts

The first version requires unique local VPN addresses. It rejects
overlapping configurations with a clear error. If overlapping customer
address ranges become a requirement, evaluate network namespaces and a
separate SIP/media gateway process for each connection. A Sofia profile
cannot put part of one FreeSWITCH process in a network namespace.

## WireGuard transport

- **Endpoint name:** Customer WAN addresses often change. The kernel resolves
  the endpoint host name only when the configuration is applied. The network
  service must resolve the endpoint again at intervals and after a handshake
  timeout, similar to `reresolve-dns` in `wireguard-tools`.
- **Reachability:** The customer gateway must accept WireGuard from the
  Internet. Carrier-grade NAT or DS-Lite on the customer line can prevent
  this. Check this before the pilot.
- **MTU:** When the customer WAN uses PPPoE (MTU 1492), set the WireGuard
  MTU to 1412 or less for an IPv6 outer path and to 1432 or less for an IPv4
  outer path. Large SIP messages over UDP otherwise become fragmented.
- **Keepalive:** Set `PersistentKeepalive` so that the customer gateway keeps
  the tunnel state during idle periods.

## DNS, NAT, and media

The UniFi gateway must forward VPN traffic to the correct customer WAN and
apply source NAT where necessary. A tunnel handshake does not prove that
this Internet path works. On a gateway with several WANs, select the line
that owns the SIP account and prevent unintended WAN failover for this
traffic. Check whether a SIP ALG on the gateway changes SIP messages.

Each VPN profile needs correct SIP Contact/Via and SDP media addresses.
Do not copy the TalkOps main public address into a VPN profile. If a VPN
profile uses `ext-sip-ip` or `ext-rtp-ip` with `stun:`, FreeSWITCH resolves
the value only when the profile starts. After a customer WAN address change,
the value is old. Then TalkOps must restart only that VPN profile. The
prototype showed that this STUN query does not use the tunnel: FreeSWITCH
does not bind it to `sip-ip`. Do not use `stun:` for a VPN profile. Find the
customer address with a separate query from the VPN address, then write it as
a literal value. Confirm NAT mappings,
inbound SIP reachability, and RTP/RTCP return routing with packet captures.
Set `rtp-timer-name` to `soft` in each VPN profile. Without this value,
FreeSWITCH waits for the first RTP packet before it sends an announcement.
Behind NAT, the provider cannot deliver that packet first.
Do not assume that address discovery alone fixes port mappings. Test after
an idle period and after the customer WAN address changes.

Sofia uses one resolver configuration (`/etc/resolv.conf`) for the full
process. DNS queries use the main path. A change to a Sofia profile does not
make DNS specific to a VPN. The Telekom restriction probably checks the
source address of SIP traffic, not the DNS answer. This assumption is not
verified. The prototype must prove a resolution strategy for A/AAAA and
applicable SRV/NAPTR records, including TTL changes and provider failover.
A fixed proxy address in the trunk overrides removes SRV failover. If the
existing process cannot provide the necessary behavior, evaluate a separate
SIP gateway before production work.

Start the pilot with IPv4. All Sofia profiles bind only IPv4 addresses
today, so SIP and RTP of a profile cannot leave over IPv6. The IPv6 risk
is mainly DNS. Add IPv6 only with equivalent routing and failure tests.
Keep media anchored in FreeSWITCH. Confirm that media cannot change to a
direct provider path during a call or a re-INVITE.

## Inbound protection

A VPN profile uses `auth-calls=false` and the `public` context, as
`external` does. The SIP login protection of ADR 0016 applies only to
directory lookups. Each host that can reach the tunnel address can send an
INVITE, for example a host in the customer LAN or a port forward on the
customer gateway.

- Restrict inbound SIP on each WireGuard interface with a firewall rule.
  Accept replies to traffic that TalkOps started and the provider address
  ranges of that trunk.
- Add a Sofia access control list for the VPN profile as a second check.
  ADR 0016 rejected Sofia lists as a block list for SIP logins, because a
  match can skip authentication. Here the list only permits the provider
  addresses on a profile without SIP logins. Confirm in the prototype that
  FreeSWITCH rejects an INVITE from an address that is not in the list.
- Do not create a port forward on the customer gateway unless the provider
  requires one.

## Configuration and operation

Proposed data model:

- `vpn_connections`: `id`, `tenant_id`, name, enabled state, endpoint,
  peer public key, encrypted private key and optional preshared key,
  local address, DNS settings, MTU, and keepalive.
- `trunks.connection_mode`: `direct` or `wireguard`, default `direct`.
- `trunks.vpn_connection_id`: required for `wireguard`, empty for `direct`.
  Use a database check constraint for this rule.
- Runtime interface names, profile names, and routing table IDs are managed
  identifiers. Derive them from the connection ID. Users cannot supply
  arbitrary command names or shell code.

`active_gateways()` must return the profile of each gateway.
`sofia::render` writes one profile for each enabled VPN connection.

Validate connection references within the tenant. Restrict changes to the
applicable administrator role. Record audit entries without secrets.
Reject deletion of a VPN that still has assigned trunks.

The UI provides a VPN connection form and a path selector on each trunk.
An administrator imports the client configuration that UniFi exports. Then
the administrator runs connection checks. Parse supported WireGuard fields
as data. Reject executable hooks such as `PreUp`, `PostUp`, `PreDown`, and
`PostDown`. Do not change the host DNS settings from an imported
configuration.

Store VPN secrets with the existing encrypted secret mechanism (ADR 0008).
Do not return private keys in list responses or diagnostic reports.

### Network service

Use a separate, restricted network service for interface, route, and
firewall changes. The web/API service and FreeSWITCH keep their current
privilege limits.

- The service runs with host networking and `NET_ADMIN`. This capability
  gives control of the full host network stack. Document this risk.
- The service accepts only structured operations for managed resources.
  It does not accept command lines.
- TalkOps connects to the service on a local socket only.
- The service restores managed resources after a host restart. It removes
  managed resources that have no valid configuration.
- `docker-compose.yml` uses only `image:`. The service must stay compatible
  with Portainer.
- The host needs the WireGuard kernel module or a userspace implementation
  with access to `/dev/net/tun`. Document both requirements.

### Status and recovery

Show these states separately: VPN handshake, Internet path check, observed
public address, SIP registration, and last error. An old handshake alone
must not mark a connection as ready. DNS or SIP failure must be different
from VPN failure in the status. Recovery retries only the affected
connection and profile. Existing calls can fail when their customer Internet
path fails. A restart of a VPN profile does not interrupt calls on
`external`.

Proposed APIs: VPN CRUD, a connection test operation, and runtime status.
Exact route names remain part of the implementation design. Keep all user
interface strings in the existing English and German translation files.

## Development task

Title: Add a selectable WireGuard Internet path to SIP trunks.

User story: As the TalkOps operator, I can assign a customer VPN to a trunk.
TalkOps then registers the SIP accounts of the customer and carries calls
through the Internet connection of that customer. Direct trunks continue to
use the TalkOps main Internet connection.

### Work packages

1. Prove the network path with a UniFi gateway and a real customer SIP
   account. Record the gateway model, UniFi OS, Network version, WAN type,
   MTU, DNS behavior, NAT behavior, SIP ALG state, and measured call results.
   Use an ordinary test destination.
2. Verify source routing, the failure guard, profile binding, resolver
   behavior, and return media with one direct trunk and one VPN trunk active
   at the same time. Choose the final runtime architecture from these
   results.
3. Add a proposed ADR for the network service and its privileges. This ADR
   amends ADR 0016. Update or supersede ADR 0007 if the deployment changes.
4. Add migrations, domain validation, encrypted configuration, APIs, audit
   records, and the managed network service.
5. Add profile generation, the profile lifecycle, profile-aware gateway
   reloads and diagnostics, readiness state, recovery, and safe connection
   changes.
6. Add the UI, automated checks, and English/German installation guides.
   Document backup, restore, disable, key rotation, and removal behavior.

### Acceptance criteria

| ID | Required result |
| --- | --- |
| A1 | An installation without VPN configuration keeps its existing paths. |
| A2 | A selected VPN trunk registers through the customer WAN. |
| A3 | Incoming and outgoing calls have audio in both directions. |
| A4 | SIP and provider-facing RTP/RTCP use the same selected connection. |
| A5 | A direct trunk continues to use the TalkOps WAN during concurrent calls. |
| A6 | Two trunks with the same provider destination can use different paths. |
| A7 | VPN failure blocks its assigned trunks from using the TalkOps WAN. |
| A8 | VPN failure, setup, reload, or removal does not interrupt direct calls. |
| A9 | Host restart and VPN reconnection restore only valid managed resources. |
| A10 | Idle registration, customer WAN address change, endpoint name change, DTMF, hold, and resume work. |
| A11 | Invalid imports, hooks, address conflicts, and wrong tenant references are rejected. |
| A12 | Secrets do not appear in logs, audit records, or normal API responses. |
| A13 | DNS refresh and IPv6 handling cannot bypass the assigned connection. |
| A14 | A VPN profile starts when its VPN becomes available after FreeSWITCH. |
| A15 | A VPN profile accepts inbound SIP only from permitted sources. |
| A16 | A wrong tunnel default route cannot change the `internal` or `external` bind address. |

Use Linux routing and packet-capture tests for A5 through A9, A13, A15, and
A16. Include interface deletion, route removal, and service restart failure
cases. Use integration tests for database references and API authorization.
Use generated XML checks and SIPp for profile selection and call behavior.
Run the relevant existing CI checks when runtime code changes.

## Open decisions

- Exact UniFi gateway model, software versions, and endpoint reachability.
- Exact Telekom product and whether the customer gateway uses that line.
- DNS strategy. The code shows that shared-process routing is possible:
  all profiles bind to specific IPv4 addresses and trunk media stays
  anchored. DNS and the profile lifecycle are the main risks.
- Operator-managed setup first, or customer self-service with a defined
  authorization model. The first prototype assumes operator-managed setup.
  The UI uses one tenant and `active_gateways()` reads all tenants, so
  self-service needs a separate isolation design.

Decided in this draft:

- The first version does not support overlapping tunnel addresses.
- The first version uses IPv4 only for the tunnel-side profile.

## Sources

- [UniFi WireGuard VPN server](https://help.ui.com/hc/en-us/articles/115005445768-UniFi-Gateway-WireGuard-VPN-Server): gateway requirements, client export, endpoint reachability.
- [UniFi NAT](https://help.ui.com/hc/en-us/articles/16437942532759-DNAT-SNAT-and-Masquerading-in-UniFi): address translation concepts.
- [WireGuard namespaces](https://www.wireguard.com/netns/): isolated network stacks and WireGuard transport routing.
- [WireGuard quick start](https://www.wireguard.com/quickstart/): peer setup and keepalive behavior.
- [wireguard-tools reresolve-dns](https://github.com/WireGuard/wireguard-tools/tree/master/contrib/reresolve-dns): periodic endpoint name resolution (official GitHub mirror).
- [FreeSWITCH SIP profiles](https://developer.signalwire.com/freeswitch/users-and-endpoints/sip-profiles/): SIP/RTP binding and advertised addresses.
- [Telekom SIP client settings](https://www.telekom.de/hilfe/internet-telefonie/telefonie/voice-over-ip-sip-client): account and registrar settings. This page does not establish the access restriction of every product.
- ADR 0007, ADR 0008, ADR 0016, ADR 0053 in `docs/adr/`.

The author of the first draft used these sources on 2026-12-17. A link check
on 2026-12-18 reached the WireGuard and FreeSWITCH pages. The UniFi pages
refused the automated check (HTTP 403). The Telekom page redirected the check
to an error page. Open these three pages in a browser before the pilot. The official ASD-STE100 standard was not
available. The full language review is pending.
