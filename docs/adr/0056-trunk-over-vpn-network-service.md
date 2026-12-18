# 0056 – Trunk over VPN: Sofia profile per VPN and a host network service

- Status: Accepted
- Date: 2026-12-18
- Amends: ADR 0016 (container without `NET_ADMIN`)

## Context

A SIP trunk can require the Internet connection of a customer. The proposal
[Trunk over VPN](../proposals/trunk-over-vpn.md) uses a WireGuard tunnel to
the customer gateway for this trunk. The change needs interfaces, policy
routes and firewall rules on the host. No TalkOps container has the
permission for these operations. ADR 0016 rejected firewall changes from a
container because they need `NET_ADMIN`.

A [prototype](../research/trunk-over-vpn-prototype.md) tested the routing and
the SIP/media behavior with FreeSWITCH and WireGuard in a simulated network.

## Options

1. One FreeSWITCH process, one Sofia profile and one local address for each
   VPN. Source policy routing on the host selects the tunnel.
2. One SIP/media gateway process in a network namespace for each VPN.
3. The operator configures interfaces, routes and guards by hand. TalkOps
   only adds the Sofia profiles.

## Decision

Use option 1. The prototype showed separate paths for concurrent trunks to
the same provider address. Option 2 needs a second call leg and a second
FreeSWITCH lifecycle. Keep it as the fallback if the pilot shows a DNS or NAT
problem that option 1 cannot solve. Option 3 has no protection against an
incorrect guard.

- **Network service:** a separate image with host networking and only the
  `NET_ADMIN` capability. An optional Compose profile starts it. The API
  server and FreeSWITCH keep `cap_drop: ALL`.
- **User:** the service runs as root with only `NET_ADMIN`. With
  `no-new-privileges`, a different user cannot get the capability.
- **Interface:** the service reads structured VPN definitions on a local
  socket. It accepts no commands and no WireGuard hooks. TalkOps sends the
  full list at each change and every 30 seconds. The service stores nothing
  on disk, so the private keys stay encrypted in the database. After a host
  restart, no VPN address exists until TalkOps sends the list.
- **Repair:** the service compares the kernel with the list every 10 seconds
  and repairs it. It changes only resources with its own names, rule priority
  and table range. Before it receives the first list, it removes nothing.
- **Stop:** tunnels and guards stay active when the service stops. An update
  of the service does not end calls. `talkops-net cleanup` removes them.
- **Guards:** the service creates both guards before it adds the local
  address: an `unreachable default` route in the VPN table and a firewall
  rule on the source address. One guard alone is not sufficient. The route
  does not help after the policy rule or the table is lost.
- **Address:** the local address is on a dummy interface, not on the
  WireGuard interface. The service rejects an address of the host and an
  address in a network of the host. The address must be private and unique.
- **Profiles:** TalkOps starts, restarts and stops the profile of a VPN. It
  sends `reloadxml` and `killgw` before it moves an account.
- **Advertised address:** TalkOps does not use `stun:` in a VPN profile. The
  network service finds the public customer address through the tunnel.
  TalkOps writes this address as a literal value.
- **RTP timer:** VPN profiles set `rtp-timer-name` to `soft`.
- **Inbound:** the firewall permits only the provider addresses on the tunnel
  interface. `apply-inbound-acl` is the second check.

## Consequences

- The network service can change the full host network configuration. It
  needs a small code base, a security review and its own tests.
- A restart of a VPN profile ends the calls of this VPN. Other calls continue.
- DNS queries of all trunks use the main path. The pilot must confirm that
  the provider accepts this.
- WireGuard does not find a new endpoint address without help. The network
  service must resolve the endpoint name again.
- The kernel of the Docker host must support WireGuard. Docker Desktop can
  run the prototype, but host networking needs a Linux host.

## Approval and open work

- The project owner approved the container with `NET_ADMIN` on 2026-12-18.
- Open: pilot with a UniFi gateway and a real customer account (work
  package 1). A DNS or NAT problem in the pilot can require option 2.
