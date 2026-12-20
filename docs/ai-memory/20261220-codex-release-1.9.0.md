# TalkOps 1.9.0 integration and release

## Task state

- Task ID: 20261220-codex-release-1.9.0
- Date: 2026-12-20, Europe/Berlin
- Tool: Codex (release manager)
- Status: In progress
- Branch: codex/release-1.9.0
- Base commit: e7a95c26b272e408a08eaced258dc4cf913c7542
- Integration PR: Pending

## Goal and scope

Publish the latest ready development. User explicitly added PR130 and then
resumed publication after a pause. Include both tools' ready contributions.

| PR | Contributor | Source branch | Frozen head |
| --- | --- | --- | --- |
| 129 | Claude Code | claude/ecstatic-tesla-a74c81 | 8606d1574ee567ef3b6ee4d0d09e8c1b2f4c62ff |
| 130 | Codex | codex/phonebook-structured-names | e73e80b4c9a61c25ff9bb894957d4f12b2505ddc |

Both source CI/E2E sets are green. Neither head is in base main. No dependency
between them. Draft PR61 is unfinished and excluded. PR128 is closed without
merge and is not release scope. No other contribution is promised or omitted.

## Result and decisions

- Fresh owned worktree C:/Users/timo/.codex/worktrees/release-1.9.0/talkops.
  Attachment failed at the chat's identity limit. Preserve other worktrees.
- Merge129 then130 without conflicts or source rewriting. No own code fix.
- Choose minor 1.9.0 under SemVer: PR130 adds Gigaset policies and structured
  contact names while preserving legacy input. Earlier local 1.8.27 metadata
  was provisional. That unpublished worktree remains preserved and superseded.
- Two new ordered migrations: 20261219000001 and 20261219000002. Prior SQL files
  must remain unchanged. Back up first; review heuristic name separation.
- RTP timer affects unbridged trunks: 300s without inbound RTP now causes
  MEDIA_TIMEOUT. Bridge timing and internal profile remain unchanged.
- Gigaset policies/assets are encrypted at rest; previews redact secrets;
  downloads require tenant/system/IPUI/asset ownership. Device acceptance
  remains pending. No automatic resync, factory reset or role change by release.
- Five amd64 release images. No arm64 requested; no runner/architecture variable
  change. Optional GPU/Coral acceptance limits from 1.8.26 remain in force.
- Existing live-update task remains separate, paused before deployment. No
  live server update is claimed here; do not submit its stale browser drafts.

## Checks

- Intake: clean new checkout, verified remote main/default, merge method,
  source heads and releases. Latest stable 1.8.26; next version tag unused.
- Source129 checks: 20 success, 2 conditional trial skips. Source130: 22 success,
  2 conditional skips. Combined candidate checks remain mandatory.
- Pending: local fmt/web/docs/static, combined Rust/Postgres/LDAP, Compose,
  images and SIPp/browser E2E; exact-main CI/E2E before tag publication.
- Not run: real provider or Gigaset device acceptance (no hardware available).
- STE standard unavailable; repository clarity rules applied, full review pending.

## Next action

Run local preflight and combined CI/E2E. Merge only after all required checks
pass, verify exact-main CI/E2E, publish one new tag and verify all five GHCR
images and moving tags. Preserve draft61 and unrelated work.

## References

- docs/ai-memory/20261218-claude-trunk-rtp-timer.md
- docs/ai-memory/20261219-codex-phonebook-structured-names.md
- docs/ai-memory/20261219-codex-gigaset-directories-provisioning-research.md
- docs/ai-memory/20261219-codex-gigaset-full-provisioning.md
- docs/adr/0058-gigaset-policy-and-handset-provisioning.md
