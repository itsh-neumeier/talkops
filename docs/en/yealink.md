# Setting up Yealink phones

[Handbook](index.md) · [Deutsch](../de/yealink.md)

## Before you start

You need: phones.manage and a supported Yealink model with access to its configuration.

For device transport overrides, additional key groups, templates and resync
diagnostics, see [Provisioning profiles and templates](provisioning.md).

TalkOps configures Yealink desk phones (T3x, T4x, T5x, VP59, CP9x0), DECT
bases (W60B, W70B, W80B) and Wi-Fi handsets (AX83H, AX86R) automatically: SIP
accounts, line keys with BLF, phonebooks, time zone, language, admin password
and firmware.

**AX83H/AX86R:** the handsets have no LAN port; hand out the provisioning URL
via DHCP option 66 on the Wi-Fi network or enter it on the phone under
*Settings → Auto Provision*. Up to 4 SIP accounts, 16 line keys (line and
BLF, keys 1–4 on the idle screen; the handsets have no speed dial keys),
custom ringtone and wallpaper. Line keys need **firmware 180.87.0.15** or
later; AX83H and AX86R use the same firmware file (`AX86(AX83,AX86)-….rom`) –
upload it under *Firmware* for both models. Set up the Wi-Fi itself (SSID,
password) on the handset; TalkOps does not distribute it.

> **Status:** All parameters come from the official *Yealink Auto
> Provisioning Guide*. Tests with real devices are still pending – feedback
> (including "works with T46U, firmware …") is very welcome.

## 1. Add the phone

1. **Settings → Phones (provisioning) → Add phone**: enter a name, the MAC
   address (label on the back) and the model; pick the extension under
   *Assign extension* right away (or later).
2. More extensions on the phone's page under *Accounts on this phone →
   Assign extension*; ✕ removes an assignment. Or from the extension: *Add
   device* and choose the phone under *Phone*. The *account* (1, 2, …) is
   assigned automatically; on DECT bases it is the handset number.

One phone can carry several extensions (e.g. account 1 = own extension,
account 2 = reception).

## 2. Point the phone to TalkOps

**Phones → Auto-provisioning → Show provisioning URL** shows the URL including
credentials, e.g.

```
http://provision:Ab3dE…@192.168.1.10:8080/provisioning
```

**Option A – DHCP option 66 (recommended):** add the URL to your DHCP server
as option 66 (type *text/string*). New or factory-reset phones then configure
themselves.

| DHCP server | Setting |
|---|---|
| UniFi | *Settings → Networks → network → DHCP → Custom DHCP Option*: code 66, type text |
| OPNsense / pfSense | *Services → DHCPv4 → LAN → Additional options*: number 66, type text |
| dnsmasq / Pi-hole | `dhcp-option=66,"http://provision:…@192.168.1.10:8080/provisioning"` |
| FRITZ!Box | no option 66 – use option B |

**Option B – manually:** in the phone's web interface (default login
`admin`/`admin`) under *Settings → Auto Provision*: *Server URL* =
`http://192.168.1.10:8080/provisioning`, *username* `provision`, *password*
from TalkOps, then **Autoprovision Now**.

The phone reboots and registers. Afterwards the **phone admin password** shown
in TalkOps is required for the phone's web interface. The phone list shows the
last contact, IP address and firmware version.

## 3. Line keys and BLF

On the phone's page you can assign keys:

- **Line** – key for one of the accounts (default for the first keys).
- **BLF (extension)** – shows whether an extension is idle, ringing or busy.
  Pressing a flashing BLF key picks up the call.
- **Speed dial** – dials a number.

After saving press **Resync**: the phone reloads its configuration and
applies the changes **without restarting**. **Restart** restarts it as well
(a Yealink does not restart during a call). Phones that still have a
configuration from TalkOps 1.7.3 or older restart one last time on the first
resync. Technically: SIP NOTIFY `check-sync;reboot=false` or `reboot=true`
with `sip.notify_reboot_enable = 0` (Yealink documentation *Phone Reboot* and
*Trigger the Phone to Perform Auto Provisioning*).
Phones that are not registered fetch the configuration on their next start or
at night between 2 and 4 am.

### Graphical function keys and speed dial

Desk phones have a model graphic and a selectable display layout on their
phone page. Select a key or its label to open the key dialog. Use **List**
for a table of all keys. Both views edit the same assignments.

