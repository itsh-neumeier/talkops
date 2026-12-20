# ADR 0058: Gigaset policies and handset provisioning

- Status: Accepted
- Date: 2026-12-19
- Supersedes: The fixed-parameter and web-password restrictions in ADR 0054.
- Keeps: The all-in-one role, generated identities and explicit IPUI registration.

## Context

The base file cannot configure handset language, volume, display or keys.
Administrators need one place for the documented base and handset settings.
The manufacturer documents handset files, two settings windows, two SUOTA
windows and a web-password representation. See the
[research and sources](../research/gigaset-full-provisioning.md).

## Decision

Use an independent, versioned parameter catalog. It contains native identifiers,
value constraints, model restrictions where known, source URLs and test status.
An empty minimum firmware value means that the source gives no minimum.
No catalog item is marked as tested on hardware by this contribution.

Keep SIP identities, credentials, IPUI registration, provider-0 addresses and
TalkOps XML-directory URLs generated. Additional options use a separate policy.
Compose values in this order: existing template defaults, tenant policy,
system overrides, model profile, individual handset overrides. Model profiles
apply only to handset values. A missing entry inherits. A null entry suppresses
an inherited value. Empty text is an explicit value; it is not a factory reset.

Store the entire policy and each asset with SecretBox encryption. Ordinary
reads and previews redact secrets. A REDACTED sentinel preserves the stored
value at the same path. TLS profiles use their name when preserving secrets.
Audit entries contain revision and object metadata, not settings or file content.

Use a separate version-1.0 Gsdecthx file per assigned, enabled, registered IPUI.
The base references these files through HsProvisioning schedules. Provisioning
and SUOTA need a confirmed base firmware of at least 2.68. Service TLS profiles
need 2.70. Unknown handset firmware remains operator-supplied inventory; this
implementation does not infer a feature matrix from an unverified version.

Deliver resources with the complete existing 128-bit per-system token.
Do not reuse the short phonebook key. Credential rotation revokes the URLs.
The native route precedes administrator-authored files. Validate system, tenant,
IPUI and asset ownership. Support GET, HEAD and a single byte range. Send
no-store headers and redact resource keys from HTTP trace spans.

Track desired revisions and complete GET observations separately. A download
is not an acknowledgement of application or a successful firmware installation.
Unchanged policy writes keep the revision. Tenant and system revisions both
contribute to the monotonically increasing settings-window version.

Network and certificate instructions require an armed maintenance policy.
The operator verifies access and disarms it. Do not silently consume an operation
on download: a failed installation must remain retryable. Keep role changes,
factory reset, license operations and bulk deletion outside this interface.

## Consequences

Migration 20261219000002 adds sealed policies and system assets. Existing
systems have an empty policy and retain their prior output. A confirmed modern
base policy manages both settings and update window enable flags explicitly.
Removing a window therefore disables it on the next resync.

Assets have bounded size and count. Firmware metadata identifies the target
model and version; it is not vendor signature verification. Certificates and
unencrypted private keys are parsed by the existing TLS library. Client
certificate/key pairs must match. Referenced assets cannot be deleted. Policy
writes and asset deletion share a tenant lock to preserve references.

The supported base profile remains N670. The catalog does not add unsupported
base models, an LDAP/XSI/CSTA/AML server or a SIP TLS listener. Service options
require a reachable service with matching transport and media configuration.
New service-specific TLS profiles use documented paths under /custom/ on the
base; automatic staging to those paths is not established by the sources.
The default client certificate supports documented URL installation instead.

Hardware acceptance remains open. Test one representative base and handset
before a wider rollout. The full STE standard was unavailable; review is pending.
