# TalkOps 1.8.24 release

## Task state

- Task ID: 20261216-codex-release-1.8.24
- Date: 2026-12-16, Europe/Berlin
- Tool: Codex (release manager)
- Status: In progress; GHCR publication verification
- Branch: codex/release-1.8.24
- Base commit: 00b968c0cb8b8d40312e52933d8c0144d1e36e34
- Related PR: https://github.com/itsh-neumeier/talkops/pull/119

## Goal and scope

Publish user-selected 1.8.24 with exactly PR117 and PR118. Preserve both source
histories, foreign worktrees and unrelated open work.

| Source | Contributor | Frozen head | Result |
| --- | --- | --- | --- |
| PR117 | Claude Code | 984c22bc1898dacd02cbdbece01f3eec4b8b9e47 | Voicemail caller names; integrated |
| PR118 | Claude Code | 64a4fc58447aa8f819e966fdcc173e5c3e4f32bf | Gigaset N670 DECT; integrated |

Neither source was already in main. No dependency between the PRs. Both source
heads have successful normal CI/E2E, with conditional trial publication skipped.
PR118 suggests a minor release, but the user's explicit latest selection is
1.8.24. Changes are additive; no published endpoint or response field is removed.
No ready Codex feature contribution was assigned to this batch.

PR91, PR93 and draft61 are outside the explicit scope and remain untouched.
Source branches and commits, rather than other chats, are the handoffs.

## Result and decisions

- Verified remote main/default branch, allowed merge commits, no branch protection
  or rulesets at intake. Latest release 1.8.23; tag v1.8.24 unused.
- Reused the clean owned release worktree. Preserve its older detached task
  checkpoint under local-only tag audit/local-release-1.8.14-checkpoint.
  Do not resume or republish that historical release task.
- Merge PR117 then PR118 without rewriting history. No conflict; api.ts merged
  mechanically and retains both additions. Restrict manager changes to metadata.
- Keep caller_name/caller_number and add resolved caller data in the voicemail
  response. Use the existing Directory/CallParty behavior and box-owner lookup.
- Gigaset profiles remain not_tested/untested. No real N670 validation, firmware
  conversion, resync, provisioning deployment or handset registration is claimed.
- Migration 20261216000001_dect_systems adds cells/handsets and enum types.
  Back up before upgrade. Update server/worker together and reload the UI.
  Rollback to old binaries needs the matching pre-upgrade DB backup.
- Current release workflow/ADR0050 defaults to amd64. No arm64 request for this
  release. RELEASE_ARM64 and CI_RUNNER were absent at intake. Keep that contract.

## Checks

- Source117 PR CI41613359656/E2E41613359666 and push
  CI41613351861/E2E41613351830 passed.
- Source118 PR CI49886048913/E2E49886048848 and push
  CI49885982225/E2E49885982223 passed.
- Local Rust fmt passed. Docs: 13 tests, 75 Wiki pages/694 links passed.
- Static metadata comparison: only eight workspace package versions and npm
  root versions changed from the combined source baseline; no dependency upgrade.
- Migrations: 61 unique ordered IDs, all 60 released SQL files unchanged.
  Only new ID: 20261216000001. All 2,907 locale keys/placeholders match.
  ADR IDs/index links are unique/valid (52 ADR files).
- Manual review: tenant/phone/device checks, phones.manage, encrypted handset
  access codes, audit payloads without access codes, transactional manager-MAC
  changes and root/directory provisioning routes. Voicemail keeps old fields.
- Local clean npm ci, lint, type check (zero errors/warnings), 94 unit tests
  and production build passed. Full CI is blocked by external registry access.
- Full Linux/Postgres/LDAP, Compose, images and SIPp/browser evidence will use CI.
  Source118 did not run a physical N670 or browser test of the new card. Existing
  browser suites run in CI; hardware checks remain user-owned after release.
- CodeRabbit CLI unavailable; manual review used, no CodeRabbit result claimed.
  Full ASD-STE100 standard unavailable; repository clarity rules applied;
  full language review pending.

## Next action

Restore public Docker Hub access on the CI runners. Create a normal candidate
commit without the documentation skip marker and run all candidate CI/E2E.
Only after success: merge, verify exact-main CI/E2E, tag once and verify release.
Do not publish this blocked candidate or treat the docs-only checkpoint as tested.

