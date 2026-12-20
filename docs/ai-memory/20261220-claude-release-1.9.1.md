# TalkOps 1.9.1 integration and release

## Task state

- Task ID: 20261220-claude-release-1.9.1
- Date: 2026-12-20, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: Completed; device test open
- Branch: codex/release-1.9.1
- Base commit: 2ad364c
- Related commits or PR: PR132 and PR133; release commit 202f4fe; tag v1.9.1

## Goal

The user asked for the Gigaset central phone book in `main` and for the
publication of version 1.9.1.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 132 | Claude Code | claude/gigaset-central-phonebook | f38423a |

Integrated without conflicts. PR133 is merged. Version 1.9.1 is published:
https://github.com/itsh-neumeier/talkops/releases/tag/v1.9.1

## Changes

- Release metadata: `Cargo.toml`, `Cargo.lock` (10 workspace packages),
  `web/package.json`, `web/package-lock.json`, `CHANGELOG.md`, install guides.

## Decisions

- Version 1.9.1: the user selected it.
- Images are amd64 only. The user did not request arm64.
- Excluded: draft PR61, closed PR128 and an uncommitted door-station change
  (`SuggestRTSP` header) in the main checkout of the user.

## Checks

- Passed locally: documentation tests and Wiki check.
- Failed, then resolved: `cargo fmt` in the first CI run (one import).
- Passed: CI and E2E on PR133, and again on `main` at 202f4fe (runs 50642988919
  and 50642988971) before the tag push.
- Passed: release workflow 50645289908. All five GHCR images have amd64, the
  revision 202f4fe and equal digests for `1.9.1`, `1.9` and `latest`.
- Not run: device test on a Gigaset N670.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

No migration. Each Gigaset base needs one resync after the update.

## Next action

Update the server, resync the N670 and do the device test.

## References

- [Central phone book task](20261220-claude-gigaset-central-phonebook.md)
- [ADR 0059](../adr/0059-gigaset-central-phone-book.md)
