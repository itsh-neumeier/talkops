# Gigaset N670: phone book

## Task state

- Task ID: 20261217-claude-gigaset-phonebook
- Date: 2026-12-17
- Tool: Claude Code
- Status: Completed
- Branch: claude/gigaset-phonebook
- Base commit: 2fc5fb4 (branch claude/gigaset-http-auth, PR 123)
- Related commits or PR: depends on PR 123

## Goal

Show the TalkOps phone book on the handsets of a Gigaset N670. The user
approved the XML directory instead of LDAP.

## Result

- `crates/talkops-provisioning/src/gigaset_directory.rs`: server side of the
  Gigaset Phonebook Search protocol (search, caller lookup, pages, limit).
- `GET /provisioning/pb/<mac>/<key>` in `routes/provisioning.rs`.
- The file sets `XMLDir.1.*`, `Netdir.1.Activated` and the directory keys of
  each handset.
- Hint on the DECT card, guides, ADR 0054 addition, research notes.

## Decisions

- A key in the URL, because the client knows only Digest authentication.
- One name field: the search matches the start of each word. `ln` holds the
  full name.
- Extensions use the dial prefix `**`, as in the other phone books.

## Checks

- Passed (rust:1-trixie, Postgres 17): fmt, clippy with `-D warnings`,
  `cargo test --workspace`. Passed (node:22): `npm run check`, `npm test`,
  Prettier on changed files. See the PR for the numbers.
- Not run: device test, E2E/SIPp, browser test.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- No migration. Merge PR 123 first.
- Device test: see "Phone book" in the research notes.

## Next action

Release manager: integrate after PR 123. Then test on the N670.

## References

- [ADR 0054](../adr/0054-gigaset-dect-systems.md)
- [Gigaset N670 evidence](../research/gigaset-n670.md)
