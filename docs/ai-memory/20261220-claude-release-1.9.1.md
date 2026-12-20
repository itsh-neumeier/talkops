# TalkOps 1.9.1 integration and release

## Task state

- Task ID: 20261220-claude-release-1.9.1
- Date: 2026-12-20, Europe/Berlin
- Tool: Claude Code (release manager, assigned by the user)
- Status: In progress
- Branch: codex/release-1.9.1
- Base commit: 2ad364c
- Related commits or PR: integration PR pending

## Goal

The user asked for the Gigaset central phone book in `main` and for the
publication of version 1.9.1.

## Result

| PR | Contributor | Source branch | Head |
| --- | --- | --- | --- |
| 132 | Claude Code | claude/gigaset-central-phonebook | f38423a |

Integrated without conflicts. Publication is pending.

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
- Not run locally: Rust, Compose and image checks. CI and E2E must pass on the
  integration PR and on `main` before the tag push.
- Not run: device test on a Gigaset N670.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

No migration. Each Gigaset base needs one resync after the update.

## Next action

Wait for CI and E2E, merge, check `main`, push tag `v1.9.1`, verify the images.

## References

- [Central phone book task](20261220-claude-gigaset-central-phonebook.md)
- [ADR 0059](../adr/0059-gigaset-central-phone-book.md)
