# Message indicator that does not go out

## Task state

- Task ID: 20261221-claude-gigaset-mwi
- Date: 2026-12-21
- Tool: Claude Code
- Status: Completed
- Branch: claude/gigaset-mwi
- Base commit: 379ea37
- Related commits or PR: Pending

## Goal

A Gigaset handset shows "01 message" for the network mailbox although the
mailbox has no messages.

## Result

TalkOps now answers each MWI subscription with the current counts. The work is
local. The fault was not reproduced on a base.

## Changes

- `crates/talkops-api/src/telephony.rs`: answers the `MESSAGE_QUERY` events of
  FreeSWITCH for the subscription that asked. `mwi_state` gives the counts of a
  device; a disabled mailbox has 0.
- `crates/talkops-api/src/voicemail/mod.rs`, `routes/voicemail.rs`: a change of
  the mailbox settings sends the counts. Before, disabling a mailbox left the
  indicator on.
- `crates/talkops-api/tests/voicemail.rs`: test of the counts of a device.

## Decisions

- FreeSWITCH 1.10.12 (`sofia_presence.c`) fires `MESSAGE_QUERY` for each new
  or refreshed subscription. TalkOps did not answer. A base that missed one
  NOTIFY, for example during a restart, kept the old state.
- TalkOps must not send a message to devices that did not ask. The first
  version sent the counts at each registration, also without a mailbox. The
  SIPp callee of the E2E test stopped at this NOTIFY and the call failed. Now
  only subscriptions, enabled mailboxes and a switched mailbox get a message.
- This is the probable cause, not a proven one. Alternative: the base also
  counts saved messages. Then the mailbox still has a message in TalkOps.

## Checks

- Passed: `cargo test -p talkops-api --lib` (122) and `--test voicemail` (3).
- Passed: `cargo clippy -p talkops-api --all-targets --locked -- -D warnings`.
- Failed, then corrected: E2E (SIPp) with the first version, see Decisions.
- Not run: test on a Gigaset base.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Device test: the indicator must go out after the next subscription refresh or
  a restart of the base.

## Next action

Open the PR and do the device test.

## References

- None.
