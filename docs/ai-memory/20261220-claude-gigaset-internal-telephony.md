# Gigaset internal telephony role and internal list

## Task state

- Task ID: 20261220-claude-gigaset-internal-telephony
- Date: 2026-12-20
- Tool: Claude Code
- Status: Completed; device test open
- Branch: claude/gigaset-internal-telephony
- Base commit: 202f4fe68224b981ba61a7b3785049d507278ea9
- Related commits or PR: [#134](https://github.com/itsh-neumeier/talkops/pull/134)

## Goal

Provision voicemail for a base with the role "All in one + internal telephony".
Separate internal destinations from contacts on the handsets.

## Result

The administrator selects the role of the base in TalkOps. The file then has
one SIP account (`trunk_0000` to `trunk_0007`) for each handset. The central
phone book contains contacts only. The INT key opens the list "Internal".

## Changes

- `migrations/20261220000001_dect_internal_telephony.sql`: role column.
- `crates/talkops-core/src/dect.rs`, `crates/talkops-api/src/routes/dect.rs`:
  role, limits, `PUT /phones/{id}/dect/role`.
- `crates/talkops-provisioning/src/gigaset.rs` and the Gigaset template:
  `add_trunk`, `TrunkAssignment`, `delete_trunk`, internal list.
- `crates/talkops-api/src/routes/gigaset.rs`: mailbox policy on the SIP account.
- `crates/talkops-api/src/routes/provisioning.rs`: contacts-only phone book.
- `web/src/lib/components/PhoneDectSystem.svelte`: role selection.

## Decisions

- ADR 0060: TalkOps does not change the role, because the base then deletes its
  settings. It does not send `assign_trunks_to_handset`, because it does not
  know the internal number of a registered handset.
- ADR 0061: the user selected a separate list on the INT key.
- The user confirmed that the first and last names of contacts are correct.
  Names without a first name stay in the surname field. No name change.

## Checks

- First CI run: one existing test did not set the new field (corrected). The web
  job failed because a Microsoft package server returned 403.
- Not run locally: Rust checks and the web build. Cargo and npm are not
  installed and Docker is stopped.
- Not run: device test on an N670.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Device test: role selection, mailbox, assignment, INT key and lists.
- Release 1.9.2: see `20261220-claude-release-1.9.2.md`.

## Next action

Do the device test after the server update.

## References

- [Central phone book](20261220-claude-gigaset-central-phonebook.md)
- [ADR 0060](../adr/0060-gigaset-internal-telephony.md)
- [ADR 0061](../adr/0061-gigaset-internal-list.md)
