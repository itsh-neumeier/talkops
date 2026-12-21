# Manufacturer settings and device copies

[Handbook](index.md) · [Deutsch](../de/hersteller-provisionierung.md)

## Before you start

You need: phones.manage and the exact device model and firmware documentation.

Select the exact model when you add a phone. The source library contains the
complete pinned FusionPBX provisioning tree. Spectralink and Grandstream Wave
have no usable configuration there. They remain visible as blocked entries.

## Edit manufacturer settings

Open a phone and find **Model settings**. Fields are grouped by function:
language and time, network, SIP, calls, audio, display, keys, contacts,
provisioning, maintenance and security. Search matches parameter names,
comments and source files. Open a category to show its fields. Use **Show more
fields** for the next page. **Only device overrides** filters configured values.

Each field shows its source parameter and file. Source comments describe
options where available. An empty value is an explicit empty value. **Use
template default** removes the override. Leave a saved secret field unchanged
to preserve it. Use its reset button to remove it. List settings accept a JSON
array of strings, for example `["112", "110"]`.

TalkOps manages SIP credentials and identity through their own controls.
Those fields are read-only in the manufacturer form. Source coverage is not
a complete firmware manual. Check the device manual for supported values and
additional firmware features. Hardware verification is shown separately from
source conversion. Successful rendering still requires device testing.

Set common language, IANA time zone and NTP values in **Provisioning transport**.
A phone can override them. Manufacturer fields expose device-specific locale
formats. A manufacturer field override takes precedence. Some phones need a
language dictionary. Use the manufacturer field and model manual where no
common-format mapping exists.

The account count follows source constraints. Without a source bound, the
profile starts with one account. Enter the count documented for the device.
Remove higher account assignments before you reduce this count.

## Deliver files

Native profiles list their provisioning directory and all configuration files.
Use the directory address or primary file as specified by the device manual.
The files require provisioning credentials. Configuration views and QR exports
require phone management permission and create audit entries.

App devices receive a generated ID if their identity field is empty. Assign a
SIP account before exporting an app profile. Cloud Softphone also needs its
cloud code. QR codes contain credentials. Treat them as secrets.

Profiles without remote command adapters use scheduled downloads or the device
menu. Their UI does not offer remote resync or reboot. TalkOps serves HTTP(S).
A phone that requires TFTP needs a separate delivery service. Swissvoice has
no directory artifact in the source. Its directory URL fields start empty.
Use a compatible external directory if required. Firmware files are not bundled.

### Edit or add provisioning files

The phones page has the tabs **Phones**, **General**, **Cisco Enterprise**
and **Debug / advanced**. Use **Debug / advanced → Provisioning files** to
look at, replace or add files:

1. Select a phone. The table shows the files that the phone gets.
2. Use **Show generated** to look at a generated file.
3. Use **Edit** to start a stored copy of the file. Save it. The phone then
   gets the stored file instead of the generated file.
4. Use **New file** to add a file. TFTP files are for Cisco Enterprise phones,
   for one phone or for all phones. HTTP files use the path below
   `/provisioning/` and apply to all phones.
5. Use **Remove** to use the generated file again.

A stored copy does not change when you change the phone in TalkOps. TalkOps
encrypts stored files. Each file can have 1 MiB.

## Copy a phone

1. Select **Use settings from a phone**.
2. Select the source and review the copy. The model stays fixed.
3. Enter a new name and MAC address. An app can generate a new ID.
4. Select new extension assignments if required.
5. Create the phone.

The copy gets independent SIP credentials. It excludes source credentials,
secret parameters, runtime state, source account labels and device-specific
fields. Keys without an assigned account stay inactive. Later source changes
do not update the copy. The operation sends no resync. Reload a stale preview
before creating a copy.

The source revision and license are in the source library. Native template
copies retain the model artifact manifest. Activation checks file structure,
credential bindings and empty, single and full account fixtures.

See [provisioning profiles](provisioning.md) for transport and template controls.

## Check the result

Check downloaded files and device behavior; a rendered template alone is insufficient.

For failures, use [troubleshooting](troubleshooting.md). Preserve existing data and configuration during diagnosis.

## Cisco 7800 MPP phones

Select **7811 MPP / 3PCC**, **7821 MPP / 3PCC**, **7841 MPP / 3PCC** or
**7861 MPP / 3PCC**. These profiles use the Cisco MPP XML format.
The documentation baseline is MPP 11.3(1). All profiles are **untested on hardware**.
The stable model IDs end in `-mpp`.

