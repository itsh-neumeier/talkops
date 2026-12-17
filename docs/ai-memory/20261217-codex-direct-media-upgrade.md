# Direct media upgrade compatibility

## Task state

- Date: 2026-12-17, Europe/Berlin
- Tool: Codex
- Status: In progress
- Branch: codex/door-direct-media-upgrade
- Base: 27cb2e4658fc2e2fc0bd997f1b98d97023e551a4 (verified origin/main, v1.8.24)
- PR: Pending

## Goal and evidence

The user requested regular upgrades with the deployed Direct Media feature.
The local 1.8.23-dm2 image has migration 20261205000001 (door direct media).
Regular 1.8.23 and 1.8.24 omit it and reject the database history.

Recovered the exact SQL from the deployed binary. Its SHA-384 checksum is
9f9dadb9736ded2fd325d8979b28584070d25b9acba3b4faaa211b7fd7a6f9cba0af694eb4bfbb3ee7c238fe44fcd555.
The recovered SQL hash matches the production record. The source branch
claude/door-direct-media is unpublished and was not found. The user does not
know its location. The deployed API uses an optional direct_media input
(create default false, update omission preserves) and a boolean response.
The deployed UI states that direct calls exclude browser phones, recording,
TalkOps DTMF unlock detection and voicemail.

## Changes and decisions

- Restore the exact migration, with LF enforced in .gitattributes.
- Implement the documented opt-in behavior in core/API, dialplan and EN/DE UI.
- Keep strict migration validation. Do not edit the production migration table.
- Add upgrade tests for both custom dm2 and regular 1.8.24 histories.
- Add API/dialplan tests for persistence and the direct media boundaries.
- Add ADR 0053 and user documentation. Do not change published release tags.
- This task prepares a development PR. Release integration follows the project
  release-manager workflow. Suggested regular patch version: 1.8.25.

## Live recovery during this task

The user reported disconnected trunks. Read-only inspection found zero SIP
profiles despite a healthy FreeSWITCH container. It had started while TalkOps
could not serve configuration. No calls were active. Restarted only FreeSWITCH
after confirming TalkOps readiness. Both SIP profiles then ran and all eleven
gateways reported REGED. The user confirmed that everything was connected.

The production server still uses the recovered 1.8.23-dm2 image, with its local
Compose pin. Backup directory: /root/talkops-recovery-20261217-110113.
The database, previous stack files and custom image are saved there privately.
Coral remains unavailable because its model directory is empty. The TPU is
ready. No model installation or physical door call was performed.

## Checks and next action

- Exact recovered migration checksum: passed.
- Passed: three native PostgreSQL migration tests, including the deployed
  checksum, custom dm2 upgrade and regular 1.8.24 upgrade.
- Passed: web type check (zero errors/warnings), 94 web tests, production build
  and Prettier lint. Normalized local web CRLF for checks; only four intended
  web files have content changes.
- Passed: 13 documentation tests and 75 Wiki pages with 694 local links.
- API/door/dialplan tests and full CI: pending. Reviewed the core and routing
  diff locally. No original source branch or physical door test is claimed.
- Local PostgreSQL test directory: C:/Users/timo/.codex/tmp/direct-media-pg.
  Intended listener: 127.0.0.1:55443. Local Docker daemon is unavailable.
- STE standard unavailable; repository clarity rules applied, full review pending.

Finish implementation and checks. Submit a focused PR with the exact migration
ID, compatibility evidence and remaining hardware verification. Keep the
working production recovery image until a compatible release is validated.
