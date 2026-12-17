# Gigaset N670 IP PRO DECT systems

## Task state

- Task ID: 20261216-claude-gigaset-dect
- Date: 2026-12-16
- Tool: Claude Code
- Status: Completed
- Branch: claude/gigaset-dect
- Base commit: 00b968c0cb8b8d40312e52933d8c0144d1e36e34 (origin/main, TalkOps 1.8.23)
- Related commits or PR: Pending

## Goal

Add auto-provisioning for the Gigaset N670 IP PRO: handset configuration,
multicell and mini-multicell management and the selection of the DECT
manager (DM). The user approved the proposal before the implementation.

## Result

- Authored profile `gigaset-n670` (format 1.1 `<MAC>.xml`) with provider,
  handsets (IPUI, access code, register/deregister) and base-station list.
- Tables `dect_cells` and `dect_handsets`; DM change moves the phone MAC.
- API `/api/v1/phones/{id}/dect`, `/dect/cells`, `/dect/handsets/{device_id}`.
- `<MAC>.xml` also in the provisioning root for DHCP option 66.
- UI card "DECT system" on the phone page; en/de strings.
- ADR 0054, research notes, guide sections in English and German.

## Changes

- `migrations/20261216000001_dect_systems.sql`: cells, handsets, enum types.
- `crates/talkops-core/src/dect.rs`: queries and validation; `phones.rs`
  rejects base-station MACs and moves the manager cell MAC.
- `crates/talkops-provisioning/src/gigaset.rs`, `profiles/gigaset.json`,
  `templates/talkops/gigaset/provisioning.xml.jinja`, `presets/phones/gigaset.yaml`.
- `crates/talkops-provisioning/src/vendors.rs`: profile field `dect_cells`,
  `Common.dect`, Gigaset context and validation, template-check fixture.
- `crates/talkops-api/src/routes/dect.rs`, `provisioning.rs` (root file,
  DECT data in render), `phones.rs` (`dect_cells` capability).
- `web/src/lib/components/PhoneDectSystem.svelte` and phone detail page.
- Tests: `crates/talkops-provisioning/tests/gigaset.rs`,
  `crates/talkops-api/tests/gigaset.rs`, unit tests in `dect.rs`, `gigaset.rs`.

## Decisions

- ADR number 0054: 0053 is in use on the unpublished local branch
  `claude/door-direct-media`.
- The phone row is the system; the manager cell MAC equals the phone MAC,
  because only the DM fetches the file.
- No web password, provisioning interval, HTTP auth, role or firmware-update
  parameters: their names come only from a summary or are not documented.
- All Gigaset fields are managed; admin files (ADR 0052) can replace the file.
- Codec list `9,8,0` only when an account uses a codec profile.
- Resync stays manual (`resync: false`), as for other authored HTTP profiles.

## Checks

- Passed: `cargo test -p talkops-provisioning` (all tests).
- Passed: `cargo test -p talkops-api --test gigaset` (2 tests, Postgres 17).
- Passed: `cargo clippy --workspace --all-targets -- -D warnings`.
- Passed (node:22): `npm run check` (0 errors), `npm test` (94), `npm run build`,
  `prettier --check` on changed files.
- Failed locally only: `npm run lint` on the Windows checkout reports CRLF in
  238 unchanged files. CI uses LF.
- Passed (rust:1-trixie + Postgres 17): `cargo fmt --all --check`, clippy
  and `cargo test --workspace`: 591 passed, 0 failed, 1 ignored.
- Not run: device test with an N670; E2E/SIPp; browser test of the new card.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- Migration ID `20261216000001`.
- Device test: MAC format of `ConfirmedBaseStations`, `productID`, repeated
  `add_hs`, MAC case of the file name, firmware `<file version>`.
- Proposed follow-ups: LDAP phone book endpoint, N870/N610 catalog entries,
  SIP multicast paging, GRAPE redirect registration, firmware rollout.

## Next action

Release manager: review and integrate the PR. Then test on an N670.

## References

- [ADR 0054](../adr/0054-gigaset-dect-systems.md)
- [Gigaset N670 evidence](../research/gigaset-n670.md)
- [ADR 0048](../adr/0048-authored-provisioning-profiles.md)