| Model | Independent SIP accounts | Account line assignment |
| --- | --- | --- |
| 7811 | 1 | No programmable line button |
| 7821 | 2 | Buttons 1 to 2 |
| 7841 | 4 | Buttons 1 to 4 |
| 7861 | 16 | Buttons 1 to 16 |

A SIP account is one registration with its own credentials. A line button can
show that account. Multiple calls on one account do not add registrations.
TalkOps assigns each account to the button with the same number. Unassigned
slots are disabled and their credentials are cleared. TalkOps does not expose
custom button functions, BLF or contacts for these profiles.

### Check the firmware first

MPP and Enterprise/CUCM firmware use different configuration formats.
A `3PCC` PID identifies the MPP product. Check the installed load as well.
An Enterprise PID alone does not prove which firmware is installed.
Do not select an MPP profile for Enterprise firmware.

Enterprise firmware uses the separate experimental profiles described below.
Do not use an MPP XML file for an Enterprise phone. Existing Cisco 8800 profiles
do not establish compatibility with the Enterprise 7800 series.

### Set up an MPP phone

You need an unlocked MPP phone, device administration access, DHCP, DNS and
network access to the TalkOps provisioning and SIP endpoints. For HTTPS, the
phone must trust the server certificate. TalkOps does not disable validation.
A manual HTTP endpoint is an option only on a trusted network.

1. Add the phone with the exact MPP model and its MAC address.
2. Assign extensions to the required account numbers.
3. Open the phone configuration files in TalkOps.
4. Copy the full primary file URL, without embedded credentials.
5. Open the phone web interface as administrator in advanced mode.
6. Open **Voice > Provisioning**.
7. Enter a rule with the provisioning username and password shown by TalkOps:

   ```text
   [--uid PROVISIONING_USER --pwd PROVISIONING_PASSWORD] https://pbx.example/provisioning/devices/805ec0010203/CP-7861-3PCC805ec0010203.cfg
   ```

8. Replace the host, credentials, model number and MAC with the actual values.
9. Submit the changes and start a resync from the phone.
10. Check the TalkOps provisioning request list for a successful file request.

Use the **provisioning** credentials, not the web login, SIP account or device
admin password. The explicit URL determines the filename. `$MA` can replace
the lowercase MAC in the filename, but keep the actual MAC in the device path.
Do not enter only the directory URL. Do not use DHCP TFTP defaults as this
bootstrap. Keep Profile Rule B/C/D empty on a dedicated TalkOps phone.
The generated file preserves the initial Profile Rule and contains no download
references. It sets the TalkOps phone admin password. Keep that password before
you resync. Later downloads use the same stored Profile Rule and authentication.

SIP uses the assigned username, distinct password, display name and configured
registrar host and port. The current TalkOps native account context uses UDP.
The proxy field contains the destination port; `SIP_Port` is the phone local
port and is not the registrar port. This profile leaves the local port unchanged.

NTP and voicemail use the common TalkOps settings. Time-zone mapping supports
UTC, Europe/London and the Central European zones Berlin, Vienna, Zurich,
Paris, Rome, Madrid and Amsterdam. Other zones produce an explicit render error.
The supported European zones include their summer-time rule. Manufacturer
fields can override the emitted time values.

English uses the built-in language. German selects `German` and `de-DE`.
German display text also needs a firmware-matched Cisco dictionary. Host the
licensed dictionary separately and set **Dictionary_Server_Script** in model
settings, for example `serv=https://locales.example/;d1=German;x1=ACTUAL_FILE.xml`.
TalkOps does not bundle dictionaries or firmware. That external server has its
own access controls; TalkOps device-directory authentication does not apply there.

### Test a device

Record the exact PID, hardware revision and active load first.
The available device is `CP-7861-K9= V09`, with active load
`sip78xx.14-2-1-0001-14` (Enterprise 14.2(1)). Its firmware does not accept this
MPP profile. Use the Enterprise test below instead. A factory reset does not
establish MPP compatibility. Do not change firmware as part of this test.

For a phone with a verified MPP load:

1. Record its PID, firmware, model ID and test date.
2. Check that a request without authentication receives HTTP 401.
3. Resync and check HTTP 200 for the declared primary filename.
4. Check that another MAC filename in this device directory receives HTTP 404.
5. Check registration for two different assigned accounts, if the model permits it.
6. Make and receive a call on each assigned account.
7. Check bidirectional audio, hold, transfer and DTMF.
8. Check the account button labels and disabled unassigned slots.
9. Check voicemail access with the messages key and record the MWI result.
10. Check NTP time, summer time and the configured display language.
11. Restart the phone and check that authenticated resync and registration still work.
12. Save the results without credentials and leave failed steps explicit.

