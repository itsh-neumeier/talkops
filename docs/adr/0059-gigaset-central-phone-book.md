# 0059 - Gigaset central phone book

- Status: Accepted
- Date: 2026-12-20
- Supersedes: the phone book section of [0054](0054-gigaset-dect-systems.md)

## Context

TalkOps 1.9.0 gives a Gigaset base two XML online directories. The base sends
a request to TalkOps for each page, search and caller lookup. The N670 also has
a central phone book: the base downloads one file each day, stores it and
supplies it to all registered handsets. The owner selected this phone book for
shared contacts and name display.

The central phone book holds 2000 entries or 2 MB. The limit of 99 applies to
the results of one search. [Gigaset FAQ](https://pro-wiki.gigaset.com/bin/view/GPPPO/Products/N870/FAQ%20N870%28E%29N770N670N610N530/FAQ%20-%20Central%20phone-book./)

## Decision

- Provision the central phone book (`CentralBook.0.*`, `Netdir.21.Activated`).
  Use directory number 30 for the directory key, the INT key and caller lookup.
- Serve the file at `/provisioning/pb/<mac>/<key>/phonebook.xml`. It uses the
  key and the access rules of the previous directory URL.
- Put extensions, voicemail codes, global contacts and the assigned sections
  in one file. The base has only one central phone book.
- If the limits are exceeded, keep extensions and voicemail codes first, leave
  out the last contacts and write a warning to the log.
- Send `Netdir.1.Activated = 0` and `Netdir.4.Activated = 0` to remove the XML
  directories of TalkOps 1.9.0 from the handsets.
- Keep the XML search endpoints for bases that did not get the new file yet.
- The LDAP alternative stays rejected: it needs an additional service.

## Consequences

Handsets can use the phone book while TalkOps is not available. Contact changes
arrive with the next daily download or after **Refresh now** in the base.
Extensions and contacts are no longer separate lists. The file has no company
field. An administrator can change `CentralBook.0.*` with a Gigaset policy
(ADR 0058). There is no database migration. A device test is open.
