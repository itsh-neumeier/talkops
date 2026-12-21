# Maintenance audit report

- Date: 2026-12-21
- Branch: `claude/maintenance-audit`
- Base: `main` at `18ea71e85b44fa3b7a2134a967cfb1f9a95334f5` (TalkOps 1.9.2)
- Test data: synthetic accounts, phones and recordings in local containers only

## Scope and limits

The audit reviewed the code and ran the automated tests. It also ran a local
server without FreeSWITCH, and a separate FreeSWITCH call test for the audio.
No real phone, DECT base, trunk or door station was used. A person did not listen
to the announcements on a phone. **The clarity on a phone is not confirmed.**

## Matrix

| Module | Check | Status | Finding or evidence |
|---|---|---|---|
| Voice box announcements | Speech recognition of sentences, before and after | Passed, proxy only | See "Voice box" |
| Voice box announcements | A person listens on a phone | Not run | No phone available |
| Voice box login | PIN attempts over many calls | Failed, corrected | No limit over calls. `login_with_pin_and_record_greeting` |
| Voice box storage | Full disk during recording | Not run | Code review only, see O6 |
| Template editor | Templates of 31 manufacturers | Failed, corrected | Only `mac.cfg` and `common.cfg` could be selected |
| Template editor | Edit, preview, save, compare, activate, import, export, copy, delete | Passed | Browser test with W60B and Gigaset N670 |
| Template editor | Secrets in the preview | Passed | Only `REDACTED` in the output |
| DECT | W60B and N670 PRO rendering | Passed, no hardware | Local rendering and browser test |
| DECT | W53H, W70B, W80B hardware; W90 and N870 | Not run | No hardware. The catalog has no W90 or N870 model |
| UI | 29 page addresses in 9 viewports | Passed | No horizontal overflow, unnamed control, duplicate ID or page error |
| UI | Keyboard focus in dialogs | Failed, corrected | The focus stayed on the page behind the dialog |
| UI | Sort buttons | Failed, corrected | Height was 20 px. WCAG 2.2 AA gives 24 px |
| Permissions | User without permissions, GET operations | Passed | 96 of 135 operations return 403. The others return own or shared data |
| Permissions | User without permissions, objects of other users | Passed | Extension, device list and mailbox operations return 403 |
| Logs | Credentials in HTTP trace data | Failed, corrected | Query strings and the Cisco directory token were visible |
| Dependencies | `cargo audit` | Failed, partly corrected | 45 advisories before, 20 after. See "Security" |
| Dependencies | `npm audit --omit=dev` | Passed | 0 vulnerabilities |
| Backup | Backup and isolated restore | Passed | `backup_and_restore` with PostgreSQL 17 tools |
| Compose | All files of the CI job | Passed | `docker compose config -q` |
| SIP | Full stack test with SIPp | Not run locally | The E2E workflow is the check |
| Images | Build and smoke test | Not run locally | The CI workflow is the check |

## Voice box

The old announcement joined single audio files. The number had silent gaps of
approximately 350 to 500 ms. The loudness of the files differed by 4.6 dB.

A first idea was a plain sentence without pauses. The measurement refuted it:
the voice reduced the number. The final version is one sentence with a comma on
each side of the number.

Speech recognition (whisper.cpp, base model) was the measuring tool. The table
shows how many announcements had the correct number.

| Test | Old | New |
|---|---|---|
| A-law with noise (12 dB) | 19 of 112 | 37 of 112 |
| A-law without noise | 106 of 112 | 109 of 112 |
| SIP call between two FreeSWITCH instances (A-law, µ-law, G.722, Opus) | 76 of 80 | 79 of 80 |

- The mean duration decreased from 3.7 s to 3.1 s.
- The recognition tool sometimes read "121" as "120".
- "Nachricht 2 von 4" did not change. The difference was too small (15 to 10 of
  60 with noise, 54 to 53 of 60 without noise).
- An automated test examines all counts from 2 to 999.

## Provisioning

- The editor shows all files of a template.
- An error message names the file and the line. A button moves to the line.
- The preview renders a draft for a phone and does not save it.
- TalkOps asks before it discards unsaved changes.
- A template that a phone uses cannot be deleted.

## User interface

The browser checks used widths from 375 to 3840 px in light and dark mode. The
683 × 384 px viewport represents 200 % zoom. All 26 browser scripts of the CI
job passed. `motion.mjs` includes reduced motion. A screen reader was not used.

## Security

Compatible updates corrected 25 advisories, for example in `lettre`, `rustls`,
`serde_json` and `url`. `rustls` stays at 0.23.47, because later versions mark the
crypto provider function that TalkOps uses as deprecated.

These advisories remain:

| Package | Use in TalkOps | Next step |
|---|---|---|
| `zip` 2.6.1 and 8.6.0 (14) | Build tool of the Coral and CUDA services. Not part of the running server | Wait for the parent packages |
| `time` 0.3.45, `ctutils` 0.4.2 | The fixed `time` needs a newer Rust version than 1.85 | Decision D2 |
| `rsa` 0.9.10 | Sign-in tokens (OIDC). TalkOps only verifies signatures with public keys | No fixed compatible version |
| `curve25519-dalek`, `crypto-bigint` | Backup encryption and sign-in tokens | Update with the parent packages |
| `libsqlite3-sys` | In the lock file only. No target compiles it | None |

Reviewed without a finding: session cookies, CSRF protection, login limit,
provisioning login limit, response headers, setup token and password hashes.

## Checks

| Command | Result |
|---|---|
| `cargo fmt --all --check` | Passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `cargo test --workspace --locked` with LDAP and PostgreSQL 17 | Passed: 658, ignored: 3 (real speech models) |
| `tests/provisioning/tftp.py` | Passed: 7 |
| Python tests: fax, Coral | Passed: 10 and 18. Coral skipped 7 |
| `npm run lint`, `check`, `test`, `build` | Passed: 97 unit tests |
| Browser scripts and setup recovery script | Passed: 26 and 1 |

`npm run lint` fails in a Windows checkout with CRLF line ends. It passes with
the LF line ends that Git stores.

## Response times

Local debug build with an almost empty database, 30 requests for each address.
`/phone-models` had a median of 214 ms. The other five lists had 4 to 8 ms. These
values do not show the performance of a release build with real data.

## Open findings

- O1 (P2): No real phone confirmed the announcements. A person must listen to them.
- O2 (P3): The content security policy has only `frame-ancestors`. See D1.
- O3 (P3): The template editor has no syntax colors, variable list or completion. See D3.
- O4 (P3): The recording and transcript texts can contain personal data. The legal
  basis for recording is an open question for the operator.
- O5 (P4): `/phone-models` recalculates its answer for each request.
- O6 (P3): If a recording has no audio, TalkOps discards it without a log entry. A
  full disk can cause this.

## Decisions for the owner

| ID | Decision | Benefit | Effort | Risk |
|---|---|---|---|---|
| D1 | Add a strict `script-src` policy | Less effect of a script injection | Medium | Can block the web app; needs hashes from the build |
| D2 | Increase the minimum Rust version to 1.88 | Fixed `time` package | Small | Local toolchains need an update |
| D3 | Add an editor package, for example CodeMirror | Syntax colors, completion | Medium | New web dependency |
| D4 | Add W90 and N870 profiles | More DECT systems | Large | Needs hardware |
| D5 | Add a permission for opening doors | Now every signed-in user can open a door, as documented | Medium | Changes the rights of existing users |

## Releasability

The local checks found no blocker. The release decision belongs to the release
manager. Do the listening test (O1) before the release or directly after it.
