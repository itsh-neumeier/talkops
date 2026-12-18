# Gigaset N670: HTTP authentication for provisioning

## Task state

- Task ID: 20261217-claude-gigaset-http-auth
- Date: 2026-12-17
- Tool: Claude Code
- Status: Completed
- Branch: claude/gigaset-http-auth
- Base commit: 3738444 (origin/main, TalkOps 1.8.25)
- Related commits or PR: follow-up of PR 118

## Goal

A user added an N670 in release 1.8.25. The base reported "Provisioning
failed" with a DHCP URL that contains the credentials.

## Result

- The file sends `Security.global.HTTPAuthUsername` and `HTTPAuthPassword`.
  Before, the file replaced the URL with one without credentials and sent no
  credentials. The next request could not log in.
- The request list records `provisioning.xml`, the first request of a base.
- `/provisioning.xml` and `/<MAC>.xml` in the web root get the provisioning
  answer. Before, the web UI answered with HTML and status 200. The URL in
  the file ends in a slash. A double slash also works.
- The phone page shows the provisioning directory for a Gigaset base. Before,
  it showed the device directory and the file URL.
- The UI hint and the guides name the separate credential fields.

## Decisions

- The URL in the file stays free of credentials. The base has its own fields.
- No `AcceptAllCertificates`: this would weaken TLS checks.

## Checks

- Passed (rust:1-trixie, Postgres 17): fmt, clippy with `-D warnings`,
  `cargo test --workspace` (595 passed, 0 failed).
- Passed (node:22): `npm run check`, `npm test` (94), Prettier on changed files.
- Not run: web build, E2E/SIPp, browser test of the changed phone page.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- No migration.
- Proposed next task: XML corporate directory (`XMLDir.1.*`) from the TalkOps
  phone book.
- The user reports a successful provisioning run on release 1.8.25 with the
  directory URL. The exact cause is not isolated.
- Not tested on the device: the changed file, handset registration and calls.

## Next action

Release manager: review and integrate the PR. Then test the new file on the
N670, also the next scheduled request.

## References

- [Gigaset N670 evidence](../research/gigaset-n670.md)
- [Initial task](20261216-claude-gigaset-dect.md)
