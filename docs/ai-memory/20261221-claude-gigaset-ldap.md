# LDAP phone book for each DECT handset

## Task state

- Task ID: 20261221-claude-gigaset-ldap
- Date: 2026-12-21
- Tool: Claude Code
- Status: Completed
- Branch: claude/gigaset-ldap
- Base commit: 379ea37
- Related commits or PR: Pending

## Goal

Give each handset of a Gigaset base its own TalkOps phone book, with contacts
and internal destinations in separate folders. No additional server.

## Result

The function is complete and off by default. The work is local. There was no
test on a Gigaset base.

## Changes

- `crates/talkops-api/src/phonebook_ldap.rs`: read-only LDAP listener.
- `crates/talkops-api/src/routes/dect.rs`: API for the mode and for the sections
  and the name of a handset.
- `crates/talkops-provisioning`: LDAP parameters in the Gigaset file.
- `migrations/20261221000001_dect_handset_phonebooks.sql`: three columns.
- `web/src/lib/components/PhoneDectSystem.svelte`: settings on the phone page.
- `docker-compose.yml`, `.env.example`: `TALKOPS_LDAP_LISTEN`.
- User documentation in English and German, ADR 0062.

## Decisions

- See ADR 0062. The XML requests of the base do not name the handset, so LDAP
  with a login for each handset is necessary.
- The default port is 10389. The container cannot use port 389.
- A handset change must not touch `dect_handsets.updated_at`: it opens the
  registration window of the base.

## Checks

- Passed: `cargo fmt`, `cargo clippy --workspace --all-targets --locked` and
  `cargo test --workspace --locked`. The tests include a real LDAP client with
  two handsets of one base.
- Passed: Prettier, ESLint, svelte-check, npm test (97), web build, wiki check
  and the provisioning library checks.
- Passed: Playwright run of the new settings, desktop and mobile width.
- Not run: OpenLDAP, rclone, backup and TFTP tests that need tools of the CI
  runner; FreeSWITCH and SIPp stack; test on a Gigaset base.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Device test: list, search, caller lookup, directory key, INT key, and a
  handset with its own phone book name (`LDAPDir.1` and higher are not in the
  Gigaset documentation).
- Upgrade: the new compose file and a firewall rule for TCP port 10389 are
  necessary only for this function. The default also works with the old file.

## Next action

Open the PR and do the device test.

## References

- `docs/adr/0062-ldap-phone-book-for-dect-handsets.md`
