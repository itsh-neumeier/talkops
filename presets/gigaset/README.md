# Gigaset policy catalog

`settings.json` is a versioned catalog for the authored N670 integration.
The provisioning crate embeds it in the server binary. Every entry links its
manufacturer source. Identifiers and numeric values are vendor protocol data.
Descriptions and UI instructions are independently authored in TalkOps.

Scopes:

- `base`: NVM values for the DECT system. `{index}` uses the stated limits.
- `account`: the renderer replaces `{ipui}` with an assigned active handset.
- `handset`: values in the separate Gsdecthx file.
- `cell`: extra radio options for an assigned base station.

Keep generated identities, registration operations, directory credentials,
role changes and firmware actions out of this catalog. Structured editors own
schedules, network operations and certificate steps. An empty `min_base` means
that the common source does not establish a minimum firmware version.
`tested: false` means no hardware acceptance evidence has been recorded.

Validate enum and range changes against the linked source. Add or extend
regression tests when changing a generated value or ownership boundary.
