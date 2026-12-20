# 0060 - Gigaset role with internal telephony

- Status: Accepted
- Date: 2026-12-20
- Supersedes: the section "internal telephony" of [0054](0054-gigaset-dect-systems.md)

## Context

In the role "All in one + internal telephony", a Gigaset N610 or N670 has up to
eight SIP accounts (`trunk_0000` to `trunk_0007`). Handsets are assigned to
them. The base ignores the account that TalkOps sends in the data of each
handset. On a device of the owner, the mailbox was thus empty and the handset
reported incomplete voicemail settings. ADR 0054 supports only the standard
role. A change of the role deletes the configuration of the base.
[Gigaset FAQ](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Internal%20telephony/)

## Decision

- The administrator records the role of the base
  (`phones.dect_internal_telephony`, `PUT /api/v1/phones/{id}/dect/role`). The
  default is the standard role. TalkOps does not detect or change the role and
  does not send `vdm.localpbx.mode`.
- Keep one SIP account for each handset. Account 1 uses `trunk_0000`, account 8
  uses `trunk_0007`.
- Send `add_trunk` and, after it, the same values as `SipAccount.trunk_*`
  parameters. The base ignores the contents of `add_trunk` for an existing
  account.
- Put the account assignment in `add_hs`. Do not send
  `assign_trunks_to_handset`: it needs the internal number of a registered
  handset, which TalkOps does not know. A wrong number gives a handset the
  account of a different person.
- Send `delete_trunk` only for a handset with the state "deregister". TalkOps
  does not delete other accounts.
- Reject more than one base station and accounts above 8.
- Mailbox settings of a Gigaset policy (ADR 0058) go to the SIP account. Other
  `SipAccount` policy fields have no documented equivalent and are left out.

## Consequences

Migration `20261220000001_dect_internal_telephony` adds one column. Existing
systems do not change until an administrator selects the role. Automatic
assignment needs firmware 2.70 and a new handset. For a registered handset, the
administrator checks the assignment on the base. A device test is open.
