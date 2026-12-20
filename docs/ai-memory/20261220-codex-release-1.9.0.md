# TalkOps 1.9.0 release

## Task state

- Task ID: 20261220-codex-release-1.9.0
- Date: 2026-12-20, Europe/Berlin
- Tool: Codex (release manager)
- Status: Completed
- Branch: codex/release-1.9.0 (merged and removed)
- Base commit: e7a95c26b272e408a08eaced258dc4cf913c7542
- Integration PR: https://github.com/itsh-neumeier/talkops/pull/131
- Final candidate: 33e0df55970aec2525a440fa43b6d270cbc6ddcb
- Released main commit: 2ad364cfb0a647e39e6d394330dcd1effccf18a4
- Tag: v1.9.0, pushed once after exact-main CI/E2E passed
- Stable publication: 12/20/2026 13:38:41
- Release: https://github.com/itsh-neumeier/talkops/releases/tag/v1.9.0

## Goal and result

Publish the latest ready development. User explicitly added PR130 and resumed
publication after a pause. Both tools' ready source histories are preserved.
No assigned contribution was omitted. Draft61 is unfinished and excluded.
PR128 is closed without merge and is outside this batch.

| PR | Contributor | Source head | Result |
| --- | --- | --- | --- |
|129|Claude Code|8606d1574ee567ef3b6ee4d0d09e8c1b2f4c62ff|Trunk RTP announcements behind NAT|
|130|Codex|e73e80b4c9a61c25ff9bb894957d4f12b2505ddc|Structured contacts and Gigaset policies|

## Decisions and compatibility

- Fresh owned worktree release-1.9.0/talkops. Merge129 then130 without conflicts,
  history rewriting or manager code fixes. Chat attachment limit was reached.
- Minor 1.9.0 follows SemVer for additive Gigaset and contact functionality.
  Earlier unpublished local 1.8.27 metadata is superseded and preserved separately.
- Migrations 20261219000001_contact_names and 20261219000002_gigaset_policies.
  All 63 previously released SQL files unchanged; 65 unique ordered IDs.
- Back up first. Name separation is heuristic and editable. Contact IDs/numbers,
  original labels and legacy combined-name inputs are preserved. Update server
  and worker together; reload the UI. No dependency upgrade in release metadata.
- Trunk timer soft allows audio before received RTP. Disable it during bridges.
  Unbridged announcements/menus/queues/voicemail/conferences now end after 300s
  without received RTP. Internal profile and bridge timing stay unchanged.
- Gigaset policies/assets encrypted; previews redact secrets. Delivery checks
  tenant/system/IPUI/asset ownership; desired revisions differ from downloads.
  Saving a policy does not itself resync hardware. Maintenance remains explicit.
- Settings/SUOTA require confirmed base firmware 2.68+, service TLS profiles 2.70+.
  Firmware metadata is operator supplied, not vendor signature verification.
  No factory reset, automatic role change or new SIP TLS listener.
- Device acceptance remains pending. Test one base before wider rollout.
- Five amd64 release images. No arm64 request or runner/architecture variable
  change. Optional GPU/Coral acceptance limits from 1.8.26 remain in force.

## Validation

- Local Rust fmt; clean npm ci, lint, type check (0 errors/warnings), 94 web tests
  and production build passed. Docs:13 tests, 75 Wiki pages/700 links passed.
- Static: ten workspace/npm versions match 1.9.0; strict baseline comparison found
  no dependency upgrade; 3,085 DE/EN keys/placeholders; 57 unique ADR files.
- Mocked production UI smoke passed in EN/DE: DECT cell/handset saves, Gigaset
  policy revision/save, redacted preview and explicit resync. Saving the policy
  does not send a resync; maintenance stays disarmed. No browser errors. Owned
  preview stopped. No real device, certificate, network or firmware action.
- Manual integration review: permissions/tenant scope, asset references and
  ownership, secret redaction, policy revisions, generated-identity boundaries,
  contact/legacy inputs and UI/API contracts.
- Candidate runs: CI/pull_request:50605919531, E2E/pull_request:50605919513, CI/push:50605914863, E2E/push:50605914859.
  All 22 required contexts passed; only branch-only Coral trial contexts skipped.
- Exact-main CI 50629762205 and E2E 50629762219 passed before tag push. Main Rust totals:
  651 passed,0 failed,3 ignored. Full Rust/Postgres/LDAP,
  web/browser, Compose, images/runtime smoke, fax, SIPp and softphone covered.
- Release workflow 50631862336 succeeded. All five GHCR versioned amd64 manifests
  and OCI version/revision labels match. Anonymous manifest access verified.
  Moving tags 1.9/latest have the same platform digests as 1.9.0.
- Full STE standard unavailable; repository clarity rules applied, full review pending.

## GHCR manifests

| Image | Architecture | Platform digest |
| --- | --- | --- |
| talkops-server | amd64 | sha256:04c7c0f004499eda9dc77bbc17c9cd17610ab739922034f5b930a269689db3c0 |
| talkops-media-worker | amd64 | sha256:df41dfc5deb984141361f1c5edb61323683d0d9046d3c3e57e90a291ca5f2d9d |
| talkops-freeswitch | amd64 | sha256:fa875e3d9b69837fe0cb04eec08d9ec6ea9e46422805529af94fd90c7909b1ff |
| talkops-coral-stt | amd64 | sha256:475b41083dec4542e63aaeeda28a4a781e63313c1f963c0a3d39b0accedadb2c |
| talkops-cuda-stt | amd64 | sha256:3d6df3c76a796c40ea2aac36b3e28734500dedd6f2c94617d5f3392644d540e8 |

## Cleanup and open work

Removed only three unchanged fully merged source/integration remote branches
with expected-head checks and atomic deletion. Preserve draft61, unrelated
branches and every foreign worktree. No published tag moved. This final audit
changes only its own task record compared with released main.

Real Gigaset base/handset, provider, mailbox/MWI, update schedule and firmware
acceptance remain pending. No production rollout or device acceptance claimed.
The earlier live-update task remains unfinished before deployment. Its private
backup and unsaved browser drafts are recorded on codex/deploy-1.8.26. Reinspect
live state and take a fresh backup before any deployment; do not submit old drafts.

## Next action

None for this release. Resume the separately authorized live update only after
fresh live-state and backup checks. Device acceptance remains operator work.
