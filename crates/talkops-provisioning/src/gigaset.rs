//! Gigaset PRO DECT systems (N670 IP PRO, ADR 0054): handsets registered by
//! IPUI and the base stations of a mini-multicell. The DECT manager fetches
//! one provisioning file (`<MAC>.xml`, format 1.1) for the whole system.
use crate::model::{AccountCodecs, PhoneSetup, Provisioning};
use serde::Serialize;
use serde_json::{Value, json};

/// A base station of the system.
#[derive(Debug, Clone, Serialize)]
pub struct Cell {
    /// 12 lowercase hexadecimal digits.
    pub mac: String,
    pub name: String,
    /// The DECT manager (integrator + DECT manager + base).
    pub manager: bool,
    pub cluster: u8,
    pub sync_level: u8,
    pub sync_lan_master: bool,
    pub active: bool,
}

/// Registration data of the handset that uses account `account_index`.
#[derive(Debug, Clone, Serialize)]
pub struct Handset {
    pub account_index: u16,
    /// 10 lowercase hexadecimal digits.
    pub ipui: String,
    /// 1-4 digits.
    pub access_code: String,
    /// `false` asks the base to remove the handset.
    pub register: bool,
    /// Phone book name and LDAP login of the handset (ADR 0062).
    pub phonebook: HandsetPhonebook,
}

/// Phone book of a handset that the base reads from TalkOps with LDAP.
#[derive(Clone, Default, Serialize)]
pub struct HandsetPhonebook {
    /// Up to 20 characters; empty: the default name.
    pub name: String,
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for HandsetPhonebook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandsetPhonebook")
            .field("name", &self.name)
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// Separate phone books for the handsets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum HandsetPhonebooks {
    /// Never used: the file does not touch the LDAP settings of the base.
    #[default]
    Unused,
    /// Switched off again: the file resets the LDAP settings.
    Off,
    /// The base reads them from the TalkOps LDAP listener on this port.
    Ldap { port: u16 },
}

/// LDAP directories of a base.
const LDAP_SLOTS: usize = 10;
/// Number of the first LDAP directory in `hs.<ipui>.AutoLookupDir`.
const LDAP_DIRECTORY: usize = 10;
/// Search base of the TalkOps LDAP listener.
pub const LDAP_BASE_DN: &str = "dc=talkops";

/// `x` of `Netdir.<x>.Activated` for an LDAP directory.
fn ldap_netdir(slot: usize) -> usize {
    if slot == 0 { 0 } else { slot + 6 }
}

/// Names of the LDAP directories. Directory 0 has the default name. Each other
/// name needs its own directory, because the base has no name for each handset.
fn ldap_names<'a>(default: &'a str, handsets: &'a [Handset]) -> Vec<&'a str> {
    let mut names = vec![default];
    for h in handsets.iter().filter(|h| h.register) {
        let name = h.phonebook.name.as_str();
        if !name.is_empty() && !names.contains(&name) && names.len() < LDAP_SLOTS {
            names.push(name);
        }
    }
    names
}

/// Cells and handsets of a Gigaset system.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DectSystem {
    pub cells: Vec<Cell>,
    pub handsets: Vec<Handset>,
    /// SIP account of the base itself. It makes the base reachable for
    /// `check-sync` before the first handset has a SIP account.
    pub sync_account: Option<SyncAccount>,
    /// UNIX time of the last handset change. The registration window of the
    /// base opens at this time for [`REGISTRATION_WINDOW_SECS`].
    pub registration_start: Option<i64>,
    /// Role "All in one + internal telephony" (ADR 0060): the base has
    /// separate SIP accounts and assigns handsets to them.
    pub internal_telephony: bool,
    pub phonebooks: HandsetPhonebooks,
}

/// SIP accounts of a base with internal telephony.
const TRUNKS: u16 = 8;
/// Gigaset does not add an account with a longer name.
const TRUNK_NAME_BYTES: usize = 15;

/// SIP account ID (`trunk_0000` to `trunk_0007`) of account 1 to 8.
pub fn trunk_id(account_index: u16) -> Option<String> {
    (1..=TRUNKS)
        .contains(&account_index)
        .then(|| format!("trunk_{:04}", account_index - 1))
}

/// The name cut to [`TRUNK_NAME_BYTES`] at a character boundary.
fn trunk_name(name: &str) -> &str {
    let name = name.trim();
    let mut end = name.len().min(TRUNK_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].trim_end()
}

