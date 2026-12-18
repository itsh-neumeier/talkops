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
}

/// Cells and handsets of a Gigaset system.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DectSystem {
    pub cells: Vec<Cell>,
    pub handsets: Vec<Handset>,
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
) -> Value {
    let empty = DectSystem::default();
    let dect = dect.unwrap_or(&empty);
    // Only handsets with a SIP account (an enabled device) or a removal request.
    let handsets: Vec<Value> = dect
        .handsets
        .iter()
        .filter_map(|h| {
            if !h.register {
                return Some(json!({"ipui": h.ipui, "register": false}));
            }
            let a = setup.accounts.iter().find(|a| a.index == h.account_index)?;
            Some(json!({
                "ipui": h.ipui, "register": true, "access_code": h.access_code,
                "username": a.username, "password": a.password, "display_name": a.display_name,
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
    json!({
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
    fn firmware_version_comes_from_the_file_name() {
        assert_eq!(
            firmware("https://pbx/fw/1/n670_V2.71.1_build42.bin").unwrap()["version"],
            "2.71.1"
        );
        assert!(firmware("https://pbx/fw/1/n670.bin").is_none());
    }
}
