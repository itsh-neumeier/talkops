# TalkOps 1.9.2 integration and release

## Task state

- Task ID: 20261220-claude-release-1.9.2
- Date: 2026-12-20, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: In progress
- Branch: codex/release-1.9.2
- Base commit: 202f4fe
- Related commits or PR: integration PR pending

## Goal

The user asked for version 1.9.2 with the Gigaset internal telephony role and
the separate internal list.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 134 | Claude Code | claude/gigaset-internal-telephony | e16c59b |

Integrated without conflicts. Publication is pending.

## Changes

- Release metadata: `Cargo.toml`, `Cargo.lock` (10 workspace packages),
  `web/package.json`, `web/package-lock.json`, `CHANGELOG.md`, install guides.

## Decisions

- Version 1.9.2: the user selected it.
- Images are amd64 only. The user did not request arm64.
- Excluded: draft PR61 and an uncommitted door-station change in the main
  checkout of the user.

## Checks

- Passed locally: documentation tests and Wiki check.
- Not run locally: Rust, Compose and image checks. CI and E2E must pass on the
  integration PR and on `main` before the tag push.
- Not run: device test on a Gigaset N670.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

Migration `20261220000001_dect_internal_telephony`. Each Gigaset base needs one
resync after the update.

## Next action

Wait for CI and E2E, merge, check `main`, push tag `v1.9.2`, verify the images.

## References

- [Feature task](20261220-claude-gigaset-internal-telephony.md)
- [ADR 0060](../adr/0060-gigaset-internal-telephony.md)
- [ADR 0061](../adr/0061-gigaset-internal-list.md)
