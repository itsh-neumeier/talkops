# 0061 - Separate list of internal destinations on Gigaset handsets

- Status: Accepted
- Date: 2026-12-20
- Supersedes: the contents and the INT key of [0059](0059-gigaset-central-phone-book.md)

## Context

ADR 0059 puts extensions, voicemail codes and contacts in the central phone
book. The base has only one central phone book and the file has no groups. The
owner wants to separate internal destinations from contacts.

## Decision

- The central phone book (number 30) contains the global contacts and the
  assigned sections only. The directory key and caller lookup use it.
- The INT key opens the online directory "Internal" (`XMLDir.0.*`,
  `Netdir.4.Activated`, number 40) with extensions and voicemail codes. It uses
  the existing endpoint `/provisioning/pb/<mac>/<key>/i`.
- `Netdir.1.Activated` stays 0.

Rejected: a prefix such as "Internal" in the surname. It keeps one list, but
the prefix can also appear as the caller name.

## Consequences

The internal list is always up to date, but it needs a connection to TalkOps.
Internal calls show the name that TalkOps sends in the SIP message. The central
phone book no longer resolves internal numbers. There is no database migration.
A device test is open.
