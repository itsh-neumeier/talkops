# Separate contact names and Gigaset caller lookup

## Task state

- Task ID: 20261219-codex-phonebook-structured-names
- Date: 2026-12-19, Europe/Berlin
- Tool: Codex
- Status: Completed locally
- Branch: codex/phonebook-structured-names
- Base commit: e7a95c26b272e408a08eaced258dc4cf913c7542
- Related commits or PR: Pending

## Goal

Store separate first and last names. Combine them for Yealink. Send separate
fields to Gigaset. Detect names in existing contacts during the upgrade.
Check the wrong voicemail label and the English outgoing-call label.

## Result

The changes are in a separate local worktree based on origin/main (1.8.26).
The original workspace main is older and has unrelated untracked documents.
The new worktree is attached to this chat. The task branch is local only.
No release or deployment was requested or performed.

## Changes

- Migration `20261219000001_contact_names.sql` adds the name fields. It keeps
  the old name label and all contact IDs, numbers and section assignments.
- Core contact API, CSV import, contact editor, DE/EN labels and sample files
  use separate names. Legacy API input with only `name` still works.
- Gigaset XML sends `ln` and `fn` separately. Search uses the requested field.
  Sort order is surname, then given name. Company has its own field.
- Gigaset automatic number lookup treats stars literally. Before this change,
  the wildcard `*97` could match extension `**97` or a number ending in 97.
  Voicemail codes `*97` and `*98` now have directory entries.
- Normal outgoing calls and SIP address calls set the called-leg fallback
  `origination_callee_id_name` to `Ausgehender Anruf` for German systems.
  English systems keep `Outbound Call`. Real connected-party updates remain
  possible. Forwarded calls and other originate paths were not changed.
- User guides and Gigaset research notes describe the changes and limits.

## Decisions

- Migration detection is a heuristic: comma means surname, given name;
  otherwise the first word is the given name and the rest is the surname.
  A single label stays in the surname field. Operators can correct names.
- Explicit name fields take precedence over a legacy combined label. Explicit
  empty fields do not restore a stale legacy label during an edit.
- CSV duplicate matching also checks the combined name of migrated contacts.
  Name-only changes count as updates, even when numbers are unchanged.
- The user mentioned `**97`. The configured voicemail feature is `*97`.
  A clarification question is pending. Do not relabel an actual extension
  `**97` as voicemail. The regression test keeps both cases separate.

## Checks

- Passed: Core library tests (135) and domain integration tests (13) with a
  private PostgreSQL 17 cluster on port 55445. Includes the migration test.
- Passed: Provisioning library tests (26), including separate name searches
  and literal feature-code lookup.
- Passed: API library tests (118), FreeSWITCH integration tests (26),
  Gigaset integration tests (3) and phone API integration tests (14).
  The phone tests include separate-name input, combined Yealink output,
  name-part-only CSV updates and import repeatability.
- Passed: The final migration test also imports a migrated comma name
  without creating a duplicate.
- Passed: Web check (0 errors, 0 warnings), all 94 web tests and web build.
- Passed: Rust formatting, documentation tests (13), Wiki check (75 pages,
  700 local links) and `git diff --check`.
- Passed: Clippy for core, provisioning and API, all targets, with
  `--locked -- -D warnings`.
- Local environment: Use Rust `+1.99.1-x86_64-pc-windows-msvc`. The first GNU
  build failed because the LLVM MinGW linker could not find GCC libraries.
- STE review: Full standard unavailable; full review pending. Repository
  documentation clarity rules applied.

## Dependencies and open work

No hardware test was performed. Verify first/surname search, voicemail lookup
and outgoing-call display on the N670 handset after deployment. The exact
cause of the user's live display was not confirmed from SIP traffic.

## Next action

Review the local task commit for the next release. After deployment, test
the name fields and both call labels on the N670 handset. No merge, release
version change or live deployment is part of this task.

## References

- [Gigaset phone book task](20261217-claude-gigaset-phonebook.md)
- [Gigaset research](../research/gigaset-n670.md)
- [Gigaset ADR](../adr/0054-gigaset-dect-systems.md)