BLF, custom keys, contacts and remote commands are outside this profile test.
Successful XML rendering is not a hardware test.

See [Cisco evidence and implementation limits](../research/cisco-7800.md).

## Cisco 7800 Enterprise SIP phones (experimental)

The separate `cisco-7811-enterprise`, `cisco-7821-enterprise`,
`cisco-7841-enterprise` and `cisco-7861-enterprise` profiles target nonsecure
Enterprise SIP provisioning. The initial firmware target is 14.2(1), including
`sip78xx.14-2-1-0001-14`. A `CP-7861-K9` with this load downloaded the SEP
file and `dialplan.xml` and registered over SIP TCP on 2026-10-28. Calls,
audio, DTMF and voicemail are **not tested yet**. 7811, 7821 and 7841 remain
**untested on hardware**.
These are TalkOps integration profiles, not Cisco certification for FreeSWITCH.

Each Enterprise profile permits **one independent SIP account in slot 1**.
The phone can have more physical line buttons. Those buttons do not prove
support for independent digest credentials per line. TalkOps does not share or
weaken account passwords to add more lines. MPP account limits remain unchanged.
Firmware updates and BLF busy lamps are absent. TalkOps supplies resync,
restart, ringtones, speed dial keys, uploaded user locales and the phone book
(see below). NTP and the supported UTC,
Central European and London time zones use the common settings.

### Enable the optional TFTP deployment

Use a Linux Docker host and a server image built from this contribution.
Older released images do not contain this feature. TFTP has no authentication
or encryption. Enable this deployment only on a trusted voice LAN. Source-IP
admission does not prevent an attacker on that LAN from spoofing or observing
traffic. Keep the regular authenticated HTTP provisioning service unchanged.

1. Reserve a fixed IPv4 DHCP address for the phone.
2. Add the exact **Enterprise SIP (experimental)** model in TalkOps.
3. Enter the phone MAC and assign an extension to account 1.
4. Set the SIP host to the PBX address reachable from the phone.
5. In **Model settings**, open provisioning and set **TFTP client IPv4 address**
   to the reserved phone address. Each exported phone needs a unique address.
6. Set `TALKOPS_TFTP_BIND_IP` in the deployment `.env` to the trusted LAN address
   of the PBX host. This is the server address, not the phone address.
7. Start the optional deployment:

   ```sh
   docker compose -f docker-compose.yml -f docker-compose.cisco-tftp.yml up -d
   ```

8. Restrict UDP 69 and UDP 30000–30031 to the phone LAN through the host firewall.
9. Permit SIP TCP on the configured phone SIP port (default 5060) and the
   existing FreeSWITCH media port range.

The sidecar maps host UDP 69 to unprivileged container UDP 1069. Its transfer
ports use UDP 30000–30031. tftpd-hpa must start as root to drop privileges for
each request. The sidecar keeps only the `SETUID`, `SETGID` and `DAC_READ_SEARCH`
capabilities, uses `no-new-privileges` and a read-only filesystem. Each transfer
runs as UID 10001. Docker must preserve the real LAN client IP. A proxy or
NAT that replaces all client addresses cannot use this admission rule.

TalkOps exports only the declared SEP configuration, `dialplan.xml` and, with
uploaded ringtones, `Ringlist-wb.xml` and the `.rwb` ringtones into a
private, volatile tmpfs volume. The sidecar mounts that volume read-only.
Files use mode 0600 and directories use 0700. The exporter refreshes snapshots
every 30 seconds. Duplicate client IPs, missing SIP hosts and invalid profiles
are omitted. Removed assignments and phones lose their old export on refresh.
Database errors revoke the served snapshot. The snapshot lease expires after
90 seconds, including after a TalkOps crash. The guard checks each second and
allows five seconds for shutdown before it kills the TFTP process group.
The volume is separate from persistent provisioning storage and backup data.
The client IP is excluded from phone copies.

### Use DHCP for Yealink and Cisco on the same network

Keep one DHCP server for the voice network. Supply two different options:

| Client | DHCP option | Value |
| --- | --- | --- |
| Existing Yealink phones | 66 | Keep the existing HTTP(S) `/provisioning` URL unchanged |
| Cisco Enterprise phones | 150 | The IPv4 address of the optional TFTP server, without a URL path |

Cisco recommends option 150 for the 7800 series. UniFi permits additional
custom DHCP options by code. Add option 150 in the voice network's DHCP
settings. Encode the value as an IPv4 address list, not an ASCII URL or host
name. Exact field names depend on the UniFi version. Preserve the Yealink
option lookup order; do not switch those phones to option 150.

