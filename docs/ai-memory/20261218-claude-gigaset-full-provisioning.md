# Gigaset N670: resync and complete provisioning

## Task state

- Task ID: 20261218-claude-gigaset-full-provisioning
- Date: 2026-12-18
- Tool: Claude Code
- Status: Completed, device test open
- Branch: claude/gigaset-full-provisioning
- Base commit: 85bef4b (branch claude/gigaset-phonebook, PR 124)
- Related commits or PR: depends on PR 123 and PR 124

## Goal

A registered S700H PRO had no SIP account on the N670 of the user. The user
also asked TalkOps to provision the system completely and to start a resync.

## Result

- Cause: the base has the role "All in one + internal telephony". TalkOps
  needs the role "All in one". UI hint and guide explain the role change.
- Resync and restart with `check-sync`, also automatic after a change on the
  DECT card.
- Own SIP account `dect-<mac>` of the base (`gigaset_sync_auth` in
  `routes/provisioning.rs`, `render_base` in `fsxml/directory.rs`).
- Registration window of 15 minutes, daily interval, language, tones.

## Decisions

- TalkOps does not send `vdm.localpbx.mode`: the first change resets the base.
- TalkOps does not set the web interface password: its format is not
  documented.

## Checks

- See the PR for the results.
- Not run: device test, E2E/SIPp, browser test.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- No migration. Merge PR 123, then PR 124, then this branch.
- Device test: list in the section "Remote resync and system settings" of the
  research notes.

## Next action

Test on the N670 of the user after the role change.

## References

- [ADR 0054](../adr/0054-gigaset-dect-systems.md)
- [Gigaset N670 evidence](../research/gigaset-n670.md)
