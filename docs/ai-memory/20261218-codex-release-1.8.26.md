# TalkOps 1.8.26 integration and release

## Task state

- Task ID: 20261218-codex-release-1.8.26
- Date: 2026-12-18, Europe/Berlin
- Tool: Codex (release manager)
- Status: In progress
- Branch: codex/release-1.8.26
- Base commit: 37384449d5663074fcfa4f095e3a8d99ddfe9794
- Integration PR: https://github.com/itsh-neumeier/talkops/pull/127

## Goal and scope

Publish the ready open contributions. User selected 1.8.26 because 1.8.25 is
already published, and explicitly requires PR126. No published tag is moved.

| PR | Contributor | Frozen head | Dependency/status |
| --- | --- | --- | --- |
| 91 | Claude Code | 039284c12325292fc46ead41b9fb0a9f13f37239 | Included through PR93 with its integration fixes |
| 93 | Claude Code | 1f19fb4a3f1b449fbe5b3f77af4fa2d848817cea | Contains PR91; source CI/E2E green |
| 122 | Claude Code | fd515db4d55b2cac13b27aa2e547d3369b12449c | VPN proposal; source checks green |
| 123 | Claude Code | 2fc5fb422b96f0f68dcca3730c394a1c7f8de914 | Gigaset auth; source checks green |
| 124 | Claude Code | 85bef4b7bfe12471183808e4af6d57687fbf1695 | Depends on PR123; source checks green |
| 125 | Claude Code | d6e4539ada59f10a38fedd341974655f003b5b3e | Depends on PR122; source checks green |
| 126 | Claude Code | 53e2a84fe27433aceccdf531dbcd7ed93588bab2 | Depends on PR123/124; source checks running |

No assigned Codex feature. Draft PR61 is unfinished and remains excluded.
None of the frozen heads is in the base main. Source branches are not rewritten.

## Result and decisions

- Own new worktree under C:/Users/timo/.codex/worktrees/release-1.8.26/talkops,
  attached to this chat. Other worktrees and uncommitted changes untouched.
- Merge123,124,126,93,122,125. PR93 contains the full PR91 history and fixes its
  stale main conflicts/check failures. Final combined checks remain mandatory.
- Resolve duplicate ADR0056: keep Coral0056, assign VPN0057 and fix references.
  Preserve both records and the accepted VPN decision from the source head.
- Rename only the unreleased CUDA migration from 20261115000001 to
  20261218000001 so it follows all released migrations. SQL content unchanged.
- User requested patch version 1.8.26. Additive runtime behavior; no released
  API endpoint removal. Shared speech-service routes supersede unreleased PR91
  routes. Hardware/quality acceptance remains open and is in the release notes.
- New CUDA service is optional, amd64 only. Release workflow from PR93 publishes
  five images. No arm64 requested; do not change runner/architecture variables.
- VPN changes are proposal, accepted ADR and isolated test tools only. No
  production routing, firewall or privileged service is activated by this release.

## Checks

- Intake: clean own worktree; origin is itsh-neumeier/talkops; default main;
  merge commits allowed; no branch protection or rulesets. v1.8.25 published.
- Source PR93/122/123/124/125 checks green. PR126 checks are still running.
- Pending: combined Rust, web, Compose, images, SIPp/browser E2E; migrations,
  lock/version changes, ADR uniqueness, API/UI contracts and DE/EN strings.
- Local hardware unavailable: N670 device and GPU acceptance not claimed.
- STE review: full standard unavailable; repository clarity rules applied;
  full language review pending.

## Dependencies and open work

Gigaset device checks: generated XML hierarchy, registration, directory,
resync and calls. CUDA acceptance: German call accuracy, realtime latency,
concurrent sessions and production GPU memory. Coral real-model/TPU checks.
These limits must stay explicit. Draft PR61 remains outside the release.

## Next action

Run local preflight and final combined CI/E2E. Merge only after success, verify
exact-main CI/E2E, push one new version tag and verify all five GHCR images.

## Local preflight checkpoint

- Rust fmt passed. Docs: 13 tests, 75 Wiki pages and 698 links passed.
- Static check: 63 unique ordered migration IDs, all 62 released SQL files
  unchanged, only new ID 20261218000001. Ten workspace package versions and
  npm roots match 1.8.26; strict baseline comparison found no manager dependency
  upgrade. 2,975 DE/EN keys and placeholders match; 56 unique ADR files.
- All seven source heads are ancestors. PR93 carries PR91's history and fixes.
- npm version regenerated root metadata; restore repository tab formatting.
  Windows CRLF lint noise was corrected in the owned checkout only. No mass
  formatting or source behavior change. Full local web preflight is running.
- Product candidate 9c1aafb is superseded by this preflight metadata checkpoint.