After the optional TFTP deployment is running, leave **Alternate TFTP** disabled
on the Cisco so that DHCP can supply the server. Renew its lease or restart it.
Check that the phone reports the intended TFTP Server 1 address. Verify a
Yealink resync as a regression check. If a DHCP server cannot provide separate
options, use the Cisco manual override below. Do not replace the shared option
66 URL with a bare TFTP address.

The TFTP client IP reservation is still required for export admission. DHCP
server discovery and the per-phone file admission rule are separate controls.
Routing and firewall rules must permit traffic if the phone and PBX use
different VLANs. TalkOps does not change the DHCP server or gateway settings.

### Set the phone bootstrap address

1. Press **Applications > Admin settings > Network setup > IPv4 setup**.
2. Set **Alternate TFTP** to **Yes**.
3. Set **TFTP Server 1** to the LAN IP from `TALKOPS_TFTP_BIND_IP`.
4. Apply the settings and restart the phone manually.

Menu names depend on the installed firmware. DHCP option 150 can provide the
same server IP instead of the manual setting. Do not enter an HTTP URL or
TalkOps provisioning credentials in the TFTP address field.

For example, a phone with MAC `80:5E:C0:01:02:03` requests
`SEP805EC0010203.cnf.xml` and then `dialplan.xml`. It uses SIP TCP and its own
TalkOps digest credentials. The HTTP exports and redacted previews still work
through the normal managed device routes. TFTP downloads do not appear in the
HTTP provisioning request list. Use phone status messages and SIP registration
to check the hardware result. Export logs confirm file generation only.

The sidecar refuses uploads, path traversal, other phones' filenames, generic
fallback profiles, firmware and signed/trust files. Missing CTL/ITL requests
are not answered with fake files. A phone with an existing CUCM trust list can
reject unsigned configuration. Stop if that occurs. Use the administrator's
approved Cisco migration procedure. TalkOps does not clear trust lists or
replace certificates. This integration does not implement secure CUCM mode,
CAPF, TLS certificates or a firmware conversion.

### Resync, last contact, ringtones and contacts

**Resync and restart.** The **Resync** and **Restart** buttons on the phone
page send a SIP NOTIFY with `Event: service-control` to the registered phone.
Resync sends `action=restart`: the phone loads all its files again over TFTP
and registers again. Restart sends `action=reset`: the phone does a full
restart. The phone accepts the NOTIFY only with the Call-ID of its current
REGISTER, so the phone must be registered. If it is not registered, the page
shows that nothing was sent. Each request writes an audit entry.

Each SEP file contains a `versionStamp` that is a hash of the file content.
A changed setting thus also changes the stamp.

**Last contact.** The phone loads its files over TFTP, which TalkOps does not
see. TalkOps thus records the SIP registration of a Cisco Enterprise phone as
its last contact. The phone page and the side panel show the time, the IP
address and the firmware version from the user agent (for example `14.2.1`).
TalkOps updates these values at most once a minute.

**Ringtones.** Upload a ringtone under **Settings → Phones** (WAV, 8 kHz,
mono, 16 bit, at most 160 KB). Select it on the phone page. TalkOps converts
all uploaded ringtones into the Cisco wideband format (`.rwb`, 16 kHz, at most
10 seconds; longer tones are cut). The TFTP export adds `Ringlist-wb.xml` and
the `.rwb` files, with the selected ringtone first. The configuration file
cannot select a custom ringtone. Select it on the phone under
**Settings → Ringtone** after the next resync. Without a selected ringtone,
the ring list has all ringtones in upload order. TalkOps does not supply
Cisco's own ringtones. At most 50 ringtones and 8 MB per phone are exported.

**Keys.** The 7821, 7841 and 7861 profiles have the key group **line**.
Button 1 is the SIP line. Keys 2 and higher become speed dials
(`featureID` 21) with the key label and number. A BLF key also becomes a
speed dial: the busy lamp needs Cisco Unified CM presence. Without a label,
the phone shows the number.

**Language package per phone.** The **Language and time** block of a Cisco
Enterprise phone has the field **Cisco language package**. *Automatic* uses
the uploaded package that matches the phone language. Select a package to use
it, for example Dutch, although TalkOps offers only German and English as
phone language.

**Contacts.** The SEP file contains a `directoryURL`. The **Directories** or
**Contacts** key on the phone then shows the TalkOps phone book: the enabled
extensions (dial with `**`), the global contacts and the contacts of the
phone book sections selected for this phone. The list has pages of 32
entries and a search key.

