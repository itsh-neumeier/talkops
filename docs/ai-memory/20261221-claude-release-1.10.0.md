# TalkOps 1.10.0 integration and release

## Task state

- Task ID: 20261221-claude-release-1.10.0
- Date: 2026-12-21, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: In progress
- Branch: codex/release-1.10.0
- Base commit: 379ea37
- Related commits or PR: PR141

## Goal

The user asked to publish PR138, PR139 and PR140.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 138 | Claude Code | claude/settings-anchors | d09d11b |
| 139 | Claude Code | claude/gigaset-mwi | cb47b48 |
| 140 | Claude Code | claude/gigaset-ldap | e4355cb |

Integrated without conflicts. Publication is pending.

## Changes

- Release metadata: `Cargo.toml`, `Cargo.lock` (workspace packages),
  `web/package.json`, `web/package-lock.json`, `CHANGELOG.md`, install guides.

## Decisions

- Version 1.10.0: a new function with a migration, a new port and a new
  environment variable. There is no incompatible change.
- Images are amd64 only. The user did not request arm64.
- Excluded: draft PR61 and an uncommitted door-station change in the main
  checkout of the user.

## Checks

- Passed locally on the combined source branches: clippy, the talkops-api tests
  and the web checks.
- Failed, then corrected: E2E on the first candidate (54ca71e). PR139 sent an
  unsolicited NOTIFY to each new registration.
- CI and E2E must pass on the integration PR and on `main` before the tag push.
- Not run: tests on a Gigaset base (LDAP phone book, message indicator).
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Migration `20261221000001_dect_handset_phonebooks.sql`.
- Device test on an N670.

## Next action

Wait for CI and E2E, merge, check `main`, push tag `v1.10.0`, verify the images.

## References

- [LDAP phone book](20261221-claude-gigaset-ldap.md)
- [Message indicator](20261221-claude-gigaset-mwi.md)
- [Settings jumps](20261221-claude-settings-anchors.md)
