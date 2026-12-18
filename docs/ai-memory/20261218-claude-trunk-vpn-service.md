# Trunk over VPN: network service and configuration

## Task state

- Task ID: 20261218-claude-trunk-vpn-service
- Date: 2026-12-18
- Tool: Claude Code
- Status: Completed
- Branch: claude/trunk-vpn-service
- Base commit: d6e4539 (branch of PR 125)
- Related commits or PR: depends on PR 122 and PR 125

## Goal

Work package 4 of the trunk over VPN proposal, after the project owner
accepted ADR 0056: data model, API and the network service.

## Result

- TalkOps stores WireGuard connections and imports client configurations.
- `talkops-net` creates the tunnels, routes and guards on the host.
- Trunks cannot use a tunnel yet. There is no UI yet.

## Changes

- `migrations/20261218000001_vpn_connections.sql`: new table.
- `crates/talkops-net`: service, socket protocol and client.
- `crates/talkops-core/src/vpn.rs`: storage, validation and import.
- `crates/talkops-api/src/vpn.rs`, `routes/vpn.rs`: API and synchronization.
- `docker/net/Dockerfile`, `docker-compose.yml`: image and profile `vpn`.
- `.github/workflows`: image in CI and release; check that only `talkops-net`
  has `NET_ADMIN`.
- `tools/trunk-vpn/service.py`, `tests/net/image.sh`: tests.

## Decisions

- No connection mode on a trunk in this task. A trunk with the mode
  `wireguard` in the profile `external` would use the direct WAN.
- The service stores nothing. TalkOps sends the full list every 30 seconds.
- A database or key error sends no list. A short list would remove tunnels.
- The service runs as root with only `NET_ADMIN`. `no-new-privileges` blocks
  the capability for other users.
- `ip`, `nft` and `wg` run with fixed arguments, without a shell. Keys go to
  `wg` on standard input.
- A hidden default STUN server is not set. Without one, the state stops at
  `handshake` and TalkOps does not know the public address.

## Checks

- Passed: `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test --workspace` (618 passed), `tools/trunk-vpn/run.sh service`
  (21 of 21), `tests/net/image.sh`, Compose files with the profiles `vpn` and
  `coral`, `tests/docs/wiki.mjs` in a container.
- Not run: UniFi gateway, real provider, IPv6, host restart on real hardware,
  E2E locally (CI runs it).
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Merge PR 122, then PR 125, then this PR.
- Migration 20261218000001.
- Release: `ghcr.io/itsh-neumeier/talkops-net` is a new package. Check that
  it is public after the first publication.
- Work package 5: connection on a trunk, one Sofia profile for each VPN,
  profile lifecycle, gateway reload and diagnostics by profile. Use the
  public address from the service as `ext-sip-ip` and `ext-rtp-ip`. Reject
  the deletion of a VPN with trunks.
- Work package 6: UI and user guides. Work package 1: pilot.

## Next action

Start work package 5 on a separate branch.

## References

- [ADR 0056](../adr/0056-trunk-over-vpn-network-service.md)
- [Proposal](../proposals/trunk-over-vpn.md)
- [Prototype task](20261218-claude-trunk-vpn-prototype.md)
