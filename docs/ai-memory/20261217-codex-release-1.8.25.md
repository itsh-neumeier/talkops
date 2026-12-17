# TalkOps 1.8.25 Direct Media compatibility release

## Task state

- Date: 2026-12-17, Europe/Berlin
- Tool: Codex
- Status: Release candidate preparation; not published
- Branch: codex/release-1.8.25
- Base: 27cb2e4658fc2e2fc0bd997f1b98d97023e551a4 (verified remote main, v1.8.24)
- Source PR: https://github.com/itsh-neumeier/talkops/pull/120
- Frozen source: 6ca82ddcd1e893c63b984ffbf3cf207d911991a7
- Integration PR: Pending

## User scope

The user requested the Direct Media adaptation on top of 1.8.24 so that
regular upgrades work again, then asked to continue. Publish this selected
fix as the next regular patch, 1.8.25. Do not replace the published v1.8.24
tag or images. There is no separate active release-manager assignment in
this sequential task. Development and release work use separate worktrees.

Only PR120 is selected. Claude PR91, PR93 and draft61 remain outside scope.
No ready assigned contribution is omitted. Preserve the source commit history.

## Evidence and candidate

The production database records migration 20261205000001 (door direct media)
from a local 1.8.23-dm2 image. Regular 1.8.23 and 1.8.24 do not contain it.
The exact migration SQL was recovered from the image and its SHA-384 matches
the deployed record. The original source branch was unavailable. The new
implementation follows the deployed API schema and UI contract.

Merge PR120's frozen source into the release branch without rewriting it.
Release-manager changes are limited to version metadata, changelog, current
installation examples and this task record. Keep all dependencies unchanged.
All images remain amd64 under ADR0050. No arm64 or runner variable change.

## Validation and release gates

- Source product c5dfae85e47a8d37e034dc6e61d252090a6440d5: PR CI 50051594315
  and push CI 50051548938 passed, including full Linux workspace tests,
  clippy, web/browser, Compose and image builds. Source head also contains
  a documentation-only validation record. Its current CI/E2E receipts are
  available on PR120. Do not merge a failed source candidate.
- Local: three PostgreSQL migration tests, 94 web tests, web type check,
  production build, Prettier, 13 docs tests and 75 Wiki pages/694 links passed.
- Native Windows API tests failed during existing fixture ID extraction.
  No timeout/assertion changes. Full Linux workspace tests passed instead.
- Required before tag: final integration CI/E2E, merge to current main,
  exact-main CI/E2E, unused v1.8.25 tag and matching version metadata.
- Required after tag: release workflow, GitHub release, four amd64 GHCR
  manifests with matching revision/version labels and expected moving tags.
- No real door hardware test is claimed. Verify physical audio/video and
  the station's own unlock method after deployment.
- Full STE standard unavailable; clarity review follows repository rules.
- Local candidate preflight passed: fmt, 13 documentation tests, 75 Wiki pages
  and 694 local links. There are 62 unique migration IDs. The new migration
  keeps the deployed checksum; all existing migration files are unchanged.
  Cargo.lock changes only eight workspace versions. npm changes only the
  package/root lock versions. No dependency upgrade is included.

## Production and open work

The working server stays on 1.8.23-dm2 during preparation. Its database,
stack files and custom image are backed up privately on the server.
FreeSWITCH was restarted after web recovery: both SIP profiles ran and all
eleven gateways registered. The user confirmed the connection.
Coral models are absent; this release does not install model weights.

After publication, regular updates can select 1.8.25 for all services.
The local recovery pin must be removed or overwritten by the managed stack.
Do not delete migration records or volumes to upgrade.

## References

- docs/ai-memory/20261217-codex-direct-media-upgrade.md
- docs/adr/0053-door-direct-media.md
- docs/release-workflow.md