The phone cannot send the provisioning user name and password. The URL thus
contains a per-phone token instead. **Regenerate** the provisioning credentials
to make all old directory URLs invalid. The URL contains no SIP password.

TalkOps needs an address that the phone can reach. The TFTP export does not
know the address of TalkOps, so set a phone provisioning URL. Without this
URL, the SEP file has no `directoryURL`. Enterprise firmware checks HTTPS
certificates against its own trust list. A certificate of a public CA or of
the TalkOps domain can thus fail. Use a plain HTTP endpoint on the trusted
voice LAN, for example `http://192.168.140.30:8080/provisioning`, in the
phone's **Phone provisioning URL** setting. HTTP is not encrypted: the phone
book and the token are visible on the LAN. Use this only on a trusted LAN.

**German display text** needs the Cisco user locale package. TalkOps does
not supply Cisco files. Get `po-locale-de_DE-<version>.cop.sha512` from your
Cisco download for the CUCM locale installer. Upload it under **Phones →
Cisco Enterprise languages**. TalkOps reads only the phone files
(`usr/local/cm/tftp/<locale>/`) and does not run the package scripts. A
Cisco Enterprise phone with the device language German then gets a
`userLocale` entry in its SEP file and loads `German_Germany/sp-sip.jar` over
TFTP. Do a
resync. The phone downloads the locale and restarts its user interface.

The user locale package does not contain German call progress tones. These
need the separate network locale package. TalkOps does not support it yet.

### Test the available Enterprise phone

The available test model is `CP-7861-K9= V09`, with Enterprise 14.2(1).
Steps 1 to 5 passed on 2026-10-28. The other steps are open.

The status message "Error Verifying Config Info" means that the phone rejected
the content of the SEP file. Releases up to 1.8.15 produce such a file. Use a
release that contains the corrected Enterprise template. The template enables
the phone's read-only status web pages at `http://<phone-ip>`. Use **Device Logs**
there to find the cause of a provisioning or registration problem. SSH stays off.

1. Record the PID, hardware version and active load without publishing the MAC.
2. Select `cisco-7861-enterprise` and complete the fixed-address setup above.
3. Preview the configuration and confirm that passwords are masked.
4. Check a successful TFTP download of the exact SEP file and `dialplan.xml`.
5. Confirm SIP TCP registration for the assigned account in TalkOps.
6. Make an outgoing internal call with `**` and receive an incoming call.
7. Check audio in both directions, DTMF, hold and transfer.
8. Check voicemail access, time and the assigned line label.
9. Restart the phone and check configuration retrieval and registration again.
10. Click **Resync** and check that the phone loads its files and registers again.
11. Click **Restart** and check that the phone restarts.
12. Check **Last contact**, IP address and firmware on the phone page.
13. Select a ringtone, resync, and select it on the phone under **Settings → Ringtone**.
14. Open **Contacts** on the phone, page through the list and search a name.
15. Remove the TFTP client IP, wait for a refresh, and confirm that downloads fail.
16. Record results and failures before changing any hardware validation status.

Do not change the firmware or trust lists during this test. Registration,
calling, MWI and feature behavior remain open until this test is performed.

## Gigaset N670 IP PRO DECT systems

Select **N670 IP PRO** (model ID `gigaset-n670`). The profile is
**untested on hardware**. One N670 has up to 20 handsets. Each handset uses
one TalkOps account (device). Up to three N670 bases can operate as one
mini-multicell system with firmware 2.38 or later. A mini-multicell needs no
license. The research notes are in [Gigaset N670 evidence](../research/gigaset-n670.md).

The base with the role "Integrator + DECT manager + base" is the DECT
manager (DM). Only the DM fetches a configuration file. The file contains the
SIP provider, the handsets and the base-station list. The other bases have
the role "DECT base only" and get their settings from the DM.

### Set up a single base

1. Update the base to the current firmware.
2. In TalkOps, open **Phones** and add a phone with the MAC of the base and
   the model **N670 IP PRO**.
3. Put one device of each extension on the phone. Each device is one handset.
4. In the **DECT system** card, enter the IPUI of each handset. The IPUI has
   10 hexadecimal digits. Leave the access code empty for a random code.
5. In the web interface of the base, open the provisioning settings. Set the
   provisioning URL to the TalkOps provisioning address, for example
   `https://pbx.example.com/provisioning/` (with the final slash). Do not put the user name and the
   password in the URL. Enter the provisioning user name and password from
   the **Phones** page under **System > Security > HTTP(S) authentication**.
