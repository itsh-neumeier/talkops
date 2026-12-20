# Gigaset N670 IP PRO evidence

This document records the sources of the `gigaset-n670` profile
([ADR 0054](../adr/0054-gigaset-dect-systems.md)). Research date: 2026-12-16.
The old Gigaset teamwork wiki needs a sign-in. The public pro wiki has the
same FAQ pages.

## Verified facts

These facts come from the text of the Gigaset PRO wiki pages:

| Fact | Source |
| --- | --- |
| Up to 20 handsets / SIP accounts; 8 parallel G.711/G.729 calls per base (5 with G.722) | [N670 product page](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N670/) |
| Roles: "Integrator + DECT Manager + DECT Base", "DECT Manager + DECT Base", "DECT Base" | N670 product page |
| Mini-multicell: up to 3 N670 (one all-in-one, up to 2 "base only"), 20 handsets, 8 calls, synchronization over DECT or LAN, no license | [FAQ - Mini-multicell](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Mini-multicell/) |
| Minimum firmware for mini-multicell: 2.38.0 (FAQ); the release notes list it under 2.39 | FAQ - Mini-multicell; [release notes](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/Release%20notes%20N530N610N670N770N870N870E/) |
| Upgrade to a small or medium N870 multicell needs a license for each device | FAQ - Mini-multicell |
| The base asks for `provisioning.xml` first and then for `<MAC>.xml` | [FAQ - Auto provisioning](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/) |
| Format 1.1: `<provisioning version="1.1" productID="e2">` with `<firmware>` and `<nvm>` sections; `<oper name="add_hs" value="<IPUI>">` with `hs.RegStatus=ToReg`; `SipAccount.<IPUI>.*` and `hs.<IPUI>.DECT_AC` outside `<oper>` | [MAC.xml example](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20MAC.xml%20example/) |
| `SipProvider.<0-19>.*` (transport 1 UDP, 2 TCP, 3 TLS; DTMF 2 = RFC 2833; codec IDs 0 G.711u, 8 G.711a, 9 G.722, 18 G.729) | [Parameters](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Parameters/) |
| `hs.<ipui>.RegStatus` values `ToReg`, `ToDeReg`, `NotReg`; access code 1-4 digits | Parameters |
| `SipAccount.<ipui>.VoiceMailMailbox`, `VoiceMailActive` | Parameters |
| `ConfirmedBaseStations.<mac>.name`, `bActivateCell`, `ucCluster` (1-10), `ucSyncLevel` (0-15), `bSyncLanMaster` (0/1) | Parameters |
| `Security.global.HTTPAuthUsername`, `HTTPAuthPassword` (max. 74 characters): HTTP(S) authentication, web interface System - Security | Parameters (full text read 2026-12-17) |
| `DmGlobal.0.NtpServer`, `DmGlobal.0.TimeZone`, `Provisioning.global.ProvisioningServer` | MAC.xml example |
| Current firmware: 2.71.1 (October 2026) | [Firmware page](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/Firmware%20N870%28E%29N670N610/) |

## Facts to verify on a device

- The MAC format of `<mac>` in `ConfirmedBaseStations`. TalkOps uses 12
  uppercase hexadecimal digits without separators.
- The `productID` for N670. The examples use `e2` for all models.
- The IPUI length. The examples have 10 hexadecimal digits.
- The case of the MAC in the requested file name. TalkOps accepts both.
- The firmware `<file version>` format. TalkOps reads the version from the
  file name.

## Device reports

- 2026-12-17, N670 with DHCP option 66: the base takes the URL from DHCP. A
  URL with credentials (`https://user:password@host/...`) ended with
  "Provisioning failed". No document describes credentials in the URL.
- 2026-12-17, same N670: the user reports success with the directory URL
  `https://<host>/provisioning/`. The instruction also told the user to set
  HTTP(S) authentication under System - Security. Which change solved the
  problem is not isolated. Handset registration and calls are not reported.

- 2026-12-18, N670 with an S700H PRO: the base applied the provider profile
  and registered the handset by IPUI and access code. It showed the internal
  number 11 and an empty SIP account list. The web interface had the menus
  **SIP accounts** and **Assignments**. This is the role "All in one +
  internal telephony". A test after the change of the role is open.

## Internal telephony

| Fact | Source |
| --- | --- |
| "All in one" is the standard role: one SIP account per handset. "All in one + internal telephony - dynamic IP" has separate SIP accounts and assignments | N670 system manual (German, 2024-04-15), pages 9 and 87 |
| The role change deletes the configuration. Web interface: System - Reboot and reset. Device key: pages 13 and 14 | Same manual |
| `add_trunk` with `trunk_0000` to `trunk_0007`, `assign_handsets_to_trunk`, `assign_trunks_to_handset`, internal numbers 11 to 99 | Wiki page "FAQ - Auto provisioning: Internal telephony" |
| `set_uci` with `vdm.localpbx.mode` 0 or 1 (N610, N670; firmware 2.62); the first change causes a factory reset | Wiki page "FAQ - Auto provisioning: Enable/disable internal telephony" |

| `add_trunk` contains `SipAccount.TrunkName` (at most 15 characters, or the account is not added), credentials, `ProviderId`, `VoiceMailMailbox`, `VoiceMailActive`. For an existing account the base ignores the contents; `SipAccount.trunk_0000.*` changes it. `delete_trunk` removes it | Wiki page "FAQ - Auto provisioning: Internal telephony", read on 2026-12-20 |
| `add_hs` with `hs.InternalNumber` (optional from 2.70), `hs.InternalName`, `TrunkAssignment.receive` and `.send` (from 2.70) | Wiki page "Add handset examples", read on 2026-12-20 |

