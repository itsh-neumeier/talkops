# TalkOps 1.9.3 integration and release

## Task state

- Task ID: 20261221-claude-release-1.9.3
- Date: 2026-12-21, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: In progress
- Branch: codex/release-1.9.3
- Base commit: 18ea71e
- Related commits or PR: integration PR pending

## Goal

The user asked to publish the maintenance audit.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 136 | Claude Code | claude/maintenance-audit | ca617da |

Integrated without conflicts. Publication is pending.

## Changes

- Release metadata: `Cargo.toml`, `Cargo.lock` (workspace packages),
  `web/package.json`, `web/package-lock.json`, `CHANGELOG.md`, install guides.

## Decisions

- Version 1.9.3: a patch version, as for the small functions in 1.9.1 and 1.9.2.
  There is no incompatible change.
- Images are amd64 only. The user did not request arm64.
- Excluded: draft PR61 and an uncommitted door-station change in the main
  checkout of the user.

## Checks

- Passed: CI and E2E on the head of PR136.
- CI and E2E must pass on the integration PR and on `main` before the tag push.
- Not run: listening test on a phone, device tests.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

No migration. The media worker renders the count sentences after the update.

## Next action

Wait for CI and E2E, merge, check `main`, push tag `v1.9.3`, verify the images.

## References

- [Feature task](20261221-claude-maintenance-audit.md)
- [Audit report](../maintenance/2026-12-21/maintenance-audit/report.md)
