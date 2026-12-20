# TalkOps 1.9.2 integration and release

## Task state

- Task ID: 20261220-claude-release-1.9.2
- Date: 2026-12-20, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: Completed; published and verified
- Branch: codex/release-1.9.2
- Base commit: 202f4fe
- Related commits or PR: [#135](https://github.com/itsh-neumeier/talkops/pull/135), release commit 18ea71e, tag `v1.9.2`

## Goal

The user asked for version 1.9.2 with the Gigaset internal telephony role and
the separate internal list.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 134 | Claude Code | claude/gigaset-internal-telephony | e16c59b |

Integrated without conflicts. Published on 2026-12-20:
https://github.com/itsh-neumeier/talkops/releases/tag/v1.9.2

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
- Passed: CI and E2E on PR135 (head 37149cf) and on `main` (CI 50667939545, E2E
  50667939677). Release workflow 50669910088.
- Verified: five images with amd64 and revision 18ea71e; `1.9.2`, `1.9` and
  `latest` have equal digests.
- One web job of PR134 failed in `tests/browser/side-panel.mjs`: the test reads
  the panel before its data arrives. The same commit passed in parallel runs.
- Not run: device test on a Gigaset N670.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

Migration `20261220000001_dect_internal_telephony`. Each Gigaset base needs one
resync after the update.

## Next action

Update the server, resync the base and do the device test. Make the side panel
test wait for its data.

## References

- [Feature task](20261220-claude-gigaset-internal-telephony.md)
- [ADR 0060](../adr/0060-gigaset-internal-telephony.md)
- [ADR 0061](../adr/0061-gigaset-internal-list.md)
