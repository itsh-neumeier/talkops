# 0062 - LDAP phone book for each DECT handset

- Status: Accepted
- Date: 2026-12-21
- Amends: [0059](0059-gigaset-central-phone-book.md) (LDAP is no longer
  rejected) and [0061](0061-gigaset-internal-list.md)

## Context

A Gigaset base has one central phone book for all registered handsets. The
owner wants different phone books on the handsets of one base, for example
"Familie Zweig" on one handset and the internal destinations in a separate
folder.

XML online directories cannot do this. The request of the base contains the
base, but not the handset. LDAP is the only online directory with separate
credentials for each handset (`hs.<ipui>.LDAPAuthType`, `LDAPUsername`,
`LDAPPassword`).

## Decision

- The TalkOps server has a read-only LDAP listener
  (`TALKOPS_LDAP_LISTEN`, default `0.0.0.0:10389`). It reads the contacts from
  PostgreSQL for each search. There is no second directory service and no copy
  of the data. The crate `ldap3_proto` does the protocol encoding.
- Each handset has the user `hs-<ipui>`. The password is derived from the
  provisioning password and the IPUI, as for the phone book key of the base.
  The user selects the visible contacts: the global contacts and the sections
  of the handset. Without own sections, the handset uses those of the base.
- The function is off by default. `phones.dect_handset_phonebooks` is `NULL`
  if it was never used. Then the provisioning file does not change, and LDAP
  settings that somebody made on the base stay.
- When it is on, the base does not use the central phone book. The directory
  key opens the list of the active online directories (contacts and
  "Internal"). The INT key still opens "Internal". Caller lookup uses LDAP.
- The base has ten LDAP directories. Handsets with the same phone book name
  share one. Handsets without a name use directory 1. If there are more than
  nine names, the remaining handsets use the default name. Their contacts stay
  correct, because the login selects the contacts.
- Users, web logins and secrets are not in the directory. Write requests get an
  error. An anonymous client can read only the root entry.

Rejected:

- An external LDAP server. It needs one more service, a second copy of the
  contacts and separate access rules.
- Port 389. The container has no capability for ports below 1024.
- Folders in one directory. The Gigaset handset has no menu for LDAP
  subtrees. The list of online directories is the folder level.

## Consequences

- The LDAP connection has no TLS. The contacts and the handset password are
  readable in the network between the base and TalkOps. The password gives
  access to the contacts of this handset only. Do not open the port to the
  internet.
- The phone book needs a connection to TalkOps. The central phone book also
  works while TalkOps is not available. Thus both options stay.
- New provisioning credentials change the LDAP passwords. The base must do a
  provisioning.
- Gigaset documents only the parameters of the first LDAP directory
  (`LDAPDir.0`). TalkOps uses the same pattern for the others (`LDAPDir.1` to
  `LDAPDir.9`) only when a handset has its own phone book name. A device test
  is open.

## Sources

- [Gigaset: Online Directories Corporate (LDAP)](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Online%20Directories%20Corporate%20%28LDAP%29/)
- [Gigaset: Directories number list](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Directories%20number%20list/)
- [Gigaset: Auto provisioning parameters](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Auto%20provisioning/FAQ%20-%20Auto%20provisioning%3A%20Parameters/)