| Supported models | DSS keys per phone |
| --- | --- |
| T31G | 2 |
| T33G | 12 |
| T41P, T41S, T42U | 15 |
| T43U, T53, T53W | 21 |
| T46G, T46S, T46U, T54W, T58W, VP59 | 27 |
| T48G, T48S, T48U, T57W | 29 |
| T73W | 40 |
| T85W | 60 |
| T87W | 84 |

The graphics are schematic. Older phones use the bottom-right line key to
change pages. TalkOps keeps that key as the page control, so the phone
matches the editor. T73W and T85W have a separate page control. Touchscreen
models show a scrollable DSS overview, not a copy of each firmware idle screen.

1. Select the key.
2. Select **Speed dial**, **BLF**, **Line** or **Unused**. Available functions
   depend on the model and key position.
3. For a speed dial, select **Phonebook**, **Extension** or **Manual number**.
4. In the phonebook view, select global contacts or a book assigned to this
   phone. Find a contact and select its work, mobile or other number.
5. Check the display label and assigned account.
6. Select **Apply** to update the page draft.
7. Select **Save** or **Save & resync** on the phone page.

The picker copies the selected number and contact name. The label stays
editable. Later contact changes do not automatically change a saved key.
Internal speed dial uses `**<extension>`. BLF uses the extension number for
monitoring and `*8*<extension>` for pickup.

**Default** removes a key override and restores its automatic assignment.
**Unused** explicitly clears the key. Assign an account before you apply
an active key. Save & resync saves the phone and account text first. It sends
the resync request only after these saves succeed. A failed notification
does not undo the save. An offline phone fetches the saved configuration at
its next provisioning request.

The documented capacities correct the old T33G limit from 4 to 12, T46U from
40 to 27 and VP59 from 29 to 27. Unsupported old overrides remain stored and
visible in a correction area. You can save other phone changes while these
overrides remain unchanged. Record their values, then remove or reassign
them explicitly. TalkOps does not silently delete them.

No database migration or new package is required. New models use the existing
provisioning credentials. Sources are in the
[design record](../deskphone-key-editor-proposal.md). Hardware checks are
pending; automated checks do not confirm a particular phone firmware.

### Label and display name

