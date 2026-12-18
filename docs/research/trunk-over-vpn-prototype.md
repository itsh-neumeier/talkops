# Trunk over VPN: prototype results

- Date: 2026-12-18
- Scope: work package 2 of the [proposal](../proposals/trunk-over-vpn.md)
- Result: 28 of 28 checks passed. The routing design works in a simulated
  network. A pilot with a real gateway and provider is still necessary.

## Test setup

`tools/trunk-vpn/run.sh` builds one container without a network connection.
Linux network namespaces in the container simulate TalkOps, its router, the
Internet, two customer gateways and a SIP provider. The test uses:

- FreeSWITCH 1.10.12 from the TalkOps image 1.8.25 for TalkOps and the provider,
- the WireGuard module of the host kernel (6.18, WSL2),
- `nftables`, policy routing and strict `rp_filter`,
- the profile settings of `external` from `fsxml/sofia.rs`.

The provider accepts a customer account only from the customer WAN address.
The test does not run the TalkOps server. It writes the FreeSWITCH
configuration itself.

## Results

| Checks | Result |
| --- | --- |
| P3 to P5 | The customer account fails on the direct path and registers through its VPN. Three trunks use the same provider address and three different WAN addresses at the same time. |
| P2, P9 to P11 | Incoming and outgoing calls have audio in both directions. The test finds the tone of the other side in both recordings. RTP uses the customer WAN in both directions. |
| F1 to F4 | Deleted interface, deleted route, empty table, deleted rule: no packet with a VPN address used the direct path. Registration recovered approximately 6 seconds after the repair. |
| F5 | The same failure without guards sent packets on the direct path. The guards are necessary. |
| P4, L1, L3, L4 | VPN profiles start, restart and stop without an effect on the direct call or the other VPN call. |
| P12 to P14 | Without protection, a host in the customer network can place a call. The Sofia access list (403) and the firewall (no answer) each prevent this. |
| P15 | MTU 1432 sends full packets on a PPPoE line (IPv4) without fragments. MTU 1452 causes fragments. |

## Findings that change the design

1. **Both guards are necessary.** The `unreachable` route covers a lost
   interface or VPN route. It does not help when the table is empty or the
   policy rule is missing. In these two cases, only the firewall rule stopped
   the packets.
2. **Do not use `stun:` for a VPN profile.** FreeSWITCH does not bind this
   query to `sip-ip`. The query used the direct path and the profile announced
   the main TalkOps address (P6). In a second case, the port was in use by the
   profile `external`. FreeSWITCH then used the local address and still wrote
   `STUN Success` to the log. A literal customer address works (P8).
3. **Set `rtp-timer-name` to `soft`.** The TalkOps trunk profile has no RTP
   timer. FreeSWITCH then waits for an incoming packet before it sends an
   announcement. Behind NAT, a provider that waits for the first packet cannot
   send one. The call stays silent (P7). This can also affect the existing
   direct trunk profile. That case was not tested with a real provider.
4. **FreeSWITCH refuses `stop` and `restart` in the first 10 seconds** after a
   profile start. The command returns only a text (L2). TalkOps must read the
   text and try again.
5. **WireGuard does not find a new customer address without help** (F6). The
   tunnel stayed down for the full test interval of 30 seconds. After an
   endpoint update, registration recovered in approximately 1 second.
6. **A wrong default route can change `local_ip_v4`.** This occurred only when
   the tunnel interface had its own address (L5). With the address on the
   dummy interface, FreeSWITCH found the correct address.
7. **DNS uses the direct path for all trunks** (P16). A changed DNS record was
   used without a restart (P17).

## Not tested

- UniFi gateway, real provider, SIP ALG and carrier-grade NAT.
- NAT timeout after a long idle period. The gateways send `OPTIONS` every 15
  seconds in this test.
- DTMF, hold, resume, re-INVITE and direct media.
- SRV failover between two provider hosts, IPv6.
- Restart of the host and cleanup by the network service. This service does
  not exist yet.
- A container that has only `NET_ADMIN`. The test container is privileged.

## Run the test

Docker on a Linux kernel with WireGuard is necessary. The run takes
approximately 3 minutes. The exit code is 0 when all checks pass.

```sh
tools/trunk-vpn/run.sh
```

The test container is privileged because it creates nested namespaces. It has
no network connection and makes no change to the host network.

## Sources

- Test program: `tools/trunk-vpn/lab.py`, run on 2026-12-18.
- STE review: full standard unavailable; review pending.

## Test of the network service

Work package 4 replaced the manual steps of the prototype with the service
`talkops-net`. `tools/trunk-vpn/run.sh service` tests the real program in the
same simulated network. The service had only the capability `NET_ADMIN`. All
21 checks passed on 2026-12-18.

| Area | Result |
| --- | --- |
| Tunnels | Two VPNs and one direct trunk had calls at the same time, each through its own WAN. |
| Public address | The service found both customer addresses through the tunnels. |
| Inbound filter | An INVITE from the customer network and from the LAN was dropped. |
| Repair | The service repaired seven faults in less than 10 seconds. No packet used the direct path. |
| Service restart | Tunnels, guards and calls continued. |
| New customer address | The service found it after 126 seconds. WireGuard needs this time to detect the failure. |
| Removal | `cleanup` removed all managed resources and no other resource. |

The limits of the prototype also apply here: no UniFi gateway, no real
provider and no IPv6.
