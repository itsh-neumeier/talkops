# Trunk over VPN: prototype

## Task state

- Task ID: 20261218-claude-trunk-vpn-prototype
- Date: 2026-12-18
- Tool: Claude Code
- Status: Completed
- Branch: claude/trunk-vpn-prototype
- Base commit: fd515db (branch of PR 122)
- Related commits or PR: depends on PR 122

## Goal

The user asked to start the prototype for trunk over VPN. Prove work package 2
of the proposal without customer hardware.

## Result

- `tools/trunk-vpn/`: repeatable test with FreeSWITCH, WireGuard and a
  simulated provider. 28 of 28 checks passed.
- `docs/research/trunk-over-vpn-prototype.md`: results and limits.
- `docs/adr/0056-trunk-over-vpn-network-service.md`: proposed, not accepted.
- `docs/proposals/trunk-over-vpn.md`: findings added.

## Decisions

- No change to TalkOps runtime code before the ADR is accepted.
- ADR number 0056, because branch `claude/cuda-stt` uses 0055.
- The test is not part of CI. It needs a privileged container.

## Checks

- Passed: `tools/trunk-vpn/run.sh` (28 of 28), `node tests/docs/wiki.mjs`.
- Not completed locally: `build-wiki.mjs --check`. CI runs this check.
- Not run: Rust, web and E2E checks. No runtime code changed.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Merge PR 122 first. No migration.
- Project owner: accept or reject ADR 0056 (container with `NET_ADMIN`).
- Work package 1: UniFi gateway model, Telekom product, reachable endpoint.
- Examine the missing RTP timer of the existing profile `external`.

## Next action

Decide on ADR 0056. Then start work package 4 or the pilot.

## References

- [Proposal](../proposals/trunk-over-vpn.md)
- [Results](../research/trunk-over-vpn-prototype.md)
- [ADR 0056](../adr/0056-trunk-over-vpn-network-service.md)