6. Start the provisioning under **System > Provisioning and configuration**.
   If it fails, look at **Recent configuration requests** on the **Phones**
   page. No entry: the base did not reach TalkOps or rejected the TLS
   certificate. Status 401: the credentials are wrong. Status 404 for
   `provisioning.xml` is normal.
7. On each handset, start the registration and enter the access code that
   TalkOps shows. The base accepts new handsets for 15 minutes after you save
   a handset in TalkOps.

### Resync and restart

After the first provisioning, the base registers its own SIP account
`dect-<MAC>` with TalkOps. This account cannot make calls. When you save
handsets or base stations, TalkOps tells the base to fetch its file. You can
also select **Resync** or **Restart** on the phone page. The network must let
SIP requests from TalkOps reach the base.

If TalkOps reports that the base is not registered, start the provisioning on
the base once. Without a resync, the base fetches the file once a day.

The file also sets the web interface language, the tone scheme for the time
zone, the display name on the handset and call transfer with the R key or by
hanging up.

The base asks for `provisioning.xml` first. TalkOps has no such file. The
base then fetches `<MAC>.xml`. DHCP option 66 can supply the same address, also without
credentials. The file contains the credentials for the next requests.

### Role with internal telephony

The base can have the role "All in one + internal telephony". Then it shows the
menu **SIP accounts** and internal numbers, for example `11`. In this role, SIP
accounts are separate from handsets. Tell TalkOps about the role:

1. Open the phone in TalkOps and go to the **DECT system** card.
2. Under **Role of the base**, select **All in one + internal telephony**.
   TalkOps saves the role and starts a resync. The role on the base does not
   change.
3. On the base, open **Settings > SIP accounts > Management**. Each handset has
   an account from `trunk_0000` to `trunk_0007` with the mailbox `*97`.
4. Open **Settings > SIP accounts > Assignments**. Check that each handset uses
   its account for incoming and outgoing calls.

TalkOps overwrites the account with the number of the handset: handset 1 uses
`trunk_0000`, handset 2 uses `trunk_0001`. When you deregister a handset in
TalkOps, its account is also deleted on the base.

Limits of this role: at most eight handsets, accounts 1 to 8 and one base
station. Automatic assignment operates only for a new handset and needs
firmware 2.70 or later. In other cases, use **Assignments**.

To use more handsets or base stations, change the role to "All in one":

1. Read the warning: the base deletes all settings and handset registrations.
2. On the base, open **Settings > System > Reboot and reset**.
3. Select the role **All in one - Dynamic IP address** and start the reset.
   Alternative: hold the device key for 10 seconds until all LEDs are off.
   Press it briefly until both LEDs are blue. Then hold it for four seconds.
4. In TalkOps, select the role **All in one**.
5. Do steps 5 to 7 of "Set up a single base" again. Delete the old base entry
   on the handset first if the handset does not find the base.

### Set up a mini-multicell

1. Set up the DM as a single base first.
2. Reset each additional N670 and set its role to "DECT base only" in its web
   interface.
3. In the **DECT system** card, select **Add base station**. The first entry
   is the current base and becomes the DECT manager.
4. Add the MAC of each additional base. Give each base a name.
5. Set the synchronization: the DM normally has sync level 1. Bases that
   synchronize to the DM have level 2. Select **LAN sync master** for at most
   one base when the bases synchronize over the LAN.
6. Select **Save base stations**, then start the provisioning on the DM.

### Change the DECT manager

1. Select the new DM in the **DECT manager** column and save. TalkOps gives
   the phone the MAC of the new DM. The audit log records the change.
2. Reset the new DM and set its role to "Integrator + DECT manager + base".
3. Set the old DM to "DECT base only".
4. Set the provisioning URL and credentials on the new DM.

TalkOps does not change the device role. A role change resets the base to
its factory settings.

### Phone book

The file sets up the **central phone book** of the base (web interface:
Settings > Online directories > Central phonebook). The base downloads one
file from TalkOps each day at 03:00 and stores it. All registered handsets
use this phone book.

- **Directory key:** opens the central phone book. It contains the global
  contacts and the contacts in this phone's assigned sections. The base also
  uses it for caller lookup.
- **INT key:** opens the separate list **Internal** with the enabled extensions
  and the voicemail codes. It comes directly from TalkOps, is always up to date
  and needs a connection to TalkOps.
- Contact changes come with the next daily download. To get them immediately,
  click **Refresh now** on the page of the base shown above.
- The base can store 2000 entries or 2 MB. If there are more, TalkOps leaves
  out the last contacts and writes a warning to its log.
- The value **99** (maximum number of search results) limits one search, not
  the size of the phone book.