/// SIP account for provisioning (`set_sip_acc`).
#[derive(Clone, Serialize)]
pub struct SyncAccount {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for SyncAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncAccount")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// The base accepts new handsets for this time after a change in TalkOps.
const REGISTRATION_WINDOW_SECS: u32 = 900;

/// The base loads its file at least once a day.
const PERIOD_SECS: u32 = 86_400;

/// Tone scheme of the country of a time zone; `None` keeps the setting.
fn tone_scheme(timezone: &str) -> Option<&'static str> {
    Some(match timezone {
        "Europe/Berlin" | "Europe/Busingen" => "Germany",
        "Europe/Vienna" => "Austria",
        "Europe/Zurich" => "Switzerland",
        "Europe/Brussels" => "Belgium",
        "Europe/Prague" => "Czech",
        "Europe/Copenhagen" => "Denmark",
        "Europe/Helsinki" => "Finland",
        "Europe/Paris" => "France",
        "Europe/Athens" => "Greece",
        "Europe/Rome" => "Italy",
        "Europe/Amsterdam" => "Netherlands",
        "Europe/Oslo" => "Norway",
        "Europe/Warsaw" => "Poland",
        "Europe/Lisbon" => "Portugal",
        "Europe/Bratislava" => "Slovakia",
        "Europe/Ljubljana" => "Slovenia",
        "Europe/Madrid" => "Spain",
        "Europe/Stockholm" => "Sweden",
        "Europe/Istanbul" => "Turkey",
        "Europe/London" => "UK",
        _ => return None,
    })
}

/// Gigaset codec IDs: G.722, G.711 A-law, G.711 µ-law. TalkOps does not
/// offer G.729.
const PROFILE_CODECS: &str = "9,8,0";