Device report of 2026-12-20: in this role, the mailbox of `trunk_0000` was
empty and the handset reported incomplete voicemail settings. ADR 0060 adds
support for the role.

No document states that the base ignores `SipAccount.<IPUI>.*` in the internal
telephony role. The device report shows this behavior.

## Remote resync and system settings

Source: child pages of "FAQ - Auto provisioning", read on 2026-12-18.

| Fact | Page |
| --- | --- |
| `Event: check-sync;reboot=false` loads the file; `reboot=true` also restarts the base (firmware 2.52). The request goes to a SIP account of a handset or the provisioning account. Restart needs `SystemSettings.global.CheckSyncRebootEnabled` = 1 | Check-sync with reboot |
| `<oper name="set_sip_acc">` with `SystemSettings.global.ProviderId`, `AuthName`, `AuthPassword`, `UserName` (firmware 2.36) | SIP account for provisioning |
| `<oper name="update_dm" value="local">` with `RegStart` (UNIX time) and `RegDuration` (seconds), at the end of the file | Start DECT registration |
| For a known handset, the base ignores the contents of `add_hs`. It applies parameters outside `<oper>` | Add handset examples |
| `Provisioning.global.Period` (seconds), `WebUI.1.Language`, `Telephony.0.ToneScheme`, `Telephony.0.CT_ViaRKey`, `Telephony.0.CT_ByOnHook`, `DmGlobal.0.HSIdleDisplay` | Parameters |

Verify on a device: the parent element of `set_sip_acc` and `update_dm`
(TalkOps uses `<nvm>`, the pages do not show it), the registration of the
account `dect-<mac>`, resync, restart and the registration window.

## Phone book

| Fact | Source |
| --- | --- |
| Corporate White Pages: `XMLDir.1.ProviderName`, `ServerURL`, `EntCount`, `WhitePagesDirName`, `StartWithListWP`; `Netdir.1.Activated` | Parameters |
| Value 20 for `hs.<ipui>.IntKeyDir`, `DirectAccessDir` and `AutoLookupDir` selects the Corporate White Pages | Wiki page "FAQ - Directories number list" |
| N670 sends `command=get_list&type=pb` with `ln`, `fn`, `hm`, `mb`, `in`, `bp`, `first`, `count`, `limit`, `reqsrc` | Wiki page "FAQ - XML Phonebooks" |
| Response `<list response type total first last>` with `<entry>`; requests in ISO-8859-1; `first` or `last` page window; `limit` includes the HTTP header; error IDs | "Gigaset Phonebook Search Protocol Specification", version 1.4.02.PUB.2, 2012 |
| The client supports only HTTP Digest authentication and adds `?` to the URL; the URL has at most 74 characters | Same specification, chapter 4, for devices of 2012 |

Verify on a device: HTTPS URL in `ServerURL`, the URL length limit of the
N670, dialing of an `in` number with the prefix `**`, umlauts, list mode and
paging, caller lookup.

## Name fields and caller lookup (2026-12-19)

The [XML Phonebooks FAQ](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20XML%20Phonebooks/)
defines `fn` as first name, `ln` as surname and `cpn` as company name. TalkOps
now stores separate contact names and searches each requested field separately.
Caller lookup (`reqsrc=auto`) uses exact numbers. Stars in a feature code are
literal characters for caller lookup. Manual searches still accept wildcards.

The FreeSWITCH [channel variables reference](https://developer.signalwire.com/freeswitch/reference/channel-variables/)
defines `origination_callee_id_name` for the called leg. TalkOps sets this
fallback to "Ausgehender Anruf" for outgoing device calls when the system
language is German. Verify the connected-party display on a real handset.

## Not used

Research update of 2026-12-19: The official admin-password page now gives
the supported representation. Do not treat the old password-format gap as
current evidence. The template still does not emit that password. See the
[complete provisioning research](gigaset-full-provisioning.md) for verified
configuration paths, current coverage and the implementation proposal.

The current template does not emit the administrator password, syslog
settings or an update schedule. This is a TalkOps implementation gap, not
evidence that Gigaset cannot provision them. The section "Internal telephony"
gives the role parameter that TalkOps does not send.

## Central phone book (2026-12-20)

Source: Gigaset PRO wiki, [FAQ - Central phone-book](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Central%20phone-book./) and
[FAQ - Directories number list](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Directories%20number%20list/).

| Fact | Value |
| --- | --- |
| Activation | `Netdir.21.Activated = 1` |
| Directory number for the handset keys and lookup | 30 |
| File | `<list>` with `<entry surname name office1 office2 mobile1 mobile2 home1 home2/>` |
| Size | 2000 entries (N530: 500) or 2 MB |
| Address | Full URL in `CentralBook.0.ServerURL` |
| Download | Each day at `CentralBook.0.DownloadTime` (`HH:MM`) |
| `CentralBook.0.MaxSearchResult` | At most 99 results for one search |
| `CentralBook.0.SortBy` | `surname` or `name` |
| "Refresh now" | Firmware 2.57.0 or later |

Verify on a device: HTTPS download, list mode with more than 99 entries,
number comparison for caller lookup, names for outgoing and missed calls,
and whether a resync also downloads the phone book.
