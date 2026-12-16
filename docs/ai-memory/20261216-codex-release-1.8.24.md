# TalkOps 1.8.24 release

## Task state

- Task ID: 20261216-codex-release-1.8.24
- Date: 2026-12-16, Europe/Berlin
- Tool: Codex (release manager)
- Status: In progress; candidate validation
- Branch: codex/release-1.8.24
- Base commit: 00b968c0cb8b8d40312e52933d8c0144d1e36e34
- Related PR: Pending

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
- Local clean npm/lint/type/test/build is running. Final combined CI/E2E pending.
- Full Linux/Postgres/LDAP, Compose, images and SIPp/browser evidence will use CI.
  Source118 did not run a physical N670 or browser test of the new card. Existing
  browser suites run in CI; hardware checks remain user-owned after release.
- CodeRabbit CLI unavailable; manual review used, no CodeRabbit result claimed.
  Full ASD-STE100 standard unavailable; repository clarity rules applied;
  full language review pending.

## Next action

Validate final candidate, merge according to repository rules, verify exact-main
CI/E2E, then push v1.8.24 once. Verify Release, four amd64 images, versions and
moving tags. Save final audit and remove only unchanged merged batch branches.

## References

- https://github.com/itsh-neumeier/talkops/pull/117
- https://github.com/itsh-neumeier/talkops/pull/118
- docs/ai-memory/20261102-claude-voicemail-phonebook-names.md
- docs/ai-memory/20261216-claude-gigaset-dect.md
- docs/ai-memory/20261030-claude-release-1.8.23.md
- docs/adr/0050-release-architectures.md
- docs/adr/0054-gigaset-dect-systems.md
- docs/release-workflow.md