fn ipui_ok(ipui: &str) -> bool {
    ipui.len() == 10
        && ipui
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Checks the system against the model limits before rendering.
pub fn validate(
    setup: &PhoneSetup<'_>,
    dect: Option<&DectSystem>,
    max_cells: u16,
) -> Result<(), String> {
    let Some(dect) = dect else {
        return Ok(());
    };
    if dect.cells.len() > usize::from(max_cells.max(1)) {
        return Err(format!(
            "the system supports at most {} base stations",
            max_cells.max(1)
        ));
    }
    if !dect.cells.is_empty() && dect.cells.iter().filter(|c| c.manager).count() != 1 {
        return Err("exactly one base station must be the DECT manager".into());
    }
    for (i, c) in dect.cells.iter().enumerate() {
        if c.mac.len() != 12
            || !c.mac.bytes().all(|b| b.is_ascii_hexdigit())
            || dect.cells[..i].iter().any(|o| o.mac == c.mac)
            || !(1..=10).contains(&c.cluster)
            || c.sync_level > 15
        {
            return Err(format!("invalid base station {}", c.mac));
        }
    }
    if dect.internal_telephony {
        if dect.cells.len() > 1 {
            return Err("a base with internal telephony cannot have more base stations".into());
        }
        if dect
            .handsets
            .iter()
            .any(|h| trunk_id(h.account_index).is_none())
        {
            return Err(format!(
                "a base with internal telephony supports only accounts 1 to {TRUNKS}"
            ));
        }
    }
    if dect.handsets.len() > usize::from(setup.model.accounts) {
        return Err(format!(
            "the system supports at most {} handsets",
            setup.model.accounts
        ));
    }
    for (i, h) in dect.handsets.iter().enumerate() {
        if !ipui_ok(&h.ipui)
            // A preview replaces the code with `REDACTED`.
            || h.access_code != "REDACTED"
                && (h.access_code.is_empty()
                    || h.access_code.len() > 4
                    || !h.access_code.bytes().all(|b| b.is_ascii_digit()))
            || dect.handsets[..i].iter().any(|o| o.ipui == h.ipui)
        {
            return Err(format!("invalid handset {}", h.ipui));
        }
    }
    Ok(())
}

/// Template context `gigaset` for the provisioning file.
pub fn context(
    setup: &PhoneSetup<'_>,
    dect: Option<&DectSystem>,
    provisioning: &Provisioning,
    directory_url: &str,
    timezone: &str,
    language: &str,
) -> Value {
    let empty = DectSystem::default();
    let dect = dect.unwrap_or(&empty);
    let internal = dect.internal_telephony;
    let book_name = if language == "de" {
        "Telefonbuch"
    } else {
        "Phone book"
    };
    let ldap_port = match dect.phonebooks {
        HandsetPhonebooks::Ldap { port } => Some(port),
        _ => None,
    };
    let names = ldap_names(book_name, &dect.handsets);
    // Only handsets with a SIP account (an enabled device) or a removal request.
    let handsets: Vec<Value> = dect
        .handsets
        .iter()
        .filter_map(|h| {
            let trunk = trunk_id(h.account_index).filter(|_| internal);
            if !h.register {
                return Some(json!({"ipui": h.ipui, "register": false, "trunk": trunk}));
            }
            let a = setup.accounts.iter().find(|a| a.index == h.account_index)?;
            // Without a free directory the handset uses the one with the default
            // name; its contacts depend on the login only.
            let slot = names
                .iter()
                .position(|n| *n == h.phonebook.name)
                .unwrap_or_default();
            Some(json!({
                "ipui": h.ipui, "register": true, "access_code": h.access_code,
                "username": a.username, "password": a.password, "display_name": a.display_name,
                "trunk": trunk,
                "trunk_name": match trunk_name(&a.display_name) {
                    "" => trunk_name(&a.username),
                    name => name,
                },
                "internal_number": 10 + h.account_index,
                "ldap": ldap_port.map(|_| json!({
                    "id": slot,
                    "directory": LDAP_DIRECTORY + slot,
                    "username": h.phonebook.username,
                    "password": h.phonebook.password,
                })),
            }))
        })
        .collect();
    // A single cell needs no base list.
    let cells: Vec<Value> = if dect.cells.len() > 1 {
        dect.cells
            .iter()
            .map(|c| {
                json!({
                    "mac": c.mac.to_ascii_uppercase(), "name": c.name, "manager": c.manager,
                    "cluster": c.cluster, "sync_level": c.sync_level,
                    "sync_lan_master": u8::from(c.sync_lan_master), "active": u8::from(c.active),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let codecs = setup
        .accounts
        .iter()
        .any(|a| a.codecs == AccountCodecs::Profiles)
        .then_some(PROFILE_CODECS);
    // Without a handset to register the window stays closed.
    let registration = dect
        .registration_start
        .filter(|_| handsets.iter().any(|h| h["register"] == true))
        .map(|start| json!({"start": start, "duration": REGISTRATION_WINDOW_SECS}));
    let ldap_directories: Vec<Value> = (0..LDAP_SLOTS)
        .map(|slot| {
            json!({
                "id": slot,
                "netdir": ldap_netdir(slot),
                "name": names.get(slot).filter(|_| ldap_port.is_some()),
            })
        })
        .collect();
    json!({
        "ldap_port": ldap_port,
        "ldap_base_dn": LDAP_BASE_DN,
        "ldap_directories": (dect.phonebooks != HandsetPhonebooks::Unused)
            .then_some(ldap_directories),
        "sync_account": dect.sync_account,
        "registration": registration,
        "period": PERIOD_SECS,
        "tone_scheme": tone_scheme(timezone),
        "web_language": if language == "de" { "de-de" } else { "en-bt" },
        "handsets": handsets,
        "cells": cells,
        "sip_host": setup.sip_host,
        "sip_port": setup.sip_port,
        "codecs": codecs,
        "timezone": timezone,
        // The URL ends in a slash (it is a directory) and stays free of
        // credentials: the base has separate fields.
        "provisioning_server": format!("{}/", provisioning.base_url.trim_end_matches('/')),
        "directory_url": directory_url,
        "internal_url": format!("{}/i", directory_url.trim_end_matches('/')),
        "internal_name": if language == "de" { "Intern" } else { "Internal" },
        "central_book_url": format!("{}/phonebook.xml", directory_url.trim_end_matches('/')),
        "central_book_name": book_name,
        "http_username": provisioning.username,
        "http_password": provisioning.password,
        "firmware": setup.firmware_url.as_deref().and_then(firmware),
    })
}

/// `<file version url>` of the firmware section. Gigaset needs the version;
/// TalkOps reads it from the file name, such as `n670_2.71.1.bin`. A file
/// name without a version skips the firmware section.
fn firmware(url: &str) -> Option<Value> {
    let name = url.rsplit('/').next()?;
    let version = name
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|part| part.trim_matches('.'))
        .find(|part| part.split('.').count() >= 3 && part.split('.').all(|n| !n.is_empty()))?;
    Some(json!({"version": version, "url": url}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trunk_ids_and_names_keep_the_gigaset_limits() {
        assert_eq!(trunk_id(0), None);
        assert_eq!(trunk_id(1).as_deref(), Some("trunk_0000"));
        assert_eq!(trunk_id(8).as_deref(), Some("trunk_0007"));
        assert_eq!(trunk_id(9), None);
        assert_eq!(trunk_name(" Reception "), "Reception");
        assert_eq!(trunk_name("Familie Mustermann"), "Familie Musterm");
        // The limit does not split a character.
        assert_eq!(trunk_name("Wohnung oben Tür"), "Wohnung oben T");
    }

    #[test]
    fn sync_account_debug_hides_the_password() {
        let account = SyncAccount {
            username: "dect-1".into(),
            password: "secret".into(),
        };
        assert!(!format!("{account:?}").contains("secret"));
    }

    #[test]
    fn firmware_version_comes_from_the_file_name() {
        assert_eq!(
            firmware("https://pbx/fw/1/n670_V2.71.1_build42.bin").unwrap()["version"],
            "2.71.1"
        );
        assert!(firmware("https://pbx/fw/1/n670.bin").is_none());
    }
}
