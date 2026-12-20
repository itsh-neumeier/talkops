# Gigaset full provisioning implementation

## Task state

- Date: 2026-12-19
- Tool: Codex
- Status: Published for code review; hardware acceptance remains open
- Branch: codex/phonebook-structured-names
- Base commit: f81833b6ce1c397f030b513fefcf7299c8b7a451
- Related PR: [#130](https://github.com/itsh-neumeier/talkops/pull/130).
- Branch pushed on 2026-12-20 at the user's request. No deployment or merge.

## Goal and result

Implement the approved Gigaset expansion plan, including handset settings.
Additional user reports: incoming calls hide the number; the envelope key only
shows calls and cannot play voicemail. These reports remain part of this task.

Added the policy catalog, sealed desired settings/assets, redacted previews,
scoped handset delivery, GET/HEAD/ranges, tenant/model/individual policy,
schedules, SUOTA package assignments, explicit network/certificate maintenance,
web credential handling and a German/English UI on the phone detail page.
Migration: 20261219000002_gigaset_policies.sql. ADR: 0058.

Incoming SIP display names now include an available public caller number.
Call records keep the original separate fields. Automatic Gigaset lookup
includes the matched number in its display; manual first/last-name fields are
unchanged. Empty anonymous auto-lookup requests return no arbitrary contact.
The base template now explicitly enables hs.<ipui>.ShowMissedNetAM in addition
to the existing *97 mailbox, VoiceMailActive and MWI subscription parameters.

## Decisions and limits

- Generated SIP identities, credentials, IPUI and directory URLs stay managed.
- Full native resource token; no reuse of the short phonebook key.
- Desired and downloaded revisions are separate. A GET is not device acknowledgement.
- No factory reset or automatic role change. No new SIP TLS listener or service servers.
- New service TLS profiles require files already under /custom/ on the base.
  The documented default client-certificate URL installation is implemented.
- Firmware model/version metadata is operator supplied, not signature verification.
- No device or live deployment was accessed.
- The envelope key is a message-list selector by Gigaset design. Direct playback
  uses long-1 or *97. A user question asks for the actual handset model and
  whether long-1 reaches voicemail; no answer had arrived at this checkpoint.

## Checks

- Passed: `cargo +1.99.1-x86_64-pc-windows-msvc test` for the relevant libraries
  and integration targets: API lib 120, FreeSWITCH 26, Gigaset API 5, core lib
  135, Gigaset core 2, provisioning lib 31 and Gigaset rendering 4 (323 tests).
  The final provisioning rerun corrected an old auto-lookup name expectation
  after the intentional number suffix change. No failing checks remain.
- Passed: clippy for core, API and provisioning with `--all-targets --locked
  -j 1 -- -D warnings`; final provisioning check after the test correction.
- Passed: `cargo fmt --all -- --check`.
- Passed: web check (0 errors/warnings), lint, 94 tests and production build.
- Passed: documentation tests 13; Wiki check 75 pages / 700 links.
- Not run: real base/handset acceptance, live SIP capture or Linux Docker/SIPp
  stack. No deployment or device resync occurred.
- Full STE standard unavailable; language review pending.

## Environment

Use C:/Users/timo/.codex/worktrees/phonebook-structured-names/talkops.
Do not edit the stale A: checkout. Private Postgres port 55445; data directory
C:/Users/timo/.codex/tmp/phonebook-names-pg. Use MSVC toolchain 1.99.1 and
CARGO_TARGET_DIR=C:/Users/timo/.codex/tmp/phonebook-names-target, CARGO_INCREMENTAL=0,
DATABASE_URL=postgres://postgres@127.0.0.1:55445/postgres, jobs=1.
Final test log: C:/Users/timo/.codex/tmp/gigaset-complete-tests.log.
Windows CRLF normalization fixed checkout-only web lint failures; no unrelated
web contents were staged. The prior incremental build cache was moved to
A:/aislop/codex/talkops/gigaset-build-archive/incremental-full-provisioning.

## Dependencies and next action

Upgrade from this branch, run migration 20261219000002 and resync one base.
Test incoming known/unknown caller numbers, the envelope selector, long-1,
*97 playback, a new voicemail notification, handset schedules and SUOTA on
representative hardware. Keep new TLS service-profile files under /custom/
on the base. The role and hardware validation status remain unchanged.

The UI includes the manager of a single-cell system and stored target IDs,
so operators can remove policies after an IPUI or cell assignment changes.
The task-owned private PostgreSQL server was stopped after verification.


## PR publication

PR #130 targets main and includes the structured-name, directory and full
Gigaset implementation commits. The implementation head is
`e5f14a346efb5e868ddc71ddde7dddb657030bd7`. The verified target at publication
is `e7a95c26b272e408a08eaced258dc4cf913c7542`. This handoff update changes
documentation only. GitHub CI results are separate from the local checks above.
Review, integration, release and hardware acceptance remain with the next task.