## References

- https://github.com/itsh-neumeier/talkops/pull/117
- https://github.com/itsh-neumeier/talkops/pull/118
- docs/ai-memory/20261102-claude-voicemail-phonebook-names.md
- docs/ai-memory/20261216-claude-gigaset-dect.md
- docs/ai-memory/20261030-claude-release-1.8.23.md
- docs/adr/0050-release-architectures.md
- docs/adr/0054-gigaset-dect-systems.md
- docs/release-workflow.md

## Blocked verification checkpoint

- Tested product candidate: 9785be28898eb2564d04be36337094ee5699d5df.
- Local production UI smoke passed with bundled Playwright and Edge in EN/DE:
  DECT card render, default manager cell, base-station save and handset/IPUI/PIN
  save with mocked APIs. No real device touched. Owned preview process stopped.
- Push CI49899348717 and PR CI49899474522: attempt2 failed. Rust cannot start
  postgres:17-trixie; image jobs cannot pull moby/buildkit:buildx-stable-1.
- Push E2E49899348672 and PR E2E49899474441: attempt3 failed before any TalkOps
  build/test. Docker Hub returns unauthorized: incorrect username or password,
  then too many failed login attempts for username or IP address.
- Bounded retries included a cooldown longer than five minutes. No test assertion,
  timeout, workflow or runner-routing change. No further automatic retries.
- Web, Compose, docs, fax fixtures and Coral tooling jobs passed. Rust/runtime
  and actual SIPp execution remain unverified on this combined candidate.
- The final documentation-only commit uses [skip ci] to save this blocker in
  Git/PR without repeating rejected registry pulls. It does not waive any gate.
  Resume with a normal candidate and all required checks after registry recovery.
- Main remains 00b968c0cb8b8d40312e52933d8c0144d1e36e34; v1.8.24 is unused.
  No main merge, source merge closure, tag push, release, branch deletion or
  production deployment. Both source PRs and all unrelated work are preserved.
- Primary checkout keeps its four untracked summaries; foreign worktrees untouched.

## Resume on 2026-12-17

- User explicitly requested publication again. Main and both source heads remain
  unchanged. v1.8.24 is unused; latest is still 1.8.23.
- Create a normal candidate commit to run all CI/E2E again after the prior
  registry failure. Preserve the failed-run record and all required gates.
- No product, dependency, assertion, workflow, timeout or architecture change.

## Successful candidate and merge

- Final candidate c971a6b000bc1f42883b4cef47810100ea2c4a90 passed all20 required
  check contexts. Only two branch-only trial image contexts skipped as designed.
- PR CI49998276014/E2E49998276025 and push CI49998266692/E2E49998266721 passed.
- Rust591 passed/two ignored, web94 and all existing browser suites passed.
- Fresh premerge checked base main, frozen sources, repository rules and versions.
- PR119 merged into exact main 27cb2e4658fc2e2fc0bd997f1b98d97023e551a4. The tree equals the candidate.
- Exact-main CI/E2E pending; no tag or GHCR publication yet.

## Validated tag publication

- Exact-main CI50001760054 and E2E50001760042 passed before publication.
- Annotated v1.8.24 pushed once on27cb2e4658fc2e2fc0bd997f1b98d97023e551a4.
- Tag object3e3e37b71c8a7a086b8bf33da30794c7b0623953. No published tag moved.
- Release workflow, GitHub release and four amd64 GHCR manifests still require
  verification. User explicitly requested GHCR availability on2026-12-17.

## GHCR availability checkpoint

- Stable GitHub release published2026-12-17T07:57:28Z; Release50004548865 passed.
- All four versioned amd64 manifests and OCI configs verified directly on GHCR.
  Version labels are v1.8.24; revisions match27cb2e4658fc2e2fc0bd997f1b98d97023e551a4.
  Tags1.8/latest have identical platform digests to1.8.24.
- Curated English release notes published. Additional tag CI50004548994 and
  E2E50004549032 still running; FreeSWITCH50004548938 passed.
- No physical N670 or production deployment claim. Final audit/cleanup pending.
