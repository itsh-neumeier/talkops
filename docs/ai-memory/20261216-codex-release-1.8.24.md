# TalkOps 1.8.24 release

## Task state

- Task ID: 20261216-codex-release-1.8.24
- Date: 2026-12-16; resumed 2026-12-17, Europe/Berlin
- Tool: Codex (release manager)
- Status: Completed
- Branch: codex/release-1.8.24 (merged and removed)
- Base commit: 00b968c0cb8b8d40312e52933d8c0144d1e36e34
- Integration PR: https://github.com/itsh-neumeier/talkops/pull/119
- Final candidate: c971a6b000bc1f42883b4cef47810100ea2c4a90
- Released main commit: 27cb2e4658fc2e2fc0bd997f1b98d97023e551a4
- Tag: v1.8.24, pushed once on the verified main commit
- Stable publication: 2026-12-17T07:57:28Z
- Release: https://github.com/itsh-neumeier/talkops/releases/tag/v1.8.24

## Goal and result

Publish user-selected 1.8.24 with exactly Claude Code PR117 and PR118.
Both source histories are preserved. No assigned contribution was omitted.
No Codex feature was assigned. PR91, PR93 and draft61 remain outside scope.

| Source | Frozen head | Result |
| --- | --- | --- |
| PR117 | 984c22bc1898dacd02cbdbece01f3eec4b8b9e47 | Voicemail caller phone book names |
| PR118 | 64a4fc58447aa8f819e966fdcc173e5c3e4f32bf | Gigaset N670 DECT systems |

## Decisions and compatibility

- User explicitly selected 1.8.24 for the additive scope. No endpoint or field
  removed. Keep stored voicemail caller_name/caller_number; add resolved caller.
- Merge117 then118 without conflicts. Fresh premerge checks confirmed source
  heads, base main, no protection/rulesets and successful required checks.
- Eight Cargo workspace versions and npm roots match 1.8.24. No dependency upgrade.
  Current EN/DE install examples and English changelog updated.
- Migration 20261216000001_dect_systems adds cells, handsets and enum types.
  All 60 previously released SQL files remain unchanged; 61 unique ordered IDs.
- Back up before upgrade. Update server/worker together and reload the UI.
  Old-binary rollback needs the matching pre-upgrade DB backup.
- Gigaset profiles remain hardware-untested. No real device registration/calls,
  firmware operation, resync, provisioning deployment or live system change.
- Four release images target amd64 per current ADR0050. No arm64 request and
  no architecture/runner repository-variable change.

## Validation

- Local clean npm ci, lint, type check (zero errors/warnings), 94 web tests,
  production build and Rust fmt passed. Docs: 13 tests, 75 pages/694 links.
- Mocked production UI smoke with Playwright/Edge passed in EN/DE: DECT card,
  manager cell and handset save. No real device touched; preview stopped.
- Static: 61 migrations/60 unchanged; 2,907 locale keys/placeholders match;
  52 unique ADRs and valid index links. Version-only lock comparisons passed.
- Manual review: tenant/phone/device checks, phones.manage, encrypted access
  codes, audit payloads without secrets, transactional manager-MAC changes,
  provisioning routes and additive voicemail API/UI contract.
- Final candidate PR CI49998276014/E2E49998276025 and push
  CI49998266692/E2E49998266721 passed. All 20 required contexts succeeded;
  two branch-only Coral trial contexts skipped as designed. No gate waived.
- Exact-main CI 50001760054 and E2E 50001760042 passed before the tag push.
  CI covers full Rust/Postgres/LDAP, web/browser, Compose, images and smoke;
  E2E covers fax, SIPp and browser softphone on the combined state.
- Release 50004548865, tag CI 50004548994, tag E2E 50004549032 and FreeSWITCH 50004548938 passed.
  All four GHCR versioned manifests/config labels verified for amd64. Version
  labels are v1.8.24 and revision labels match the released main commit.
  Moving tags 1.8/latest have the same platform digests as 1.8.24.
- CodeRabbit CLI unavailable; manual review used, no CodeRabbit result claimed.
  Full STE standard unavailable; repository clarity rules applied, full review pending.

## Earlier external failure

On 2026-12-16 public Docker Hub downloads failed before application tests:
push CI49899348717/PR CI49899474522 through attempt2 and push E2E49899348672/
PR E2E49899474441 through attempt3. BuildKit and postgres pulls returned
unauthorized / too many failed login attempts. Cooldown retries failed.
Documentation-only blocked checkpoint 6c8c3ed used skip-ci; it was never merged
or published. User resumed on 2026-12-17; normal candidate checks then passed
without changing tests, timeouts, workflows or runner routing.

## GHCR manifests

| Image | Architecture | Platform digest |
| --- | --- | --- |
| talkops-server | amd64 | sha256:2fbc5c290d61cc481c1636702aef0184d27d26ba837fcc2672ce55d59f06ae57 |
| talkops-media-worker | amd64 | sha256:2178a272fbcdeeb754a2980c2c2154d4d49f733b510a8a7ab492020b5a93dee6 |
| talkops-freeswitch | amd64 | sha256:88117817642171ae9545afa11889f9c587f3cf43b3af14e917f3e177afb3624d |
| talkops-coral-stt | amd64 | sha256:551397351048e06ff536656a796e20650064434ea7c3421df36033a7456b4e33 |

## Cleanup and open work

Removed only the three unchanged fully merged batch branches with expected-head
checks and atomic deletion. Preserve all unrelated PRs, branches and foreign
worktrees. Primary checkout and pre-existing untracked summaries are untouched.
Prior detached release14 checkpoint remains under a local-only audit tag.
Final audit differs from the release commit only in this task record.

Gigaset device validation remains pending: ConfirmedBaseStations MAC format,
productID, repeated add_hs, file-name case and firmware XML version. No hardware
acceptance is claimed by this release.

## Next action

None for this release. Hardware acceptance and other PRs are separate work.
