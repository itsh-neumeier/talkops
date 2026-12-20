# RTP timer on the trunk profile

## Task state

- Task ID: 20261218-claude-trunk-rtp-timer
- Date: 2026-12-18
- Tool: Claude Code
- Status: Completed
- Branch: claude/ecstatic-tesla-a74c81
- Base commit: 3738444
- Related commits or PR: [PR 129](https://github.com/itsh-neumeier/talkops/pull/129)

## Goal

Confirm and correct silent announcements on SIP trunks behind NAT. The
prototype of PR 125 found the problem on its VPN profiles.

## Result

The problem is confirmed with the settings of profile `external`. Test setup:
FreeSWITCH image 1.8.25, simulated NAT without a port forward, simulated provider.

Without an RTP timer FreeSWITCH sent 3 RTP packets and then waited for RTP.
The provider did not hear an announcement, an early media announcement or a
voicemail greeting. Audio that the provider sent did not help, because NAT
dropped it. With the correction the provider hears all three.

The correction is in the source code. No release contains it.

## Changes

- `crates/talkops-api/src/fsxml/sofia.rs`: profile `external` sets
  `rtp-timer-name=soft` and `rtp-notimer-during-bridge=true`. A unit test
  examines the rendered XML.

## Decisions

- Do not use `soft` alone. During a bridge it added a median delay of 3 to
  27 ms from trunk to phone. It also made the RTP timeouts active for bridged
  calls: a silent hold by the provider ended at `rtp-hold-timeout-sec`.
- With `rtp-notimer-during-bridge=true` bridged calls keep the behavior of
  1.8.25: median delay 0.1 to 0.3 ms and no end on a silent hold.
- Keep profile `internal` unchanged. The same silence occurs there if a phone
  sends no RTP, for example for a prompt before answer (`blocked_outbound`).
  Phones usually send RTP after answer, and no NAT is between them and
  FreeSWITCH in the usual setup. The timer passed the same tests on `internal`,
  but WebRTC, video and the jitter buffer were not examined with the timer.

## Changed behavior

`rtp-timeout-sec` (300 s) had no effect without a timer. It now applies on
trunks when the call is not bridged: announcement, menu, queue, voicemail,
conference. FreeSWITCH ends the call with `MEDIA_TIMEOUT` if it receives no
RTP for 300 s. The test used 6 s in place of 300 s.

## Checks

- Passed, 3 settings compared (no timer, `soft`, `soft` without bridge timer):
  announcement, early media, voicemail, bridge in both directions, DTMF in
  both directions, stereo recording, greeting and voicemail after a bridge.
- Passed: direct media (ADR 0053) between two phones, 0 RTP packets at the PBX.
- Passed: 3 timing runs for each setting, clean, with 0 to 30 ms jitter and
  after a stall of 400 ms.
- Passed: `cargo fmt --all --check`, clippy with `-D warnings`.
- Passed: `cargo test --workspace --locked`, 595 of 596 in the first run, 2
  ignored. `transfers_with_webdav_ftp_sftp_and_s3` failed with rclone 1.60.1
  of Debian. All 6 tests of that file passed with rclone 1.75.2, the CI version.
- Not run locally: fax and browser softphone tests. The E2E workflow of the PR
  runs them. Fax already sets `rtp_timer_name=soft` for each call.
- Not run: a call with a real provider.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- No migration. PR 125 is not necessary for this change. Its VPN profiles
  should use both settings.
- Possible next task: the timer on `internal`, with browser and video tests.

## Next action

Release manager: examine the PR and its CI and E2E results.

## References

- [ADR 0053](../adr/0053-door-direct-media.md)
- [Fax summary](20261018-codex-fax-sip-proposal.md)
- [PR 125](https://github.com/itsh-neumeier/talkops/pull/125)
