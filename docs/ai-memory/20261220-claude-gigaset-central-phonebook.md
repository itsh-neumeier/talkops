# Gigaset central phone book

## Task state

- Task ID: 20261220-claude-gigaset-central-phonebook
- Date: 2026-12-20
- Tool: Claude Code
- Status: Completed locally; Rust checks and device test open
- Branch: claude/gigaset-central-phonebook
- Base commit: 2ad364c
- Related commits or PR: Pending

## Goal

The user wants the central phone book on the Gigaset N670, not the XML online
directories. TalkOps must provision it. All registered handsets must get the
shared contacts and the names for incoming, outgoing and missed calls.

## Result

The provisioning file sets up the central phone book (directory number 30).
The base downloads one file from TalkOps each day. The XML directories of
TalkOps 1.9.0 are switched off. Nothing is published or installed.

## Changes

- `gigaset_directory.rs`: `central_book` renders the file and applies the limits.
- `routes/provisioning.rs`: `/provisioning/pb/<mac>/<key>/phonebook.xml`.
- `provisioning.xml.jinja`, `gigaset.rs`: `CentralBook.0.*`, `Netdir.21`,
  handset keys and caller lookup 30, `Netdir.1` and `Netdir.4` off.
- Tests, ADR 0059, research notes, user guides and UI hint (DE and EN).

## Decisions

- One file holds extensions, voicemail codes and contacts. The base has only
  one central phone book.
- The value 99 limits the results of one search. The phone book holds 2000
  entries or 2 MB. Extensions have priority if the limit is exceeded.
- The XML search endpoints stay for bases that did not resync yet.
- The download time is 03:00. A Gigaset policy can change `CentralBook.0.*`.

## Checks

- Passed: `tests/docs/wiki.mjs` (13 tests) and `build-wiki.mjs --check`.
- Passed: web unit tests (94 tests); Prettier for the two changed UI files.
- Not run: `cargo fmt`, Clippy and all Rust tests, which include the new tests.
  The computer has no Rust toolchain and the Docker daemon did not run. The
  Rust code was never compiled. CI must run before a merge.
- Not run: `npm run check` and `npm run build`. No usable Windows installation
  of the web dependencies was available.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

No migration. Device test on the N670: HTTPS download, list with more than
99 entries, search, number comparison for caller lookup, names for outgoing
and missed calls, and whether a resync also downloads the phone book.

## Next action

Push the branch, let CI run, then resync the base and do the device test.

## References

- [ADR 0059](../adr/0059-gigaset-central-phone-book.md)
- [Gigaset N670 research](../research/gigaset-n670.md)
- [Earlier XML directories](20261219-codex-gigaset-directories-provisioning-research.md)
