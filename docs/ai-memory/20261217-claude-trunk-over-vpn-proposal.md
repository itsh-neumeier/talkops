# Trunk over VPN proposal

## Task state

- Task ID: 20261217-claude-trunk-over-vpn-proposal
- Date: 2026-12-17
- Tool: Claude Code
- Status: Completed
- Branch: `claude/project-thread-ngjaik`
- Base commit: `3738444` (1.8.25)
- Related commits or PR: PR 122

## Goal

The user wrote a draft for a WireGuard Internet path per SIP trunk. The user
requested a review against the code, an improved draft, and a PR that adds
the draft to the repository.

## Result

The improved draft is in `docs/proposals/trunk-over-vpn.md`. It contains no
runtime changes.

## Changes

- `docs/proposals/trunk-over-vpn.md`: new proposal with the review findings.
- `docs/ai-memory/20261217-claude-trunk-over-vpn-proposal.md`: this summary.

## Decisions

- The "Current implementation" statements of the user draft are correct.
  The review added `fsxml/dialplan.rs` (`sofia/external/sip:` for calls
  without a gateway) and the tenant-wide `active_gateways()` query.
- ADR 0016 rejected `NET_ADMIN` containers. The network service needs a new
  ADR that amends ADR 0016.
- Added sections: Sofia profile lifecycle, a dummy interface for a stable
  bind address, `unreachable default` in each VPN table as the failure guard,
  WireGuard endpoint re-resolution, MTU, and inbound protection.
- Added acceptance criteria A14 to A16.
- 2026-12-18: the proposal explains why a Sofia permit list does not
  contradict ADR 0016.
- The first version does not support overlapping tunnel addresses and uses
  IPv4 only on the tunnel-side profile.

## Checks

- Passed: CI of PR 122 at `a965ad3`. A second comparison of the "Current
  implementation" statements with the code found no error.
- Link check on 2026-12-18: the WireGuard and FreeSWITCH pages respond. The
  UniFi pages (HTTP 403) and the Telekom page (redirect to an error page)
  need a check in a browser.
- Not run: Rust, web, and e2e CI checks. No runtime code changed.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Pilot with a UniFi gateway and a real Telekom account (work package 1).
- Open decisions in the proposal: gateway model, Telekom product, DNS
  strategy, self-service.

## Next action

The user reviews the proposal. After approval, start work package 1.

## References

- `docs/proposals/trunk-over-vpn.md`
- ADR 0007, ADR 0008, ADR 0016, ADR 0053
