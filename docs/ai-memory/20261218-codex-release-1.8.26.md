# TalkOps 1.8.26 release

## Task state

- Task ID: 20261218-codex-release-1.8.26
- Date: 2026-12-18, Europe/Berlin
- Tool: Codex (release manager)
- Status: Completed
- Branch: codex/release-1.8.26 (merged and removed)
- Base commit: 37384449d5663074fcfa4f095e3a8d99ddfe9794
- Integration PR: https://github.com/itsh-neumeier/talkops/pull/127
- Final candidate: a7682473203d16d6036acd0554b46f7cec1b854e
- Released main commit: e7a95c26b272e408a08eaced258dc4cf913c7542
- Tag: v1.8.26, pushed once after exact-main CI/E2E passed
- Stable publication: 12/18/2026 14:49:58
- Release: https://github.com/itsh-neumeier/talkops/releases/tag/v1.8.26

## Goal and result

Publish the ready open contributions. User selected 1.8.26 because 1.8.25 was
already published, and explicitly required PR126. All seven source histories
are preserved. No assigned contribution was omitted. User explicitly deferred newly arrived PR128 and PR129 to the next release. Draft PR61 remains
unfinished and excluded. No Codex feature was assigned to this batch.

| PR | Contributor | Source head |
| --- | --- | --- |
| 91 | Claude Code | 039284c12325292fc46ead41b9fb0a9f13f37239 |
| 93 | Claude Code | 1f19fb4a3f1b449fbe5b3f77af4fa2d848817cea |
| 122 | Claude Code | fd515db4d55b2cac13b27aa2e547d3369b12449c |
| 123 | Claude Code | 2fc5fb422b96f0f68dcca3730c394a1c7f8de914 |
| 124 | Claude Code | 85bef4b7bfe12471183808e4af6d57687fbf1695 |
| 125 | Claude Code | d6e4539ada59f10a38fedd341974655f003b5b3e |
| 126 | Claude Code | 53e2a84fe27433aceccdf531dbcd7ed93588bab2 |

## Decisions and compatibility

- Merge123,124,126,93,122,125. PR93 contains PR91 with integration fixes.
  PR91 alone had stale conflicts and failed checks; the final combined state
  passed all required checks. No failed gate was waived.
- Preserve Coral ADR0056; renumber only the new VPN ADR to 0057 and fix links.
  Its accepted decision is preserved. No production VPN routing is enabled.
- Rename only unreleased CUDA migration20261115000001 to20261218000001.
  SQL content unchanged; 63 unique ordered IDs, all 62 released SQL files unchanged.
- Ten Cargo workspace versions and npm roots match 1.8.26. npm regenerated root
  metadata; strict baseline comparison found no manager dependency upgrade.
  New source dependencies from PR93 are preserved.
- Additive runtime behavior. Unified speech-service routes replace unreleased
  PR91 routes. Existing Coral connections remain supported.
- Back up before upgrade. Use the updated Compose file (writable Coral model
  volume), update server/worker together and reload UI. Old-binary rollback
  needs the matching database backup.
- Gigaset provisioning replaces a manually set corporate directory. Set the
  documented All in one role and start provisioning once. TalkOps does not
  change the reset-sensitive base role or set its undocumented web password.
- Optional CUDA profile and five release images target amd64. No arm64 request
  or runner/architecture variable change. GPU runtime/driver prerequisites and
  pending acceptance measurements remain documented. No model weights shipped.

## Validation

- Local Rust fmt; clean npm ci, lint, type check (0 errors/warnings),94 web
  tests and production build passed. Windows CRLF lint noise was resolved only
  in the owned checkout, without mass source formatting.
- Docs: 13 tests, 75 Wiki pages/698 links passed.2,975 DE/EN keys/placeholders
  match; 56 unique ADR files/index links. All seven source heads are ancestors.
- Mocked production UI smoke with Playwright/Edge passed in EN/DE: DECT card,
  manager cell and handset save, two automatic resync requests without reboot,
  no browser errors. Owned preview stopped. No real device touched.
- Manual integration review: phone permissions, base account no-calls context,
  credential redaction, tenant scope, model permissions/audit, archive limits,
  and shared API/UI routes. Physical device/GPU acceptance is not claimed.
- Candidate push CI50310689118 attempt2 reran only documentation after GitHub
  returned completed steps/success with an inconsistent in-progress job status.
  The rerun completed successfully. No test or workflow changed.
- Final candidate CI/E2E runs: CI/pull_request:50310698158, E2E/pull_request:50310698184, CI/push:50310689118, E2E/push:50310689117.
  All 22 required contexts passed; only branch-only Coral trial contexts skipped.
- Main Rust tests: 635 passed, 0 failed, 3 ignored. Image smoke versions match 1.8.26.
- Exact-main CI 50314940748 and E2E 50314940710 passed before tag push. Rust/Postgres/LDAP,
  web/browser, Compose, images/runtime smoke, fax, SIPp and softphone covered.
- Release workflow 50318467723 succeeded. Exact-main CI/E2E were already green before publication.
- Anonymous GHCR manifest access was verified for all five images.
- All five GHCR versioned amd64 manifests and OCI version/revision labels match.
  Moving tags 1.8/latest have the same platform digests as 1.8.26.
- Full STE standard unavailable; repository clarity rules applied, full review pending.

## GHCR manifests

| Image | Architecture | Platform digest |
| --- | --- | --- |
| talkops-server | amd64 | sha256:35532ce973278bcfb5a0ebdd8f80f10954ce83210c5c401fa7bd4f6f0899ae7a |
| talkops-media-worker | amd64 | sha256:46d438e067e57b3c656c24cd8b208aeaedbeae03b6b442a619667a352955f16f |
| talkops-freeswitch | amd64 | sha256:b4eb24d447d540c597ca506f9801cfd6ae566701b42b77ce5e490ec7d4f616fd |
| talkops-coral-stt | amd64 | sha256:13c2d06bd6095fb0ef096dd6027055fa8259863875e8ec990403951852b16233 |
| talkops-cuda-stt | amd64 | sha256:85ff486e456191e1c8b31e93bce83e1a327dad054670067be9023abef2485027 |

## Cleanup and open work

Removed only eight unchanged fully merged source/integration remote branches
with expected-head checks and atomic deletion. Preserve PR128, PR129, draft61, unrelated
branches and all foreign worktrees. No published tag moved. This final audit
changes only its own task record compared with released main.

Gigaset device validation remains pending: XML hierarchy, directory, registration,
resync and calls. CUDA acceptance needs accuracy and realtime/concurrency/VRAM
measurements on the production GPU. Coral needs a real model/TPU check. VPN
prototype 28/28 is source handoff evidence, not a local rerun or production pilot.
No deployment or hardware acceptance is claimed by this release.

## Next action

None for this release. Device/GPU acceptance, VPN implementation and PR128/PR129/draft61
are separate development work.
