# Complete Gigaset provisioning: evidence and implementation plan

Research date: 2026-12-19. Code baseline: `a1e9ea2`, with the directory
separation from the current task. Target: TalkOps with an N670 IP PRO and
supported Gigaset PRO handsets. This document proposes further development.
Only the directory separation is implemented by this task.

## Implementation update

The follow-up implementation adds the base and handset policy interface,
settings and SUOTA schedules, sealed assets, protected delivery, previews,
download observations and explicitly armed network/certificate maintenance.
See [ADR 0058](../adr/0058-gigaset-policy-and-handset-provisioning.md) and the
[operator instructions](../en/manufacturer-provisioning.md#configure-base-and-handset-policies).
The sections below retain the original research baseline. Hardware acceptance,
service prerequisites and the documented local-file prerequisite for new
service TLS profiles remain separate from software implementation.

## Result

A complete TalkOps solution needs two configuration paths: the DECT system
and the handset. The current base file does not configure the handset's
language, display, volume or keys. Base registration is not handset
configuration. Gigaset documents a separate handset file and base-side
schedules. [Mobile device provisioning][M] and [handset parameters][H].

"Complete" must mean all documented functions applicable to the selected
model, firmware and role. It cannot mean every web-interface option on
every Gigaset product. The common parameter table explicitly excludes some
settings. The project currently has one N670 profile; it does not have
equivalent N610, N770, N870 or desk-phone profiles. [System parameters][P].

## Existing implementation

The following status comes from the repository, not a hardware test.

| Component | Current TalkOps implementation | Work still needed |
| --- | --- | --- |
| Base file | Authenticated MAC XML, format 1.1, product `e2` | Firmware-specific capability rules |
| SIP | Provider 0, accounts from assigned devices, credentials, MWI, DTMF | Expose transport, media and provider options |
| Media | Audio profiles; UDP with SIPS and SRTP disabled in the template | Connect supported secure transports to PBX configuration |
| DECT | Cells, manager, IPUI, access code, registration and removal | More radio and handset policies |
| Resync | Base SIP account and check-sync, restart, request history | Read back applied state and errors |
| System | NTP, time zone, web language, tones, idle name, transfers | Typed settings instead of fixed template values |
| Directories | Separate internal/contact lists, scoped contacts, shared caller lookup | Optional additional provider types |
| Base firmware | Version read from uploaded filename and emitted in XML | Controlled update schedule and rollback procedure |
| Handset XML | Not generated | Model-aware files, settings and download endpoints |
| Handset update | Not managed | SUOTA packages, schedules and per-handset assignment |
| Admin password | Not emitted | Documented format is now known; add lifecycle and preview redaction |
| Certificates | No generated custom steps | Asset delivery, TLS profiles and assignment |
| Advanced editor | All generated Gigaset fields are marked managed | A real Gigaset parameter catalog |
| Custom files | Generic administrator-authored provisioning files exist | They replace files; they are not a synchronized typed settings model |

Code references:

- `crates/talkops-provisioning/templates/talkops/gigaset/provisioning.xml.jinja`
- `crates/talkops-provisioning/src/gigaset.rs`
- `crates/talkops-provisioning/src/parameters.rs`, especially `authored_managed`
- `crates/talkops-api/src/routes/provisioning.rs`
- `crates/talkops-api/src/routes/provisioning_files.rs`
- [Current template parameter inventory](gigaset-current-provisioning.json)

## Verified configuration paths

### DECT system

Gigaset supports a single MAC file and a multi-file flow. The latter can
include firmware, configuration and custom assets. Keep the existing MAC
file for normal TalkOps settings; add custom sections when required.
Do not replace dynamic account generation with a static vendor example.
[Provisioning flow][F] and [MAC file example][O].

The system catalog must cover these groups. These are configuration
families, not a claim that TalkOps already supports them all:

| Group | Catalog examples |
| --- | --- |
| Providers | Transport, registration, failover, keepalive, DTMF, codec order |
| Media | SIPS, SRTP, packet time, hold and transfer behavior |
| Caller identity | `CLIPSource`, history headers, lookup precedence |
| Handsets | Account assignment, mailbox, pickup, call waiting, call lists, LEDs |
| DECT | Cell activation, cluster, synchronization, transmit power |
| Dialing | Emergency numbers, access prefix, area codes |
| Services | LDAP, XML, central directory, XSI, XHTML, CSTA |
| Operation | NTP, web users, SSH, syslog, QoS, SIP timers |

The common [system parameter catalog][P] documents these groups. Device
name, IP version selection and SNMP manager settings are listed as
unavailable through that provisioning interface. Do not invent parameters.

### Network

Network provisioning uses `set_uci`, including `network.lan.proto`,
`network.lan.ipaddr`, `network.lan.netmask`, `network.lan.gateway`,
`network.lan.dns`, `network.lan.ifname`, `network.vlan.vid` and
`network.vlan.prio`. The source limits this procedure to integrator roles,
including the all-in-one role. This is separate from ordinary NVM parameters.
[Network settings][N].

Proposal: treat address or VLAN changes as a planned maintenance operation.
Keep the previous configuration, a reachable provisioning address and an
operator recovery procedure. Do not replay a network change on each resync.

### Administrator credentials

The official page documents `WebUIAccounts.1.Password`: plaintext or a
lowercase SHA-1 representation, with a minimum password length of eight
characters. This corrects the older research note that the encoding was
unknown. It does not mean password rotation is implemented. [Admin password][A].

Proposal: use the documented representation for device interoperability.
Keep the source credential in TalkOps secret storage. Hide credentials and
their representations from previews, audit entries, clone operations and
ordinary reads. Test web access and subsequent provisioning before changing
credentials on other bases. Do not change the SSH password as a side effect.

### Certificates

Firmware 2.70 adds service-specific TLS profiles. Gigaset documents
`add_security_profile`, `delete_security_profile` and
`assign_security_profile` in a `custom` section. Certificates can be assigned
to services such as SIP, provisioning and XML. [Client certificate profiles][S].

Proposal: manage certificate and key assets separately. Validate references
and ownership. Install a replacement before changing service assignments.
Do not enable "accept all certificates" to make a deployment work.

### Handset configuration

The handset format uses version 1.0 and product `Gsdecthx`. It is not the
base's version 1.1/product `e2`. Nested profiles can reference another file
and substitute `%IPUI`. This permits a shared model profile followed by a
handset-specific profile. [Nested profiles][I].

The [handset catalog][H] includes language, audio, ringtone, display,
key illumination, keypad lock and menu policies. Examples include
`languages_value`, `handset_earpiece_vol_value`, `handset_speaker_vol_value`,
`internal_calls_ringer_volume`, `vibration_active` and
`auto_keypadlock_active`. German uses language value `0`; English uses `1`.
Do not confuse this with the base's `WebUI.1.Language`.

Proposal: add a handset model and firmware to the existing IPUI assignment.
Show fields supported by that model. Keep a setting's visibility separate
from its value. Provide media assets only where the corresponding handset
format is verified. An undocumented parameter stays unavailable.

### Handset schedules and delivery

The base-side handset provisioning feature starts with firmware 2.68.
It supports two schedules and external files with `%IPUI`. Relevant names
are `HsProvisioning.<1-2>.*` and `hs.<ipui>.HsProvisioningId`. The usual file
cache is one hour. Gigaset gives battery prerequisites of 20% outside the
charger and 5% in the charger. A file hosted directly on the base must be
uploaded through its web interface; the base provisioning file cannot embed
that upload. [Mobile device provisioning][M].

Proposal: host handset files on TalkOps, with stable version identifiers.
Return a file only for a handset assigned to the requesting system. Use
authenticated URLs compatible with the actual base download client. Prove
that credentials are sent for nested files and media; do not assume that
the SIP credentials are used for HTTP. A MAC or IPUI alone is not admission.

### Handset firmware

SUOTA is distinct from handset settings delivery. The official page describes
two update windows, package URLs and `hs.<ipui>.SuotaWindow` assignments.
Examples use `SuotaPackage.1.Url` and `SuotaWindow.1.*`. The firmware client
uses partial HTTP downloads. It has different battery thresholds from
settings provisioning. [SUOTA push][W].

Proposal: extend asset delivery to the verified range requests, content
lengths and media types. Track a package's model and version. Keep updates
separate from ordinary registration changes. A successful configuration
download is not proof of a successful firmware installation.

### Other services and device roles

LDAP and other online services require more than configuration fields:
their corresponding server must exist. The existing TalkOps XML directory
does not provide an LDAP, XSI or CSTA server. Keep service availability and
provisioning capability separate. [LDAP configuration][L].

Alarm, messaging and location need a separate application-server integration
and compatible handsets. A documented MQTT or AML setting does not implement
these services in TalkOps. [AML installation][B].

The all-in-one role remains the project baseline in [ADR 0054](../adr/0054-gigaset-dect-systems.md).
Keep role changes, factory resets and bulk handset deletion outside normal
resync. Any implementation that changes the accepted role policy needs a
new ADR. Remote backup, licensing and export operations need their own
verified procedure; this research does not establish a complete parameter
mapping for them.

## Directory separation implemented in this task

[ADR 0059](../adr/0059-gigaset-central-phone-book.md) replaced these
assignments with the central phone book on 2026-12-20.

Gigaset documents two XML provider slots and directory selection by number.
TalkOps uses the white-page protocol in each slot:

| Handset action | Setting | TalkOps behavior |
| --- | --- | --- |
| Directory key | `DirectAccessDir = 3` | Open available directories |
| INT key | `IntKeyDir = 40` | Open Intern/Internal |
| Caller lookup | `AutoLookupDir = 20` | Search both data sets |
| Internal list | `XMLDir.0`, `Netdir.4` | Extensions and voicemail codes |
| Contact list | `XMLDir.1`, `Netdir.1` | Global and assigned-section contacts |

The endpoints end in `/i` and `/c`. The old URL remains combined. Automatic
requests search both sets, while manual requests use the selected scope.
Both slots use the same authenticated per-system data boundary. "Public"
is Gigaset's slot name, not public access to the data. A resync installs the
new assignments. Device validation remains open. [XML directories][D] and
[directory numbers][K].

## Proposed TalkOps implementation

1. Add a versioned Gigaset catalog. Each record needs a parameter ID, object
   scope, type, range or enumeration, secret flag, minimum firmware, model
   applicability, source URL and tested status.
2. Keep identities generated from TalkOps records: SIP users, passwords,
   IPUI assignments, directory URLs and device keys. Do not expose conflicting
   copies of these values in an advanced editor.
3. Compose policy in an explicit order: model defaults, tenant policy,
   DECT-system overrides and handset overrides. An absent value means "do not
   manage". An explicit reset must be distinct from an absent value.
4. Generate the base file, handset files, firmware references and custom
   assets from one resolved configuration. Extend the existing preview to
   all generated artifacts and keep secrets redacted.
5. Add separate apply operations for normal settings, credential rotation,
   network changes, firmware updates and reset operations. Do not turn a
   one-time operation into a permanent XML instruction.
6. Persist the desired revision and the last observed download separately.
   Mark settings as applied only when device evidence supports that result.
   Retain request history for failed downloads and authentication challenges.
7. Keep administrator-authored files as an explicit escape hatch. Validate
   file names, XML, size and object ownership. A replacement must explain
   which generated artifact and future dynamic updates it overrides.

The parameter catalog must not come only from the sample output of the
current template. Such an extraction cannot discover the omitted Gigaset
settings. The JSON inventory supplied here is a coverage baseline, not a
complete vendor catalog.

## Delivery order

| Stage | Concrete result |
| --- | --- |
| 1 | This task: two selectable directories and regression tests |
| 2 | Typed base/provider/handset policy catalog, administrator password rotation, caller-display options |
| 3 | Handset model selection, XML files, German language, tones, volume and key settings |
| 4 | Scheduled handset configuration and SUOTA package lifecycle |
| 5 | Certificates, network changes, diagnostics and separately verified maintenance operations |

Each stage needs schema/API/UI work where applicable and must preserve
existing generated accounts. The table is a development proposal, not a
statement that stages 2-5 are already complete.

## Acceptance evidence

- Capture the real base model, role, firmware, handset model and firmware.
- Test German and English labels, list paging and both directory keys.
- Test automatic lookup across both data sets and assigned sections only.
- Test base and handset XML escaping, unsupported fields and secret redaction.
- Test wrong credentials, wrong system/IPUI ownership and unknown assets.
- Test first registration, later resync, offline return and unchanged versions.
- Test nested downloads, cache behavior, interrupted delivery and low battery.
- Test firmware partial downloads, package mismatch and interrupted updates.
- Test settings on one real handset before applying a larger deployment.
- Check a successful web login after password rotation and a complete resync
  after network or certificate changes.

The [release notes][R] list 2.71.1 in October 2026 and describe changes to
handset management and password handling. Verify the installed versions;
do not infer them from the TalkOps profile. No device or live deployment
was accessed for this research. The full STE standard was unavailable;
the language review is pending.

## Sources

[P]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Parameters/
[F]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/
[O]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20MAC.xml%20example/
[N]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Network%20Settings/
[A]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Admin%20password/
[S]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Client%20certificates/FAQ%20-%20Client%20certificate%20per%20service/
[M]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Mobile%20devices%20-%20Provisioning/
[H]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/SL800H%20PRO/FAQ%20SL800H%20%20S700H%20%20R700H/FAQ%20SL850H%20%20SL800H%20%20S700H%20%20R700H%20-%20Auto%20provisioning/FAQ%20SL850H%20%20SL800H%20%20S700H%20%20R700H%20-%20Auto%20provisioning%3A%20Parameter%20list/
[I]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/SL800H%20PRO/FAQ%20SL800H%20%20S700H%20%20R700H/FAQ%20SL850H%20%20SL800H%20%20S700H%20%20R700H%20-%20Auto%20provisioning/FAQ%20SL850H%20%20SL800H%20%20S700H%20%20R700H%20-%20Auto%20provisioning%3A%20Nested%20profiles/
[W]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20SUOTA/FAQ%20-%20SUOTA%20Push/
[D]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20XML%20Phonebooks/
[K]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Directories%20number%20list/
[L]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Online%20Directories%20Corporate%20%28LDAP%29/
[B]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Alarm%2C%20Messaging%20and%20Location/FAQ%20-%20AML%3A%20Installation%20procedure/
[R]: https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/Release%20notes%20N530N610N670N770N870N870E/