Under *Accounts on this phone* every account has two fields (also in the
extension's device dialog once a phone is selected):

- **Label on the phone** – shown on the line key and the idle screen (empty =
  extension number), at most 32 characters.
- **Display name** – the caller name the phone sends (empty = name of the
  extension), at most 64 characters.

Besides *Desk phone* and *DECT handset*, the device type **Wi-Fi handset**
(AX83H/AX86R) is available.

### Ringtone and wallpaper

Upload them under **Settings → Phones → Ringtones and wallpapers**:

- **Ringtone:** any audio file the browser plays (MP3, WAV, …). It is
  converted to the Yealink format (WAV, 8 kHz, mono, 16 bit) and cut to 6, 15
  or 30 seconds. T42U, T43U and T53W take ringtones up to 100 KB (about 6
  seconds), T46U/T48U/T54W/T57W up to 8 MB.
- **Wallpaper:** any picture (JPEG, PNG, …); it is scaled to at most
  1280 × 800 and stored as JPEG (Yealink: at most 5 MB). Supported by T43U,
  T46U, T48U, T53W, T54W and T57W.

Select them on the phone's page under *Ringtone, wallpaper and phone book*,
save, **Resync**. The phone downloads the file (`ringtone.url` /
`wallpaper_upload.url`) and selects it (`phone_setting.ring_type` /
`phone_setting.backgrounds`). *Keep the phone's own setting* leaves both
untouched. Models without documented support (T31G, T33G, T58W, VP59,
conference phones, DECT) do not show the selection.

Sources: Yealink *SIP-T5 Series Administrator's Guide*, sections *Ring
Tones* and *Wallpaper Customization*; for AX83H/AX86R the Yealink
documentation *Ring Tones*, *Wallpaper Settings* and *Line Key*
(support.yealink.com).

## 4. Feature codes

| Code | Function |
|---|---|
| `*78` / `*79` | do not disturb on / off |
| `*72<number>` / `*73` | forward all calls (extension or external number) / off |
| `**<extension>` | call an internal extension |
| `*8*<extension>` | pick up a ringing call |
| `*51` … `*59` | park a call / pick up a parked call ([call routing](call-routing.md)) |
| `*30<number>` | time condition "closed" on/off |
| `*97` / `*98` | own voicemail / any voicemail with PIN ([voicemail](voicemail.md)) |
| `*85` / `*85<extension>` | open the door (first door station / the one with this extension), `*86…` for the second lock ([door station](door-station.md)) |

The phone's DND key toggles *do not disturb* of the extension on account 1.
Both settings are also available in the web UI on the extension page and
under *Settings → My phones*.

### Dial now (dial plan)

Without a dial plan a Yealink waits a few seconds after the last digit
before it dials (or until you press `#` or *Send*). TalkOps therefore sends
dial-now rules to the phones (`dialplan.dialnow.rule.1`–`20`); these numbers
go out after one second:

- emergency numbers (110, 112 or the ones set under *Settings → Telephony*),
- the fixed codes `*51`–`*59`, `*73`, `*78`, `*79`, `*97`, `*98`,
- explicit internal numbers such as `**101` (extensions, groups, menus, queues).

A number is left out if another dialable number starts with it – with `**300` and
`**3000`, the phone keeps waiting after `**300`. `**101` and `**510` do not conflict
with single-star system codes. Bare internal numbers starting with `11`
(service numbers such as 11833) have no dial-now rule. With a configured area
code, other bare internal numbers also wait, because local numbers can be dialed
without the area code. New extensions reach the phone with the next resync
(at the latest overnight).

Sources: Yealink documentation *Dial Plan* (support.yealink.com) and *Using
Dial Plan Feature on Yealink SIP-T3XG Phones*.

### Comfort settings

Under **Phones → Comfort settings** you set what TalkOps configures on all
matching phones; each value can be set differently on a phone's page.
*Keep the phone's setting* (the default) writes nothing – the phone keeps
what is set on the device; the factory value is shown where Yealink
documents it. Changes reach the phone with the next **Resync**.

Currently for the AX83H/AX86R Wi-Fi handsets:

| Area | Setting | Parameter |
|---|---|---|
| Tones | key tone, charging tone, vibration | `features.send_key_tone`, `features.charging_tone.enable`, `phone_setting.vibrate.enable` |
| Charging cradle | lifting answers, placing ends the call | `phone_setting.off_cradle_auto_answer.enable`, `phone_setting.end_call_on_hook.enable` |
| Calls | call waiting, call waiting tone | `call_waiting.enable`, `call_waiting.tone` |
| Display | backlight time, brightness, 12/24 h | `phone_setting.backlight_time`, `phone_setting.active_backlight_level`, `local_time.time_format` |
| Notifications | missed calls, new voicemail | `features.missed_call_popup.enable`, `features.voice_mail_popup.enable` |
| Audio | noise filter, acoustic shield | `features.noise_filtering_rev.enable`, `features.acoustic_shield.mode` |

The list lives in `presets/phones/yealink.yaml` (`settings:`) and can be
extended there. Sources: Yealink AX86R documentation (firmware 180.87) on
support.yealink.com; vibration only appears in Yealink's AX8X provisioning
template 180.87.0.5.

### Audio codecs

TalkOps writes codec settings only for devices with the codec profile HD or
Robust. Wi-Fi handsets use HD by default. See
[Codec profiles](codec-profiles.md).

## 5. Phonebook

Store **First name** and **Last name** separately in the phone book. At least
one name field is required. For a company or group, use the last name field.
Yealink receives the combined first and last name. Gigaset receives separate
first and last name fields, with separate search criteria.

The upgrade splits existing labels automatically. A comma means "Last name,
First name". Without a comma, the first word becomes the first name and the
remaining words become the last name. A single word stays in the last name.
The database keeps the original label until you edit the entry. Check names
with several given names, titles, companies or groups and correct the fields.
CSV columns for first and last names take precedence over a combined name.


Every phone shows **Internal** (all enabled extensions) and **Contacts** (the
global phone book: all contacts without a section). The internal directory
uses `**101` to call extension `101`. TalkOps does not add a country code or
area code to an explicit internal number. The extension and SIP account
identifiers in the database stay unchanged. External contacts use national
format on the phone and can be dialed directly.

For an internal contact, enter `**101` in a contact number field or CSV file.
TalkOps stores the prefix and sends the same number to global and section
phonebooks. Do not convert an external number such as `+499543101` by removing
its country code. Correct an incorrectly stored contact to `**101` yourself.

**Sections** are additional phone books that appear only on selected phones –
e.g. *Family* only in the living room, *Suppliers* only in the office:

1. *Phone book → Sections*: add a section.
2. In the contact choose the section instead of *Global*.
3. On the phone's page tick up to three sections under *Phone book sections
   on this phone*, save, **Resync**.

A deleted section disappears with its contacts from the phones as well.

### Find, sort and filter contacts

The *Phone book* page loads all contacts. The browser sorts and filters
them, so each change shows at once.

- **Sort:** click the column title **Name**, **Company** or **Section**.
  A second click changes the order (ascending, descending). The arrow shows
  the current order. Contacts without a company are at the end of the
  company order. In the section order, the global phone book is first.
- **Filter:** a column with a filter has a funnel button. A colored dot
  shows an active filter.

  | Column | Filter |
  | --- | --- |
  | Work, Mobile, Other | All, with number or without number. |
  | Section | One or more phone books: *Global* and the sections. |

- **Search:** the search field finds text in the name, the company, the
  section name and the numbers. A search with digits only, for example
  `0951123`, also finds `+49 951 123…`.
- **Reset all filters** clears the filters and the search. The sort order
  does not change.

The page address contains the filters and the sort order. A reload or a
copied link thus shows the same list. A link from the call log or from the
active calls (`/phonebook?contact=<id>`) highlights the entry. When the
current filters hide the entry, the page replaces them with the section of
the entry.

The *Section* column and its filter are visible only when sections exist.
On a narrow screen, the *Other* column is not visible.

### Upgrade and call pickup

`**101` now calls extension `101`. It no longer picks up a ringing call.
Use `*8*101` for call pickup. After the update, resync all provisioned phones
and reload the remote phonebook. TalkOps updates the BLF pickup codes.
Update manually configured BLF keys, pickup codes and saved speed dials too.
Bare internal calls and the existing single-star call alias remain available.
Unknown explicit internal numbers return `404`; they do not use a trunk.

### Importing contacts (CSV)

*Phone book → Import*: choose a CSV file; TalkOps shows a preview right away
(new / unchanged / rows with errors and their line number), only **Import**
stores anything. The dialog offers the **sample file** for download
(`phonebook-sample.csv`):

```csv
Name,Company,Work,Mobile,Other,Section,First Name,Last Name
Erika Mustermann,Musterfirma GmbH,030 23125 101,0171 3920001,,,Erika,Mustermann
Max Mustermann,,,0171 3920002,030 23125 102,Family,Max,Mustermann
```

- **Delimiter** semicolon, comma or tab; encoding UTF-8 or Windows (Excel
  "CSV (comma delimited)") – both are detected.
- **Columns** are matched by their header name, in any order: *Name* (or
  *First name*/*Last name*, else *Company*), *Company*, *Work*, *Mobile*,
  *Other*/*Home*, *Section* (German headers work too). Exports from Outlook
  and Google Contacts work as they are.
- **Numbers** national or international; spaces, `-`, `/`, `.` and
  `+49 (0)89 …` are fine. Excel likes to show long numbers as `4.9171E+11` –
  format the column as *Text* first.
- **Section:** empty = the section chosen in the dialog (default *Global*);
  unknown sections are created.
- **Duplicates:** a contact with the same name in the same section is not
  created twice; with *Update existing contacts* its numbers are replaced by
  the ones from the file.

Up to 5000 rows per file; rows without a name or number are skipped.

## 6. Firmware

Download firmware from the Yealink support site (`.rom` or `.bin`), upload it
under **Phones → Firmware** for the matching model and **activate** it. Phones
update on their next resync. At most one image per model is active.

## Troubleshooting

- **Phone fetches nothing:** is port 8080 reachable from the phone network?
  The `talkops` container log shows `provisioning request from unknown phone`
  when the MAC address has not been added.
- **401 in the phone log:** wrong or regenerated credentials – update DHCP
  option 66 or the auto-provision settings. After 10 failed attempts TalkOps
  blocks the IP for 5 minutes.
- **BLF key stays dark:** the monitored extension needs at least one enabled
  device; run a resync after changing keys.
- **Check the configuration:** *Show configuration* on the phone page shows the
  generated file (it contains SIP passwords, every view is audited).

## Security

Provisioning uses HTTP on the LAN. The files contain SIP passwords, so run
TalkOps in a trusted network only, or behind the optional Caddy with HTTPS
(then use `https://…/provisioning`). **Generate new passwords** replaces the
provisioning and phone admin passwords.

## Check the result

Verify registration, a test call, assigned keys and the selected directories on the phone.

For failures, use [troubleshooting](troubleshooting.md). Preserve existing data and configuration during diagnosis.
