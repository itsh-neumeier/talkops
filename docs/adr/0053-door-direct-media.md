# 0053 - Direct media for door station calls

- Status: Accepted
- Date: 2026-12-17

## Context

A local 1.8.23-dm2 image added direct media for calls from a door station.
It also applied migration `20261205000001_door_direct_media`. The regular
1.8.23 and 1.8.24 images did not contain that migration. SQLx rejected the
database history before the HTTP listener could start.

The deployed image contains the migration SQL. Its SHA-384 checksum matches
the applied database record. The original source branch was not available
during this repair. The deployed API schema and UI describe the setting.

## Decision

Include the original migration with its exact bytes and ID. Keep strict SQLx
validation. Do not remove history records or change their checksums. Set LF
line endings for this migration in Git. Test upgrades from the custom image
and from a regular 1.8.24 database, where the later DECT migration exists.

Store `door_stations.direct_media` as a boolean with default `false`. The
API input uses an optional boolean. An omitted value creates a station with
direct media off and preserves the stored value on update. Record changes
in the existing door station audit event. Show the setting in the station form.

Apply the setting only to calls from that station. Set `bypass_media=true`
before the bridge. Do not select codecs, record audio or install TalkOps
DTMF unlock detection for these calls. Ring SIP devices, with the existing
destination permissions, enabled state and DND checks. Exclude reserved
`web-` browser accounts and pickup endpoints. Keep internal forwarding.
Reject external forwarding because direct RTP connectivity is not assured.

Extensions, ring groups and time conditions can route these calls. Reject
voicemail, queues, attendants and fax destinations. These applications need
media at the server. A ring group may use another supported destination as
fallback. An unanswered extension call ends without voicemail.

## Consequences

The SIP devices must have compatible codecs and direct network connectivity.
TalkOps cannot transcode between them. Browser phones require FreeSWITCH for
DTLS/SRTP, so they cannot join these calls. The web and HTTP door opener remain
available. Calls to the station and calls with the setting off keep the
existing media behavior.

The deployed custom image remains a recovery option. A regular patch release
must include this change before operators remove their custom server pin.
Do not move the published v1.8.24 tag or replace its images.

The automated checks cover migration history, API persistence and generated
call actions. A physical door station test must verify audio, video and the
station's own unlock method after deployment.

## References

- [FreeSWITCH media handling](https://developer.signalwire.com/freeswitch/media-and-codecs/handling/)
- [FreeSWITCH channel variables](https://developer.signalwire.com/freeswitch/reference/channel-variables/)
