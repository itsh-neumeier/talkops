# Gigaset directory selection and complete provisioning research

## Task state

- Task ID: 20261219-codex-gigaset-directories-provisioning-research
- Date: 2026-12-19, Europe/Berlin
- Tool: Codex
- Status: Completed locally
- Branch: codex/phonebook-structured-names
- Base commit: a1e9ea29f5bf63cbb9073101bc2fc1c2f7b0a84d
- Related commits or PR: Local branch only; no PR or deployment

## Goal

Separate internal TalkOps destinations from shared contacts on Gigaset.
Research the most complete supported provisioning solution.

## Result

The directory chooser has Internal and Contacts (German: Intern, Kontakte).
INT opens internal destinations. Caller lookup searches both data sets.
The complete provisioning research records official sources, current code
coverage and a staged implementation proposal. The wider provisioning
proposal is not implemented by this task.

## Changes

- Gigaset template/context: two XML white-page providers, separate URLs,
  directory chooser on long directory-key press, internal list on INT.
- API provisioning: `/i` and `/c` scopes, legacy combined URL, shared
  automatic lookup and unchanged section filtering and system admission.
- Rendering and API tests cover separation, cross-directory caller lookup,
  hidden sections, literal voicemail codes and the legacy URL.
- DE/EN DECT hints and user guides explain the new key assignments and the
  initial resync. Both XML provider slots are managed by TalkOps.
- `docs/research/gigaset-full-provisioning.md`: base and handset paths,
  documented limits, supported functions, code gaps, proposed delivery order
  and acceptance evidence. It links the official documentation.
- `docs/research/gigaset-current-provisioning.json`: 61 unique parameter
  names from the current template and three operation names. This is a
  template inventory, not the full vendor parameter catalog.
- `docs/research/gigaset-n670.md`: correct the old statement that the admin
  password representation is unknown. The template still does not emit it.

## Decisions

- Use public XML white pages (40) for internal destinations and corporate
  XML white pages (20) for contacts. Public is a Gigaset slot name only.
  Both URLs retain the existing per-system key.
- `DirectAccessDir = 3` opens the directory chooser; `IntKeyDir = 40` opens
  internal destinations; `AutoLookupDir = 20` performs combined lookup.
- Preserve the old directory URL for bases that have not yet resynced.
- Full provisioning needs separate handset XML, model/firmware capability
  data, typed settings, scheduler support and asset lifecycles. Do not equate
  the existing MAC file with complete handset configuration.
- No changes to passwords, network settings, firmware or device roles on
  real hardware. No claim that every Gigaset web setting is provisionable.

## Checks

- Passed: `cargo +1.99.1-x86_64-pc-windows-msvc test -p talkops-provisioning
  --lib --test gigaset --locked`: 26 library and 4 rendering tests.
- Passed: `cargo +1.99.1-x86_64-pc-windows-msvc test -j 1 -p talkops-api
  --test gigaset --locked`: 3 integration tests with private PostgreSQL 17.
- Passed: Clippy for provisioning and API, all targets, with `-D warnings`.
- Passed: Rust formatting, web check (0 errors, 0 warnings), changed-string
  Prettier check, 13 documentation tests and Wiki check (75 pages, 700 links).
- Failed then resolved: Parallel MSVC linking hit PDB error LNK1318 while
  the system drive was short of space. Moved four task-generated PDB files
  to `A:/aislop/codex/talkops/gigaset-build-archive/`, then reran with one job.
  User source files and other task caches were not removed.
- Not run: N670/handset device acceptance, full workspace tests, SIPp and
  live deployment. This change has no database migration.
- STE review: Full standard unavailable; full review pending. Repository
  documentation clarity rules applied.

## Dependencies and open work

The branch includes the earlier structured-name commit. A release must
include migration `20261219000001_contact_names.sql` from that commit.
Device checks must verify long-press selection, INT, both caller lookup data
sets and label language after a resync. Provisioning stages 2-5 remain a
proposal in the research document.

## Next action

Review the two local task commits for a release. Use the research document
to implement the wider provisioning feature in explicit stages.

## References

- [Structured names task](20261219-codex-phonebook-structured-names.md)
- [Complete provisioning research](../research/gigaset-full-provisioning.md)
- [Original Gigaset decision](../adr/0054-gigaset-dect-systems.md)
