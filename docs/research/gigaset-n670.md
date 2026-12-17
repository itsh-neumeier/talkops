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
- The behavior of `add_hs` for a handset that is already registered.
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

## Not used

These parameter names appear only in a summary of the truncated parameter
page. TalkOps does not send them: `WebUIAccounts.1.Password`,
`Provisioning.global.Period`, `FwUpdateUrl`, `FwUpdateStart` and the
syslog parameters. No document gives a provisioning parameter for the
device role.