- The entries are sorted by last name. A search finds text at any position of
  the name. Contact names can be corrected in [Phone book](yealink.md#5-phonebook).
- Gigaset has no company field in this phone book.
- To change the download time or the list mode, set `CentralBook.0.*` in the
  Gigaset base settings of TalkOps.
- For outgoing calls, TalkOps sends the fallback label "Ausgehender Anruf"
  when the system language is German. English systems keep "Outbound Call".
  A connected-party update can replace this fallback with the actual name.
  The display on a handset still needs a device test.
- The phone book URL contains a key for this base. Keep the URL private. If you
  regenerate the provisioning credentials, the key changes. Then start the
  provisioning on the base again.
- After the upgrade, start **Resync** once. Then click **Refresh now** on the
  base. Until then, the extensions stay in the central phone book.

A device test is open. Check the list, a search, and the name display for
incoming, outgoing and missed calls.

### A separate phone book for each handset

The central phone book is the same on all handsets. To show different contacts
on each handset, use the LDAP phone book of TalkOps. No additional server is
necessary.

1. Open the base in **Phones** and go to the DECT system.
2. Set **Phone books of the handsets** to **A separate phone book for each
   handset (LDAP)**.
3. In **Phone book of this handset**, clear **Use the sections of the base** and
   select the sections. Optionally, enter a name, for example "Familie Zweig"
   (maximum 20 characters). Click **Save phone book**.
4. If the base does not take over the settings, start **Resync**.

Result on the handset:

- **Directory key:** opens the list of the phone books. It contains the
  contacts of this handset (global contacts and its sections) and **Internal**.
- **INT key:** opens **Internal** directly.
- **Caller lookup:** uses the contacts of this handset.

Obey these points:

- The base connects to TCP port 10389 of TalkOps. Permit this connection in the
  firewall, only from the network of the base. The connection has no
  encryption. Do not open the port to the internet.
- Changed contacts and sections apply immediately. A changed name needs a
  provisioning of the base.
- The phone book works only while TalkOps is available. The central phone book
  also works without a connection.
- The base gets a maximum of 50 entries for one search. If there are more
  contacts, enter the first letters of a name. The search compares the start of
  the first name or the last name.
- A base has ten LDAP directories. TalkOps uses them for this function and
  replaces other LDAP settings of the base.
- A base shows a maximum of nine different names plus the default name. More
  handsets are possible: handsets with the same name share a directory, but
  each handset sees only its own contacts.
- `TALKOPS_LDAP_LISTEN` changes the port. An empty value switches the LDAP
  phone book off.

A device test of this function is open. Gigaset documents the parameters of the
first LDAP directory only. If a handset with its own name shows no phone book,
delete the name. The contacts of the handset stay the same.

### Remove a handset

1. Set the registration of the handset to **Deregister** and save.
2. Start the provisioning on the DM. The base removes the handset.
3. Delete the handset data in TalkOps.

### Limits

- The default file uses UDP transport, RFC 2833 DTMF and MWI subscription. The codec
  list is G.722, G.711 A-law and G.711 µ-law when an account uses a codec
  profile.
- Base policies can set web credentials and external service options. TalkOps
  does not change the device role or provide XSI, CSTA or AML servers.
  SIP transport and media options require matching PBX support. This change
  does not add a SIP TLS listener to TalkOps.
- The firmware section needs a version in the uploaded file name, for
  example `n670_2.71.1.bin`.
- A device test must confirm the base-station MAC format, the handset
  registration, the SIP account of the base and the resync. Record results before you change the validation status.


### Configure base and handset policies

Open the phone detail page and expand **Gigaset provisioning**. Existing phones
start with an empty policy. Their SIP accounts and registration data remain the
source for generated identities.

1. Select **Base and accounts**.
2. Enter the confirmed base firmware.
3. Add the required parameters from the catalog.
4. Save the settings.
5. Open **Preview saved files**.
6. Select **Resync base**.
7. Check registration and one test call.

The catalog covers base, provider, media, caller identity, dialing, directories,
external services, web access, diagnostics and radio options. It also contains
handset language, audio, ringtone, display, keys, menu visibility and keypad
options. Native parameter identifiers stay visible beside the source link.
Unsupported and generated identity fields cannot be entered. A blank minimum
firmware means that the source does not establish a minimum. Hardware validation
is still pending. Do not enable a transport or service without a matching server.

**Shared defaults for all systems** changes the tenant policy. Use this scope
for common base, account and handset options and model profiles. System and
individual handset entries override these defaults. Remove an entry to inherit.
**Suppress** prevents inheritance of that parameter. Empty text is a value sent
to the device. Removing management does not reset a value already on the device.
Use a documented reset value when the device must clear a setting.

Web passwords and handset PINs stay hidden after saving. Leaving REDACTED in the
field keeps the stored value. Enter a new value to rotate the credential. The
base web password uses the documented lowercase SHA-1 representation. It is not
the TalkOps login password. Verify base web access after resync. Keep the prior
credential available for recovery until this check succeeds.

### Configure a handset

Register its IPUI in **DECT system** first. Then use **Handsets** in the Gigaset
settings. Supported models are S700H, R700H, SL800H and SL850H.

1. Set common values under **Shared handset settings**.
2. Use **Set handset language to German** for German.
3. Select a model to edit its shared profile.
4. Select an assigned IPUI to add individual settings.
5. Set its model and record its firmware version.
6. Select a settings window for this handset.
7. Save the policy and resync the base.

A handset file contains the resolved values for that IPUI. It uses Gsdecthx,
not the base format. TalkOps does not need nested file downloads for inheritance.
Unsupported model-specific settings are refused. Record the actual handset
firmware; TalkOps does not read it back through this delivery interface.

### Settings and SUOTA schedules

Base firmware 2.68 or newer is required. Add up to two settings windows and two
SUOTA windows under **Schedules**. Set the days and the start time in the base's
local time. SUOTA windows also need a duration in minutes and a firmware file.
New windows start disabled. Assign each handset explicitly to the desired
window. SUOTA firmware metadata must match its handset model.

Upload original handset firmware under **Files**. Select the model and version.
The file limit is 64 MiB. Keep an earlier vendor firmware package for the vendor's
recovery procedure. TalkOps does not establish that a handset supports downgrade.
A package can be deleted after all saved assignments have been removed.

Settings delivery needs at least 20% handset battery outside the charger, or
5% in the charger. SUOTA needs 50% to download and 40% to install. The base can
cache handset files for one hour. Enable force download only when required.
Removing a window disables it at the next resync. Firmware selection, settings
delivery and successful installation are distinct events.

### Network and certificate maintenance

Keep the previous addresses, VLAN and certificate configuration before a change.
Use **Maintenance** only when a recovery path to the base is available.

1. Enter network or certificate changes.
2. Enable **Include network and certificate maintenance in downloads**.
3. Save and inspect the preview.
4. Resync the base.
5. Verify the base web interface and another provisioning download.
6. Select **Confirm reachability and finish maintenance**.
7. Resync again to deliver the normal policy.

Instructions remain retryable until completion is confirmed. A download does
not consume them. Disarming maintenance stops replay; it does not undo a change.
To revert, enter the previous configuration, arm, save and resync again.

Upload PEM certificates and unencrypted private keys under **Files**. The limit
is 1 MiB per file. TalkOps parses these files and checks a client certificate
against its key. Files are encrypted in storage and belong to this system.
Private key content is not returned through the administrator file list.

The default client certificate can be installed from the protected TalkOps URL.
CA certificates use the documented certificate-install operation. Service TLS
profiles require base firmware 2.70. An existing profile name changes service
assignments. Creation of a new profile requires its files already under
`/custom/` on the base. This path is not a TalkOps filesystem path. The documented
service-profile command does not establish automatic URL staging to that path.

### Check delivery

**Delivery status** shows the desired system and tenant revisions and the last
complete GET for each artifact. HEAD and partial downloads do not count as a
complete download. A record confirms delivery, not successful application.
Check the handset language, volume, display, call handling and firmware on the
real device. The preview shows saved generated files with secrets hidden.
Administrator-authored replacements can still override the base artifact and
can stop dynamic updates for that file.

Resource URLs contain a private system key. Do not share them. Rotating the
provisioning credentials revokes them; resync the base to install new URLs.
The resource key is longer than the phonebook key and cannot be replaced by it.


### Incoming caller number and the message key

Incoming SIP display names include the caller number when it is available:
`Gertrud Zweig (030123456)`. The original name and number stay separate in call
records. A withheld or unavailable caller number is not reconstructed from a name.
If the base replaces this name with an entry of its central phone book, the
display shows the name in the phone book.

The Gigaset envelope key opens a combined message list. Select the network
mailbox in that list. Hold **1** or dial **\*97** for direct mailbox access.
TalkOps provisions the mailbox number, activation, SIP MWI subscription and
network-mailbox message indication. The extension's mailbox must also be enabled
in TalkOps. Resync the base after the upgrade, then test with a new voicemail.
A real device test must confirm the envelope menu, long-1 action and playback.
