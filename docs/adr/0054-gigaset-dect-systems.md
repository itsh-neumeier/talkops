# 0054 - Gigaset DECT systems, cells and IPUI handsets

- Status: Accepted
- Date: 2026-12-16
- Extends: [0038](0038-vendor-provisioning-profiles.md) and
  [0048](0048-authored-provisioning-profiles.md)

## Context

The Gigaset N670 IP PRO is a DECT base with up to 20 handsets. Up to three
N670 bases can operate as one mini-multicell system. One base has the role
"Integrator + DECT manager + base" (DECT manager, DM). The other bases have
the role "DECT base only". The DM fetches one provisioning file for the
system. The FusionPBX library has no Gigaset template.

A Gigaset base registers a handset by its IPUI and an access code. The SIP
account parameters use the IPUI as their index. The TalkOps device model
uses an account index only. TalkOps has no data for base stations.

## Decision

- Add the independently authored profile `gigaset-n670` (ADR 0048). It
  declares one XML artifact `{$mac}.xml` in provisioning format 1.1. The
  profile field `dect_cells` gives the cell limit (3 for N670).
- Serve the file in the authenticated device directory and as `<MAC>.xml` in
  the provisioning root, in upper or lower case. A base that has the TalkOps
  root as provisioning URL finds its file. `provisioning.xml` stays absent,
  so the base uses `<MAC>.xml`.
- Store base stations in `dect_cells`. A phone row is the system. Exactly one
  cell has the role `manager`; its MAC is the MAC of the phone. A change of the
  DM moves the phone MAC in one transaction. A phone edit moves the MAC of the
  manager cell. A base-station MAC cannot be the MAC of another phone.
- Store handset data in `dect_handsets`, one row for each device: IPUI,
  encrypted access code and a registration request (`register` or
  `deregister`). A missing access code becomes a random 4-digit code.
- Render the provider profile 0, one `add_hs` operation and SIP account per
  handset with an enabled account, `ToDeReg` for a removal request and the
  base list (`ConfirmedBaseStations.<MAC>.*`) when the system has more than
  one cell. Escape all values. Keep all fields managed: the parameter editor
  shows no Gigaset overrides. Admin files (ADR 0052) can replace the file.
- Do not change device roles, web passwords or licenses. A role change resets
  the base to its factory settings. The UI gives the manual steps.

## Addition of 2026-12-17: phone book

[ADR 0059](0059-gigaset-central-phone-book.md) supersedes this section.

The base reads the TalkOps phone book as corporate XML directory
(`XMLDir.1.*`, Gigaset Phonebook Search protocol). The protocol document
allows only HTTP Digest authentication. TalkOps has only Basic
authentication for provisioning. Thus the directory URL
`/provisioning/pb/<mac>/<key>` carries a key for each phone, as for the Cisco
directory. The key comes from the provisioning password. An LDAP server was
not selected: it is an additional service with its own access control.

## Addition of 2026-12-18: internal telephony

Superseded by [0060](0060-gigaset-internal-telephony.md).

TalkOps supports only the standard role "All in one". In the role "All in one
+ internal telephony", a base has up to eight separate SIP accounts
(`add_trunk`) and assigns handsets to them. This does not agree with one
account per handset for 20 handsets. Gigaset documents the parameter
`vdm.localpbx.mode` for this role (N610 and N670, firmware 2.62). TalkOps does
not send it, because the first change resets the base to its factory settings.

## Addition of 2026-12-18: complete file and remote resync

- TalkOps sends SIP NOTIFY `check-sync;reboot=false` for a resync and
  `check-sync;reboot=true` for a restart. The file sets
  `SystemSettings.global.CheckSyncRebootEnabled`.
- The base accepts a restart request only for a SIP account that it has. Thus the
  file gives the base its own SIP account (`set_sip_acc`, user
  `dect-<mac>`). TalkOps tries the handset accounts first, then this account.
  It works before the first handset registers. Its password is derived from
  the provisioning password and the MAC. Its dialplan context does not exist,
  so it cannot call.
- The file opens the DECT registration window (`update_dm`) for 15 minutes
  from the last handset change. Each handset needs its IPUI and access code.
- The file also sets the daily provisioning interval, web interface language,
  tone scheme of the time zone, idle display and call transfer keys.
- TalkOps does not set the web interface password. The documents do not give
  its format, and a wrong value locks the administrator out.

## Consequences

Migration `20261216000001_dect_systems` adds two tables and two enum types.
Existing phones and devices do not change. The API adds
`/api/v1/phones/{id}/dect`, `/dect/cells` and `/dect/handsets/{device_id}`.
Previews replace access codes and SIP passwords.

Some facts come from summaries of Gigaset pages and need a device test: the
MAC format in `ConfirmedBaseStations`, the `productID` value for N670 and the
behavior of a repeated `add_hs` for a registered handset. The profile stays
`not_tested` until a recorded device test succeeds. N870 and N610 profiles
can use the same tables with their own limits.

## References

- [Gigaset N670 research](../research/gigaset-n670.md)
- [English setup guide](../en/manufacturer-provisioning.md#gigaset-n670-ip-pro-dect-systems)
