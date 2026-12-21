# Maintenance audit of TalkOps 1.9.2

## Task state

- Task ID: 20261221-claude-maintenance-audit
- Date: 2026-12-21
- Tool: Claude Code
- Status: Completed
- Branch: `claude/maintenance-audit`
- Base commit: `18ea71e85b44fa3b7a2134a967cfb1f9a95334f5`
- Related commits or PR: Pending

## Goal

Review the current version. Correct confirmed problems with low risk. Give
priority to the German voice box announcements and to the provisioning templates.

## Result

- Counts in the voice box are whole sentences. Mixed boxes give new and saved
  messages separately.
- The template editor works for all manufacturers and has more functions.
- HTTP trace data contains no query strings and no Cisco directory token.
- `*98` has a limit for incorrect PINs over many calls.
- Dialogs keep the keyboard focus.
- Compatible dependency updates corrected 25 of 45 advisories.

No person listened to the announcements on a phone.

## Changes

- `crates/talkops-core/src/prompts.rs`, `voicemail_config.rs`, `voicemail.rs`:
  hundreds, count sentences and retired prompts
- `crates/talkops-media-worker/src/counts.rs`: background renderer
- `crates/talkops-api/src/voicemail/`: playback, fallback and PIN limit
- `crates/talkops-api/src/util.rs`: trace redaction
- `crates/talkops-api/src/routes/provisioning_admin.rs`,
  `crates/talkops-core/src/phone_provisioning.rs`: copy, delete and preview
- `web/src/routes/phones/templates/+page.svelte`,
  `web/src/lib/components/CodeEditor.svelte`, `web/src/lib/provisioning.ts`: editor
- `web/src/lib/dialog.ts`, `Modal.svelte`, `SortButton.svelte`: accessibility
- `Cargo.lock`: security updates

## Decisions

- One sentence with a comma on each side of the number. A sentence without
  commas gave worse recognition of the number.
- "Nachricht 2 von 4" stays. The measured difference was too small.
- The API accepts settings for the retired prompts and ignores them. Thus old
  settings do not prevent a save.
- `*97` has no PIN limit, because it uses no PIN.
- `rustls` stays at 0.23.47. Version 0.23.48 makes `ring::default_provider`
  deprecated and Clippy fails.
- `is_multiple_of` is not permitted with the minimum Rust version 1.85.

## Checks

- Passed: format, Clippy, 658 workspace tests with LDAP and PostgreSQL 17, TFTP,
  Python tests, web lint, type check, 97 unit tests, build, 26 browser scripts,
  setup recovery script and Compose files
- Failed: none after the corrections
- Not run: phone listening test, real devices, local SIPp test and image builds
- STE review: own review with the project rules; full standard unavailable

## Dependencies and open work

- Migration IDs: none
- The `sounds` volume and its backup become larger by approximately 30 MB for
  each language and speed in use.
- Open findings and decisions D1 to D5 are in the report.

## Next action

Listen to the announcements on a phone. Then decide about D1 to D5.

## References

- [Report](../maintenance/2026-12-21/maintenance-audit/report.md)
- [Voice box speech](../voicebox-speech-speed.md)
