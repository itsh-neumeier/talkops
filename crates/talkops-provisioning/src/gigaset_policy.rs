//! Documented Gigaset policies. The catalog excludes generated account identities.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};
pub type Values = BTreeMap<String, Option<String>>;
pub const MODELS: [&str; 4] = ["S700H", "R700H", "SL800H", "SL850H"];
pub const REDACTED: &str = "REDACTED";
#[derive(Deserialize, Serialize)]
pub struct Catalog {
    pub version: u16,
    pub parameters: Vec<Parameter>,
}
#[derive(Deserialize, Serialize)]
pub struct Parameter {
    pub scope: String,
    pub name: String,
    pub group: String,
    pub kind: String,
    pub secret: bool,
    pub max_length: usize,
    pub min_base: String,
    pub models: Vec<String>,
    pub tested: bool,
    pub source: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub min_length: Option<usize>,
    #[serde(default)]
    pub options: Vec<String>,
    pub index_min: Option<u16>,
    pub index_max: Option<u16>,
}
pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../presets/gigaset/settings.json"))
            .expect("embedded Gigaset catalog")
    })
}
pub fn parameter(scope: &str, name: &str) -> Option<&'static Parameter> {
    catalog().parameters.iter().find(|p| {
        if p.scope != scope {
            return false;
        }
        if p.name == name {
            return true;
        }
        let Some((before, after)) = p.name.split_once("{index}") else {
            return false;
        };
        name.strip_prefix(before)
            .and_then(|n| n.strip_suffix(after))
            .and_then(|i| i.parse::<u16>().ok())
            .is_some_and(|i| (p.index_min.unwrap_or(0)..=p.index_max.unwrap_or(0)).contains(&i))
    })
}
#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub base_firmware: String,
    pub base: Values,
    pub account_defaults: Values,
    pub handset_defaults: Values,
    pub models: BTreeMap<String, Values>,
    pub handsets: BTreeMap<String, Handset>,
    pub cells: BTreeMap<String, Values>,
    pub windows: Vec<Window>,
    pub update_windows: Vec<Window>,
    pub network: Option<Network>,
    pub ca_certificates: Vec<String>,
    pub client_certificate: Option<ClientCertificate>,
    pub security_profiles: Vec<SecurityProfile>,
    pub maintenance_armed: bool,
}
#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Handset {
    pub model: String,
    pub firmware: String,
    pub values: Values,
    pub account: Values,
    pub provisioning_window: u8,
    pub suota_window: u8,
}
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub slot: u8,
    pub enabled: bool,
    pub name: String,
    pub start: String,
    pub days: Vec<String>,
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub duration: u16,
    #[serde(default)]
    pub asset_id: Option<String>,
}
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub mode: String,
    pub address: String,
    pub netmask: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub vlan: Option<u16>,
    pub priority: u8,
}
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClientCertificate {
    pub certificate: String,
    pub key: String,
}
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityProfile {
    pub name: String,
    pub certificate_path: String,
    pub key_path: String,
    #[serde(default)]
    pub key_password: String,
    pub services: Vec<String>,
}
fn printable(v: &str, max: usize) -> bool {
    v.len() <= max
        && !v
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}
pub fn version(v: &str) -> Option<(u16, u16, u16)> {
    let mut parts = v.split('.');
    let result = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next().unwrap_or("0").parse().ok()?,
    );
    parts.next().is_none().then_some(result)
}
fn check_values(values: &Values, scope: &str, model: &str, firmware: &str) -> Result<(), String> {
    if values.len() > 512 {
        return Err("too many Gigaset parameters".into());
    }
    for (name, value) in values {
        let p = parameter(scope, name)
            .ok_or_else(|| format!("unsupported or managed Gigaset parameter: {name}"))?;
        let Some(value) = value else {
            continue;
        }; // Explicitly suppress an inherited value.
        if !printable(value, p.max_length)
            || p.min_length.is_some_and(|n| value.chars().count() < n)
        {
            return Err(format!("invalid length for {name}"));
        }
        if !p.models.is_empty() && !model.is_empty() && !p.models.iter().any(|m| m == model) {
            return Err(format!("{name} is unavailable on {model}"));
        }
        if let (Some(actual), Some(min)) = (version(firmware), version(&p.min_base)) {
            if actual < min {
                return Err(format!("{name} needs base firmware {}", p.min_base));
            }
        }
        if p.kind == "enum" && !p.options.iter().any(|s| s == value) {
            return Err(format!("invalid selection for {name}"));
        }
        if p.kind == "codecs" {
            let codecs: Vec<_> = value.split(',').collect();
            if codecs.is_empty()
                || codecs.len() > 4
                || codecs.iter().any(|c| !p.options.iter().any(|o| o == c))
                || codecs
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != codecs.len()
            {
                return Err(format!("invalid codec order for {name}"));
            }
        }
        if name == "handset_pin_code"
            && (value.len() != 4 || !value.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("handset PIN requires four digits".into());
        }
        if name == "provisioning_selected_days" {
            let days: Vec<_> = value.split(',').collect();
            if days.iter().any(|d| {
                ![
                    "monday",
                    "tuesday",
                    "wednesday",
                    "thursday",
                    "friday",
                    "saturday",
                    "sunday",
                    "daily",
                ]
                .contains(d)
            }) || days.iter().collect::<std::collections::BTreeSet<_>>().len() != days.len()
            {
                return Err("invalid handset provisioning days".into());
            }
        }
        if p.kind == "integer" {
            let n = value
                .parse::<i64>()
                .map_err(|_| format!("{name} requires an integer"))?;
            if p.min.is_some_and(|min| n < min) || p.max.is_some_and(|max| n > max) {
                return Err(format!("value outside range for {name}"));
            }
        }
        if name == "feature_key_pin"
            && value != "clear"
            && (!(4..=8).contains(&value.len()) || !value.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("feature key PIN must have 4-8 digits or clear".into());
        }
        if matches!(
            name.as_str(),
            "alarm_clock_time"
                | "time_control_suspend_start"
                | "time_control_suspend_stop"
                | "provisioning_time_frame_begin"
                | "provisioning_time_frame_end"
        ) && !valid_time(value, false)
        {
            return Err(format!("{name} requires HHMM"));
        }
    }
    Ok(())
}
fn valid_time(value: &str, colon: bool) -> bool {
    let v = if colon {
        value.replace(':', "")
    } else {
        value.to_owned()
    };
    v.len() == 4
        && v.bytes().all(|c| c.is_ascii_digit())
        && v[..2].parse::<u8>().is_ok_and(|v| v < 24)
        && v[2..].parse::<u8>().is_ok_and(|v| v < 60)
        && (!colon || value.len() == 5 && value.as_bytes()[2] == b':')
}
impl Policy {
    pub fn validate(&self, defaults: bool) -> Result<(), String> {
        if !self.base_firmware.is_empty() && version(&self.base_firmware).is_none() {
            return Err("base firmware requires major.minor.patch".into());
        }
        check_values(&self.base, "base", "", &self.base_firmware)?;
        check_values(&self.account_defaults, "account", "", &self.base_firmware)?;
        check_values(&self.handset_defaults, "handset", "", &self.base_firmware)?;
        for (model, values) in &self.models {
            if !MODELS.contains(&model.as_str()) {
                return Err("unsupported handset model".into());
            }
            check_values(values, "handset", model, &self.base_firmware)?;
        }
        for (ipui, h) in &self.handsets {
            if ipui.len() != 10
                || !ipui.bytes().all(|c| c.is_ascii_hexdigit())
                || ipui != &ipui.to_ascii_lowercase()
            {
                return Err("invalid policy IPUI".into());
            }
            if !MODELS.contains(&h.model.as_str()) || !printable(&h.firmware, 64) {
                return Err("select a supported handset model".into());
            }
            if h.provisioning_window > 2 || ![0, 1, 2, 255].contains(&h.suota_window) {
                return Err("invalid handset schedule".into());
            }
            check_values(&h.values, "handset", &h.model, &self.base_firmware)?;
            check_values(&h.account, "account", &h.model, &self.base_firmware)?;
        }
        for (mac, values) in &self.cells {
            if crate::normalize_mac(mac).as_ref() != Some(mac) {
                return Err("invalid policy cell MAC".into());
            }
            check_values(values, "cell", "", &self.base_firmware)?;
        }
        for (windows, updates) in [(&self.windows, false), (&self.update_windows, true)] {
            if windows.len() > 2 {
                return Err("at most two schedules".into());
            }
            let mut used = Vec::new();
            for w in windows {
                if !(1..=2).contains(&w.slot)
                    || used.contains(&w.slot)
                    || !printable(&w.name, 32)
                    || !valid_time(&w.start, true)
                    || w.days.is_empty()
                    || w.days.len() > 7
                    || w.days
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != w.days.len()
                    || w.days.iter().any(|d| {
                        !["mon", "tue", "wed", "thu", "fri", "sat", "sun"].contains(&d.as_str())
                    })
                    || updates && !(1..=1440).contains(&w.duration)
                {
                    return Err("invalid Gigaset schedule".into());
                }
                used.push(w.slot);
            }
        }
        let handset_features = !self.windows.is_empty()
            || !self.update_windows.is_empty()
            || self
                .handsets
                .values()
                .any(|h| h.provisioning_window > 0 || h.suota_window > 0);
        if handset_features && version(&self.base_firmware).is_none_or(|v| v < (2, 68, 0)) {
            return Err(
                "handset provisioning and SUOTA require confirmed base firmware 2.68 or newer"
                    .into(),
            );
        }
        for h in self.handsets.values() {
            if h.provisioning_window > 0
                && !self.windows.iter().any(|w| w.slot == h.provisioning_window)
                || [1, 2].contains(&h.suota_window)
                    && !self.update_windows.iter().any(|w| w.slot == h.suota_window)
            {
                return Err("handset references a missing schedule".into());
            }
            let merged = self.handset_values(h);
            check_values(&merged, "handset", &h.model, &self.base_firmware)?;
        }
        if let Some(n) = &self.network {
            if !["dhcp", "static"].contains(&n.mode.as_str())
                || n.priority > 7
                || n.vlan.is_some_and(|v| v > 4094)
                || n.dns.len() > 2
                || n.dns
                    .iter()
                    .any(|v| v.parse::<std::net::Ipv4Addr>().is_err())
            {
                return Err("invalid network policy".into());
            }
            if n.mode == "static"
                && [&n.address, &n.netmask, &n.gateway]
                    .iter()
                    .any(|v| v.parse::<std::net::Ipv4Addr>().is_err())
            {
                return Err("static network requires IPv4 address, netmask and gateway".into());
            }
        }
        if self.security_profiles.len() > 12 || self.ca_certificates.len() > 16 {
            return Err("too many certificate profiles".into());
        }
        let mut profile_names = std::collections::BTreeSet::new();
        let mut assigned_services = std::collections::BTreeSet::new();
        for p in &self.security_profiles {
            if !profile_names.insert(&p.name)
                || p.services.iter().any(|s| !assigned_services.insert(s))
            {
                return Err("duplicate TLS profile or service assignment".into());
            }
            if version(&self.base_firmware).is_none_or(|v| v < (2, 70, 0)) {
                return Err("service TLS profiles require base firmware 2.70 or newer".into());
            }
            if p.name.is_empty()
                || !printable(&p.name, 64)
                || !printable(&p.key_password, 128)
                || p.services.is_empty()
                || p.services.iter().any(|s| {
                    ![
                        "CPM",
                        "LDAP",
                        "Mosquitto",
                        "Provisioning",
                        "Sip",
                        "Swupdate",
                        "Syslog",
                        "WEB",
                        "XHTML",
                        "XML",
                        "XSI",
                    ]
                    .contains(&s.as_str())
                })
            {
                return Err("invalid TLS profile".into());
            }
            for path in [&p.certificate_path, &p.key_path] {
                if !path.is_empty()
                    && (!path.starts_with("/custom/")
                        || path.contains("..")
                        || !path
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c)))
                {
                    return Err("TLS files must be installed under /custom/ on the base".into());
                }
            }
            if p.certificate_path.is_empty() != p.key_path.is_empty() {
                return Err("TLS profile requires both local paths".into());
            }
        }
        if defaults
            && (!self.handsets.is_empty()
                || !self.cells.is_empty()
                || !self.windows.is_empty()
                || !self.update_windows.is_empty()
                || self.network.is_some()
                || !self.ca_certificates.is_empty()
                || self.client_certificate.is_some()
                || !self.security_profiles.is_empty()
                || self.maintenance_armed
                || self
                    .base
                    .keys()
                    .any(|k| parameter("base", k).is_some_and(|p| p.secret)))
        {
            return Err("tenant defaults cannot include identities, assets, schedules, maintenance or credentials".into());
        }
        Ok(())
    }
    pub fn inherit(&self, defaults: &Self) -> Self {
        let mut p = self.clone();
        for (dst, src) in [
            (&mut p.base, &defaults.base),
            (&mut p.account_defaults, &defaults.account_defaults),
            (&mut p.handset_defaults, &defaults.handset_defaults),
        ] {
            let mut merged = src.clone();
            merged.extend(dst.clone());
            *dst = merged;
        }
        for (model, values) in &defaults.models {
            let mut v = values.clone();
            v.extend(p.models.get(model).cloned().unwrap_or_default());
            p.models.insert(model.clone(), v);
        }
        p
    }
    pub fn handset_values(&self, h: &Handset) -> Values {
        let mut values = self.handset_defaults.clone();
        if let Some(v) = self.models.get(&h.model) {
            values.extend(v.clone());
        }
        values.extend(h.values.clone());
        values
    }
    /// Redact every secret, including TLS key passphrases. Values stay editable via sentinel preservation.
    pub fn redact(&mut self) {
        self.visit_values(|scope, name, value| {
            if parameter(scope, name).is_some_and(|p| p.secret) && value.is_some() {
                *value = Some(REDACTED.into());
            }
        });
        for p in &mut self.security_profiles {
            if !p.key_password.is_empty() {
                p.key_password = REDACTED.into();
            }
        }
    }
    fn visit_values(&mut self, mut f: impl FnMut(&str, &str, &mut Option<String>)) {
        for (scope, values) in [
            ("base", &mut self.base),
            ("account", &mut self.account_defaults),
            ("handset", &mut self.handset_defaults),
        ] {
            for (k, v) in values {
                f(scope, k, v);
            }
        }
        for values in self.models.values_mut() {
            for (k, v) in values {
                f("handset", k, v);
            }
        }
        for h in self.handsets.values_mut() {
            for (k, v) in &mut h.values {
                f("handset", k, v);
            }
            for (k, v) in &mut h.account {
                f("account", k, v);
            }
        }
    }
}
/// Keep only sentinel values at the same JSON path. A sentinel at a new path is invalid.
pub fn restore_secrets(
    next: &mut serde_json::Value,
    old: &serde_json::Value,
) -> Result<(), String> {
    if next.as_str() == Some(REDACTED) {
        if !old.is_string() || old.as_str() == Some(REDACTED) {
            return Err("secret has no stored value".into());
        }
        *next = old.clone();
    } else if let Some(object) = next.as_object_mut() {
        for (k, v) in object {
            restore_secrets(v, &old[k])?;
        }
    } else if let Some(array) = next.as_array_mut() {
        for (i, v) in array.iter_mut().enumerate() {
            let previous = if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                old.as_array()
                    .and_then(|a| a.iter().find(|p| p["name"].as_str() == Some(name)))
                    .unwrap_or(&serde_json::Value::Null)
            } else {
                &old[i]
            };
            restore_secrets(v, previous)?;
        }
    }
    Ok(())
}
pub fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
pub fn params(values: &BTreeMap<String, String>) -> String {
    values
        .iter()
        .map(|(k, v)| {
            format!(
                "    <param name=\"{}\" value=\"{}\"/>\n",
                escape(k),
                escape(v)
            )
        })
        .collect()
}
pub fn handset_xml(values: &Values) -> String {
    let values = values
        .iter()
        .filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<provisioning version=\"1.0\" productID=\"Gsdecthx\">\n  <nvm>\n{}  </nvm>\n</provisioning>\n",
        params(&values)
    )
}
/// Replace only top-level NVM values; registration remains the last NVM operation.
pub fn overlay(
    xml: &str,
    values: &BTreeMap<String, String>,
    operations: &str,
    custom: &str,
) -> Result<String, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let nvm = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("nvm"))
        .ok_or("Gigaset template has no nvm")?;
    let mut edits = Vec::new();
    for n in nvm.children().filter(|n| n.has_tag_name("param")) {
        if n.attribute("name").is_some_and(|k| values.contains_key(k)) {
            edits.push((n.range(), String::new()));
        }
    }
    let insert = nvm
        .children()
        .find(|n| n.has_tag_name("oper") && n.attribute("name") == Some("update_dm"))
        .map_or_else(
            || {
                xml[..nvm.range().end]
                    .rfind("</nvm>")
                    .unwrap_or(nvm.range().end)
            },
            |n| n.range().start,
        );
    edits.push((insert..insert, format!("{}{}", params(values), operations)));
    if !custom.is_empty() {
        let at = xml
            .rfind("</provisioning>")
            .ok_or("missing provisioning root")?;
        edits.push((at..at, format!("  <custom>\n{custom}  </custom>\n")));
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut result = xml.to_owned();
    for (range, replacement) in edits {
        result.replace_range(range, &replacement);
    }
    roxmltree::Document::parse(&result).map_err(|e| e.to_string())?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn catalog_and_managed_boundaries() {
        let mut keys = std::collections::BTreeSet::new();
        for p in &catalog().parameters {
            assert!(keys.insert((&p.scope, &p.name)));
            assert!(p.source.starts_with("https://pro-wiki.gigaset.com/"));
            if p.kind == "enum" {
                assert!(!p.options.is_empty());
            }
        }
        assert!(parameter("base", "SipProvider.0.TransportProtocol").is_some());
        assert!(parameter("base", "SipProvider.20.TransportProtocol").is_none());
        for key in [
            "SipProvider.0.Domain",
            "Security.global.HTTPAuthPassword",
            "SipAccount.{ipui}.AuthPassword",
            "vdm.localpbx.mode",
        ] {
            assert!(parameter("base", key).is_none());
        }
        assert!(parameter("account", "SipAccount.{ipui}.AuthPassword").is_none());
        assert!(parameter("handset", "handset_pin_code").unwrap().secret);
    }
    #[test]
    fn inheritance_validation_and_secret_redaction() {
        let defaults:Policy=serde_json::from_value(json!({"handset_defaults":{"languages_value":"1","large_font_active":"1"},"models":{"S700H":{"handset_earpiece_vol_value":"60"}}})).unwrap();
        let mut own:Policy=serde_json::from_value(json!({"base_firmware":"2.71.1","handsets":{"029e74a599":{"model":"S700H","values":{"languages_value":"0","large_font_active":null,"feature_key_pin":"1947"}}}})).unwrap();
        let resolved = own.inherit(&defaults);
        resolved.validate(false).unwrap();
        let h = &resolved.handsets["029e74a599"];
        let values = resolved.handset_values(h);
        assert_eq!(values["languages_value"], Some("0".into()));
        assert_eq!(values["handset_earpiece_vol_value"], Some("60".into()));
        assert_eq!(values["large_font_active"], None);
        let xml = handset_xml(&values);
        assert!(xml.contains("Gsdecthx"));
        assert!(!xml.contains("large_font_active"));
        own.redact();
        assert_eq!(
            own.handsets["029e74a599"].values["feature_key_pin"],
            Some(REDACTED.into())
        );
        let mut doc = serde_json::to_value(&own).unwrap();
        restore_secrets(&mut doc, &serde_json::to_value(resolved).unwrap()).unwrap();
        assert_eq!(
            doc["handsets"]["029e74a599"]["values"]["feature_key_pin"],
            "1947"
        );
        own.handsets
            .get_mut("029e74a599")
            .unwrap()
            .values
            .insert("handset_speaker_vol_value".into(), Some("101".into()));
        assert!(own.validate(false).is_err());
        assert_eq!(version("2.71.1"), Some((2, 71, 1)));
        assert_eq!(version("2.71.1.9"), None);
    }
    #[test]
    fn xml_escaping_and_registration_last() {
        let xml = r#"<provisioning><nvm><param name="WebUI.1.Language" value="en-bt"/><oper name="add_hs" value="abc"/><oper name="update_dm" value="local"><param name="RegStart" value="1"/></oper></nvm></provisioning>"#;
        let values = BTreeMap::from([
            ("WebUI.1.Language".into(), "de-de".into()),
            ("LDAPDir.0.BaseDN".into(), "a<&\"b".into()),
        ]);
        let result = overlay(xml, &values, "<oper name=\"set_uci\"/>", "").unwrap();
        let doc = roxmltree::Document::parse(&result).unwrap();
        assert_eq!(
            doc.descendants()
                .filter(|n| n.attribute("name") == Some("WebUI.1.Language"))
                .count(),
            1
        );
        assert_eq!(
            doc.descendants()
                .find(|n| n.attribute("name") == Some("LDAPDir.0.BaseDN"))
                .unwrap()
                .attribute("value"),
            Some("a<&\"b")
        );
        let nvm = doc.descendants().find(|n| n.has_tag_name("nvm")).unwrap();
        assert_eq!(
            nvm.children()
                .rfind(|n| n.is_element())
                .unwrap()
                .attribute("name"),
            Some("update_dm")
        );
    }
    #[test]
    fn schedules_capabilities_and_invalid_parameters() {
        for value in [
            json!({"base":{"SipAccount.abc.AuthPassword":"secret"}}),
            json!({"handset_defaults":{"languages_value":"24"}}),
            json!({"handset_defaults":{"alarm_clock_time":"2460"}}),
            json!({"handset_defaults":{"feature_key_pin":"123"}}),
            json!({"base":{"SipProvider.0.ActiveCodecs":"9,9"}}),
            json!({"base_firmware":"2.67","windows":[{"slot":1,"enabled":true,"name":"test","start":"03:00","days":["mon"]}]}),
        ] {
            let p: Policy = serde_json::from_value(value).unwrap();
            assert!(p.validate(false).is_err());
        }
        let p: Policy =
            serde_json::from_value(json!({"models":{"SL800H":{"led_torch_visible":"1"}}})).unwrap();
        assert!(p.validate(false).is_err());
        let mut next = json!({"base":{"WebUIAccounts.1.Password":"REDACTED"}});
        assert!(restore_secrets(&mut next, &json!({})).is_err());
    }
}
