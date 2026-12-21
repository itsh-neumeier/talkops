//! Editable voicemail control: menu keys, prompt texts and voices per
//! language, and what is announced about a message's caller.
//!
//! The menu structure is fixed (main menu, message menu); every key can be
//! moved and every voicemail prompt reworded. Menu prompts are templates
//! whose `{placeholders}` name the keys, so moving a key also changes what
//! the prompt says. Stored per tenant in `tenant_settings.voicemail_config`.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;

use crate::error::{CoreError, CoreResult};
use crate::prompts;
use crate::tenant::TenantId;

/// Job: render the prompts a tenant changed (texts, voice); payload `{}`.
pub const JOB_TTS_PROMPTS: &str = "tts_prompts";
/// Job: render a message's caller announcement; payload [MessageInfoJob].
pub const JOB_TTS_MESSAGE_INFO: &str = "tts_message_info";

/// Keys of the two menus (`0`-`9`, `*`, `#`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct MenuKeys {
    /// Main menu: listen to messages.
    pub listen: String,
    /// Main menu: record the greeting.
    pub greeting: String,
    /// Main menu: hang up.
    pub exit: String,
    /// Message menu: play again.
    pub repeat: String,
    pub delete: String,
    pub save: String,
    /// Message menu: next message (keeps it as heard).
    pub next: String,
}

impl Default for MenuKeys {
    fn default() -> Self {
        Self {
            listen: "1".into(),
            greeting: "5".into(),
            exit: "*".into(),
            repeat: "1".into(),
            delete: "7".into(),
            save: "9".into(),
            next: "#".into(),
        }
    }
}

impl MenuKeys {
    pub fn main(&self) -> [(&'static str, &str); 3] {
        [
            ("listen", &self.listen),
            ("greeting", &self.greeting),
            ("exit", &self.exit),
        ]
    }

    pub fn message(&self) -> [(&'static str, &str); 4] {
        [
            ("repeat", &self.repeat),
            ("delete", &self.delete),
            ("save", &self.save),
            ("next", &self.next),
        ]
    }
}

/// What is said about the caller before a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct Announce {
    /// Name from the phone book or the extension list.
    pub name: bool,
    /// The number, digit by digit in groups.
    pub number: bool,
    /// When the message came in.
    pub date: bool,
    /// The name the provider sent, if the phone book knows none.
    pub cnam: bool,
}

impl Default for Announce {
    fn default() -> Self {
        Self {
            name: true,
            number: true,
            date: true,
            cnam: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct VoicemailConfig {
    pub keys: MenuKeys,
    /// Reworded prompts: language → prompt key → text.
    pub texts: BTreeMap<String, BTreeMap<String, String>>,
    /// Voice per language (see [crate::audio::VOICES]); default voice 1.
    pub voices: BTreeMap<String, i16>,
    /// Absolute speed overrides: language → prompt key → speed factor.
    /// `vm_numbers` controls the spoken numbers in prompt sequences.
    pub speeds: BTreeMap<String, BTreeMap<String, f64>>,
    pub announce: Announce,
}

/// Prompts that can be reworded, with the placeholders they understand.
pub const EDITABLE: &[(&str, &[&str])] = &[
    ("vm_greeting_default", &[]),
    ("vm_saved", &[]),
    ("vm_enter_box", &[]),
    ("vm_enter_pin", &[]),
    ("vm_login_failed", &[]),
    ("vm_you_have", &[]),
    ("vm_no_new_messages", &[]),
    ("vm_one_new_message", &[]),
    ("vm_new_messages", &[]),
    ("vm_of", &[]),
    ("vm_and", &[]),
    ("vm_one_saved_message", &[]),
    ("vm_saved_messages", &[]),
    ("vm_main_menu", &["listen", "greeting", "exit"]),
    ("vm_message", &[]),
    ("vm_message_menu", &["repeat", "delete", "save", "next"]),
    ("vm_info_caller", &["caller"]),
    ("vm_info_date", &["date"]),
    ("vm_deleted", &[]),
    ("vm_message_saved", &[]),
    ("vm_no_more_messages", &[]),
    ("vm_record_greeting", &[]),
    ("vm_greeting_saved", &[]),
    ("vm_invalid", &[]),
    ("vm_goodbye", &[]),
];

/// Prompts of earlier releases. Stored texts and speeds for them are
/// accepted and dropped, so an old configuration can still be saved.
const RETIRED: &[&str] = &["vm_messages_are", "vm_one_of", "vm_messages_is", "vm_new"];

/// Message counts that are spoken as one rendered sentence. The voice puts
/// the number into context, which is easier to understand than single clips.
pub const COUNT_PHRASES: std::ops::RangeInclusive<u32> = 2..=prompts::MAX_NUMBER;

/// Sentences that announce a number of messages (see [`COUNT_PHRASES`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountPhrase {
    /// "You have, 2, new messages."
    New,
    /// "You have, 2, saved messages."
    Saved,
    /// "and, 2, saved messages." after the new messages.
    AndSaved,
}

impl CountPhrase {
    pub const ALL: [Self; 3] = [Self::New, Self::Saved, Self::AndSaved];

    /// Prompts before and after the number.
    pub fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::New => ("vm_you_have", "vm_new_messages"),
            Self::Saved => ("vm_you_have", "vm_saved_messages"),
            Self::AndSaved => ("vm_and", "vm_saved_messages"),
        }
    }

    /// File name prefix of the rendered sentence.
    pub fn key(self, n: u32) -> String {
        match self {
            Self::New => format!("vm_count_new_{n}"),
            Self::Saved => format!("vm_count_saved_{n}"),
            Self::AndSaved => format!("vm_count_and_saved_{n}"),
        }
    }
}

const MAX_TEXT: usize = 500;

fn valid_key(k: &str) -> bool {
    k.len() == 1
        && k.chars()
            .all(|c| c.is_ascii_digit() || c == '*' || c == '#')
}

/// `{name}` placeholders in a text.
fn placeholders(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        out.push(&rest[start + 1..start + end]);
        rest = &rest[start + end + 1..];
    }
    out
}

impl VoicemailConfig {
    /// Checks keys (single key, unique per menu), texts and voices.
    pub fn validate(&self) -> CoreResult<()> {
        let bad = |m: &str| Err(CoreError::Validation(m.into()));
        for menu in [&self.keys.main()[..], &self.keys.message()[..]] {
            let mut seen = Vec::new();
            for (_, key) in menu {
                if !valid_key(key) {
                    return bad("menu keys must be 0-9, * or #");
                }
                if seen.contains(key) {
                    return bad("a key is used twice in the same menu");
                }
                seen.push(*key);
            }
        }
        for (lang, texts) in &self.texts {
            if !prompts::LANGUAGES.contains(&lang.as_str()) {
                return bad("unknown language");
            }
            for (key, text) in texts {
                if RETIRED.contains(&key.as_str()) {
                    continue;
                }
                let Some((_, allowed)) = EDITABLE.iter().find(|(k, _)| k == key) else {
                    return bad("this prompt cannot be changed");
                };
                if text.trim().is_empty()
                    || text.chars().count() > MAX_TEXT
                    || text.chars().any(char::is_control)
                {
                    return bad("prompt texts: 1 to 500 characters on one line");
                }
                if placeholders(text).iter().any(|p| !allowed.contains(p)) {
                    return bad("unknown placeholder in a prompt text");
                }
                crate::speech::segments(text, 1.0)?;
            }
        }
        for (lang, voice) in &self.voices {
            if !crate::audio::VOICES
                .iter()
                .any(|v| v.language == lang && v.voice == *voice)
            {
                return bad("unknown voice");
            }
        }
        for (lang, speeds) in &self.speeds {
            if !prompts::LANGUAGES.contains(&lang.as_str()) {
                return bad("unknown language");
            }
            for (key, speed) in speeds {
                if RETIRED.contains(&key.as_str()) {
                    continue;
                }
                if key != "vm_numbers" && !EDITABLE.iter().any(|(k, _)| k == key) {
                    return bad("this prompt speed cannot be changed");
                }
                crate::speech::validate_speed(*speed)?;
            }
        }
        Ok(())
    }

    /// Drops texts equal to the default (keeps the stored config small).
    pub fn normalized(mut self) -> Self {
        self.drop_retired();
        for (lang, texts) in &mut self.texts {
            texts.retain(|key, text| {
                *text = text.trim().to_owned();
                prompts::template(key, lang).as_deref() != Some(text.as_str())
            });
        }
        self.texts.retain(|_, t| !t.is_empty());
        self.voices.retain(|_, v| *v != 1);
        self.speeds.retain(|_, speeds| !speeds.is_empty());
        self
    }

    fn drop_retired(&mut self) {
        for texts in self.texts.values_mut() {
            texts.retain(|key, _| !RETIRED.contains(&key.as_str()));
        }
        for speeds in self.speeds.values_mut() {
            speeds.retain(|key, _| !RETIRED.contains(&key.as_str()));
        }
    }

    /// The Piper voice model for a language.
    pub fn voice_model(&self, lang: &str) -> &'static str {
        let lang = prompts::language(lang);
        crate::audio::voice(lang, self.voices.get(lang).copied().unwrap_or(1)).model
    }

    /// Text of a prompt in `lang` (reworded or default), keys filled in.
    pub fn text(&self, key: &str, lang: &str) -> Option<String> {
        let lang = prompts::language(lang);
        let template = match self.texts.get(lang).and_then(|t| t.get(key)) {
            Some(t) => t.clone(),
            None => prompts::template(key, lang)?.into_owned(),
        };
        Some(fill_keys(&template, &self.keys, lang))
    }

    /// Prompt overrides take precedence over the box speed. Inline tags
    /// remain absolute overrides inside the selected prompt.
    pub fn rendered_text(&self, key: &str, lang: &str, box_speed: f64) -> Option<String> {
        let speed = self.speed(key, lang, box_speed);
        crate::speech::with_speed(&self.text(key, lang)?, speed).ok()
    }

    /// Text of a whole count sentence, built from the (reworded) prompts.
    /// Commas set the number apart. Prompts with different speeds stay
    /// separate speech segments. `None` outside of [`COUNT_PHRASES`].
    pub fn count_text(
        &self,
        phrase: CountPhrase,
        n: u32,
        lang: &str,
        box_speed: f64,
    ) -> Option<String> {
        if !COUNT_PHRASES.contains(&n) {
            return None;
        }
        let (before, after) = phrase.parts();
        let number = format!("n{n}");
        let keys = [before, number.as_str(), after];
        let speeds = keys.map(|k| self.speed(k, lang, box_speed));
        let mut texts = Vec::with_capacity(keys.len());
        for key in keys {
            texts.push(self.text(key, lang)?);
        }
        let uniform = speeds.iter().all(|s| *s == speeds[0]);
        if uniform && !texts.iter().any(|t| t.contains('<')) {
            let before = texts[0].trim_end_matches([',', ' ']);
            let text = format!("{before}, {}, {}", texts[1], texts[2]);
            return crate::speech::with_speed(&text, speeds[0]).ok();
        }
        texts
            .iter()
            .zip(speeds)
            .map(|(text, speed)| crate::speech::with_speed(text, speed).ok())
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join(" "))
    }

    /// File of a count sentence in the sounds volume.
    pub fn count_path(
        &self,
        sounds_dir: &std::path::Path,
        phrase: CountPhrase,
        n: u32,
        lang: &str,
        box_speed: f64,
    ) -> Option<std::path::PathBuf> {
        let text = self.count_text(phrase, n, lang, box_speed)?;
        Some(prompts::path_for(
            sounds_dir,
            &phrase.key(n),
            lang,
            self.voice_model(lang),
            &text,
        ))
    }

    /// Speed of a prompt: its override or the speed of the box.
    fn speed(&self, key: &str, lang: &str, box_speed: f64) -> f64 {
        let speed_key = if key.starts_with('n') && key[1..].parse::<u32>().is_ok() {
            "vm_numbers"
        } else {
            key
        };
        self.speeds
            .get(prompts::language(lang))
            .and_then(|s| s.get(speed_key))
            .copied()
            .unwrap_or(box_speed)
    }
}

/// How a key is spoken: German "die 1", "die Stern-Taste"; English "1", "star".
pub fn spoken_key(key: &str, lang: &str) -> String {
    match (prompts::language(lang), key) {
        ("en", "*") => "star".into(),
        ("en", "#") => "pound".into(),
        ("en", k) => k.into(),
        (_, "*") => "die Stern-Taste".into(),
        (_, "#") => "die Raute-Taste".into(),
        (_, k) => format!("die {k}"),
    }
}

/// Replaces `{listen}`, `{delete}`, … with the spoken keys.
pub fn fill_keys(template: &str, keys: &MenuKeys, lang: &str) -> String {
    let mut text = template.to_owned();
    for (name, key) in keys.main().into_iter().chain(keys.message()) {
        text = text.replace(&format!("{{{name}}}"), &spoken_key(key, lang));
    }
    text
}

pub async fn get<'e>(db: impl PgExecutor<'e>, tenant: TenantId) -> CoreResult<VoicemailConfig> {
    let value: serde_json::Value =
        sqlx::query_scalar("SELECT voicemail_config FROM tenant_settings WHERE tenant_id = $1")
            .bind(tenant)
            .fetch_one(db)
            .await?;
    let mut config: VoicemailConfig = serde_json::from_value(value).unwrap_or_default();
    config.drop_retired();
    Ok(config)
}

pub async fn set<'e>(
    db: impl PgExecutor<'e>,
    tenant: TenantId,
    config: &VoicemailConfig,
) -> CoreResult<()> {
    config.validate()?;
    sqlx::query(
        "UPDATE tenant_settings SET voicemail_config = $2, updated_at = now() WHERE tenant_id = $1",
    )
    .bind(tenant)
    .bind(sqlx::types::Json(config))
    .execute(db)
    .await?;
    Ok(())
}

/// Payload of [JOB_TTS_MESSAGE_INFO]: text rendered into the voicemail
/// volume next to the message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageInfoJob {
    pub text: String,
    /// Piper voice model.
    pub voice: String,
    /// Relative to the voicemail volume.
    pub file: String,
}

/// Builds the announcement from stored message time and current settings.
/// The worker and call flow use the same text and cache identity.
pub async fn message_info_job(
    pool: &sqlx::PgPool,
    tenant: TenantId,
    msg: &crate::voicemail::Message,
) -> CoreResult<Option<MessageInfoJob>> {
    let config = get(pool, tenant).await?;
    let settings = crate::settings::get(pool, tenant).await?;
    let vbox = crate::voicemail::get_box(pool, tenant, msg.extension_id).await?;
    let lang = vbox
        .language
        .as_deref()
        .unwrap_or(&settings.default_language);
    let plan = settings.dial_plan();
    let mut caller = Caller {
        cnam: (!msg.caller_name.is_empty()).then(|| msg.caller_name.clone()),
        ..Default::default()
    };
    if msg.caller_number.starts_with('+') {
        caller.number = Some(plan.for_display(&msg.caller_number));
        caller.name = crate::phones::contact_name(pool, tenant, &msg.caller_number, &plan).await?;
    } else if !msg.caller_number.is_empty() && msg.caller_number.chars().all(|c| c.is_ascii_digit())
    {
        caller.number = Some(msg.caller_number.clone());
        caller.name = crate::extensions::find_by_number(pool, tenant, &msg.caller_number)
            .await?
            .map(|e| e.display_name);
    }
    let tz = settings
        .timezone
        .parse()
        .unwrap_or(chrono_tz::Europe::Berlin);
    let Some(text) = message_info_with_speed(
        &config,
        lang,
        &caller,
        msg.created_at,
        tz,
        vbox.speech_speed,
    ) else {
        return Ok(None);
    };
    let voice = config.voice_model(lang).to_owned();
    let file = info_file_for(&msg.file, &voice, &text);
    Ok(Some(MessageInfoJob { text, voice, file }))
}

/// Announcement file of a message (`…/<id>.wav` → `…/<id>-info.wav`).
pub fn info_file(message_file: &str) -> String {
    match message_file.strip_suffix(".wav") {
        Some(stem) => format!("{stem}-info.wav"),
        None => format!("{message_file}-info.wav"),
    }
}

/// Content-addressed announcement. Old jobs cannot overwrite a new setting.
pub fn info_file_for(message_file: &str, voice: &str, text: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = hex::encode(&Sha256::digest(format!("{voice}\n{text}").as_bytes())[..8]);
    let stem = message_file.strip_suffix(".wav").unwrap_or(message_file);
    format!("{stem}-{hash}-info.wav")
}

/// A number spoken digit by digit in groups: "030123456" → "0 3 0, 1 2 3,
/// 4 5 6". Parts separated by spaces stay apart; parts longer than four
/// digits are split into threes, a lonely last digit joins its neighbours.
pub fn grouped_digits(display: &str) -> String {
    let mut groups: Vec<Vec<char>> = Vec::new();
    for part in display.split_whitespace() {
        let digits: Vec<char> = part.chars().filter(char::is_ascii_digit).collect();
        if digits.len() <= 4 {
            if !digits.is_empty() {
                groups.push(digits);
            }
            continue;
        }
        let mut chunks: Vec<Vec<char>> = digits.chunks(3).map(<[char]>::to_vec).collect();
        if chunks.last().is_some_and(|c| c.len() == 1) {
            let last = chunks.pop().unwrap_or_default();
            if let Some(prev) = chunks.last_mut() {
                prev.extend(last);
            }
        }
        groups.extend(chunks);
    }
    groups
        .iter()
        .map(|g| g.iter().map(char::to_string).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Who left a message, as far as known.
#[derive(Debug, Clone, Default)]
pub struct Caller {
    /// From the phone book or the extension list.
    pub name: Option<String>,
    /// Display name sent by the provider.
    pub cnam: Option<String>,
    /// Number as shown to users (national format or extension).
    pub number: Option<String>,
}

const WEEKDAYS_DE: [&str; 7] = [
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
    "Sonntag",
];
const MONTHS_DE: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
const WEEKDAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// "Donnerstag, 8. Oktober, um 14 Uhr 32" / "Thursday, October 8, at 2:32 PM".
pub fn spoken_date(at: DateTime<Utc>, tz: chrono_tz::Tz, lang: &str) -> String {
    let t = at.with_timezone(&tz);
    let wd = t.weekday().num_days_from_monday() as usize;
    let month = t.month0() as usize;
    match prompts::language(lang) {
        "en" => {
            let (pm, h12) = t.hour12();
            format!(
                "{}, {} {}, at {}:{:02} {}",
                WEEKDAYS_EN[wd],
                MONTHS_EN[month],
                t.day(),
                h12,
                t.minute(),
                if pm { "PM" } else { "AM" }
            )
        }
        _ => {
            let time = if t.minute() == 0 {
                format!("{} Uhr", t.hour())
            } else {
                format!("{} Uhr {}", t.hour(), t.minute())
            };
            format!(
                "{}, {}. {}, um {time}",
                WEEKDAYS_DE[wd],
                t.day(),
                MONTHS_DE[month]
            )
        }
    }
}

/// Text announced before a message ("von Anna Müller, 0 1 5 2 …. Empfangen
/// am …"), or `None` if nothing is to be said.
pub fn message_info(
    config: &VoicemailConfig,
    lang: &str,
    caller: &Caller,
    at: DateTime<Utc>,
    tz: chrono_tz::Tz,
) -> Option<String> {
    message_info_with_speed(config, lang, caller, at, tz, 1.0)
}

pub fn message_info_with_speed(
    config: &VoicemailConfig,
    lang: &str,
    caller: &Caller,
    at: DateTime<Utc>,
    tz: chrono_tz::Tz,
    box_speed: f64,
) -> Option<String> {
    let lang = prompts::language(lang);
    let a = config.announce;
    let name = caller
        .name
        .clone()
        .filter(|_| a.name)
        .or_else(|| caller.cnam.clone().filter(|_| a.cnam))
        .map(|n| clean(&n))
        .filter(|n| !n.is_empty());
    let number = caller
        .number
        .as_deref()
        .filter(|_| a.number)
        .map(grouped_digits)
        .filter(|n| !n.is_empty());
    let who = match (name, number) {
        (Some(n), Some(d)) => Some(format!("{n}, {d}")),
        (Some(n), None) => Some(n),
        (None, Some(d)) => Some(d),
        (None, None) if a.name || a.number || a.cnam => Some(
            if lang == "en" {
                "an unknown caller"
            } else {
                "einem unbekannten Anrufer"
            }
            .to_owned(),
        ),
        (None, None) => None,
    };
    let mut parts = Vec::new();
    if let Some(who) = who {
        parts.push(
            config
                .rendered_text("vm_info_caller", lang, box_speed)?
                .replace("{caller}", &who),
        );
    }
    if a.date {
        parts.push(
            config
                .rendered_text("vm_info_date", lang, box_speed)?
                .replace("{date}", &spoken_date(at, tz, lang)),
        );
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Names are spoken: keep letters, digits and simple punctuation.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || " .-'&,".contains(*c))
        .take(80)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn speed_precedence_validation_and_cache_identity() {
        let mut c: VoicemailConfig = serde_json::from_str("{}").unwrap();
        assert!(c.speeds.is_empty());
        c.texts.insert(
            "de".into(),
            BTreeMap::from([(
                "vm_goodbye".into(),
                "Hallo <speed:0.7>langsam</speed> Ende".into(),
            )]),
        );
        c.speeds.insert(
            "de".into(),
            BTreeMap::from([("vm_goodbye".into(), 1.2), ("vm_numbers".into(), 0.6)]),
        );
        c.validate().unwrap();
        let text = c.rendered_text("vm_goodbye", "de", 0.8).unwrap();
        assert_eq!(
            crate::speech::segments(&text, 1.0)
                .unwrap()
                .iter()
                .map(|s| s.speed)
                .collect::<Vec<_>>(),
            [1.2, 0.7, 1.2]
        );
        let number = c.rendered_text("n42", "de", 0.8).unwrap();
        assert_eq!(crate::speech::segments(&number, 1.0).unwrap()[0].speed, 0.6);
        let default = VoicemailConfig::default();
        let fast = default.rendered_text("vm_goodbye", "de", 1.2).unwrap();
        assert_ne!(
            prompts::path_for(
                std::path::Path::new("/s"),
                "vm_goodbye",
                "de",
                c.voice_model("de"),
                &fast
            ),
            prompts::path(std::path::Path::new("/s"), "vm_goodbye", "de").unwrap()
        );
        assert_ne!(
            info_file_for("x.wav", "v", &fast),
            info_file_for("x.wav", "v", "Goodbye.")
        );
        c.speeds
            .get_mut("de")
            .unwrap()
            .insert("vm_goodbye".into(), 0.4);
        assert!(c.validate().is_err());
        c.speeds.get_mut("de").unwrap().remove("vm_goodbye");
        c.speeds
            .get_mut("de")
            .unwrap()
            .insert("unknown".into(), 1.0);
        assert!(c.validate().is_err());
        c.speeds.clear();
        c.texts
            .get_mut("de")
            .unwrap()
            .insert("vm_goodbye".into(), "<speed:0.7>x".into());
        assert!(c.validate().is_err());
    }

    #[test]
    fn count_sentences_follow_texts_and_speeds() {
        let mut c = VoicemailConfig::default();
        let text = |c: &VoicemailConfig, p, n, lang| c.count_text(p, n, lang, 1.0);
        assert_eq!(
            text(&c, CountPhrase::Saved, 2, "de").unwrap(),
            "Sie haben, 2, gespeicherte Nachrichten."
        );
        assert_eq!(
            text(&c, CountPhrase::AndSaved, 12, "de").unwrap(),
            "und, 12, gespeicherte Nachrichten."
        );
        assert_eq!(
            text(&c, CountPhrase::New, 99, "en").unwrap(),
            "You have, 99, new messages."
        );
        // 0 and 1 have their own wording, 100 and more use single clips.
        for n in [0, 1, 100, 999] {
            assert!(text(&c, CountPhrase::New, n, "de").is_none(), "{n}");
        }
        // One box speed keeps one segment, so the sentence is not cut.
        let slow = c.count_text(CountPhrase::New, 3, "de", 0.8).unwrap();
        assert_eq!(crate::speech::segments(&slow, 1.0).unwrap().len(), 1);
        // Reworded prompts are part of the sentence.
        c.texts.insert(
            "de".into(),
            BTreeMap::from([("vm_you_have".into(), "Es gibt,".into())]),
        );
        assert_eq!(
            text(&c, CountPhrase::New, 3, "de").unwrap(),
            "Es gibt, 3, neue Nachrichten."
        );
        // A separate speed for numbers stays effective.
        c.speeds
            .insert("de".into(), BTreeMap::from([("vm_numbers".into(), 0.7)]));
        let mixed = text(&c, CountPhrase::New, 3, "de").unwrap();
        assert_eq!(
            crate::speech::segments(&mixed, 1.0)
                .unwrap()
                .iter()
                .map(|s| s.speed)
                .collect::<Vec<_>>(),
            [1.0, 0.7, 1.0]
        );
        // Every combination has its own file.
        let mut files = std::collections::HashSet::new();
        for phrase in CountPhrase::ALL {
            for n in COUNT_PHRASES {
                let p = c.count_path(std::path::Path::new("/s"), phrase, n, "de", 1.0);
                assert!(files.insert(p.unwrap()));
            }
        }
        assert_eq!(files.len(), 3 * 98);
    }

    #[test]
    fn retired_prompts_do_not_block_saving() {
        let c: VoicemailConfig = serde_json::from_value(serde_json::json!({
            "texts": {"de": {"vm_one_of": "Eine von", "vm_goodbye": "Tschüss!"}},
            "speeds": {"de": {"vm_new": 0.8}},
        }))
        .unwrap();
        c.validate().unwrap();
        let n = c.normalized();
        assert_eq!(n.texts["de"].len(), 1);
        assert!(n.speeds.is_empty());
    }

    #[test]
    fn default_menu_texts_are_unchanged() {
        let c = VoicemailConfig::default();
        assert_eq!(
            c.text("vm_main_menu", "de").unwrap(),
            "Um Ihre Nachrichten abzuhören, drücken Sie die 1. Um Ihre Ansage aufzunehmen, drücken Sie die 5. Zum Beenden drücken Sie die Stern-Taste."
        );
        assert_eq!(
            c.text("vm_message_menu", "en").unwrap(),
            "To repeat this message, press 1. To delete it, press 7. To save it, press 9. For the next message, press pound."
        );
        // The same text as before, so existing prompt files stay valid.
        assert_eq!(
            prompts::text("vm_main_menu", "de").unwrap(),
            c.text("vm_main_menu", "de").unwrap()
        );
    }

    #[test]
    fn moved_keys_change_the_prompt() {
        let mut c = VoicemailConfig::default();
        c.keys.delete = "3".into();
        c.keys.next = "6".into();
        let t = c.text("vm_message_menu", "de").unwrap();
        assert!(t.contains("zum Löschen die 3"), "{t}");
        assert!(t.contains("drücken Sie die 6"), "{t}");
        c.validate().unwrap();
        c.keys.save = "3".into();
        assert!(c.validate().is_err());
        c.keys.save = "x".into();
        assert!(c.validate().is_err());
    }

    #[test]
    fn texts_are_validated_and_normalized() {
        let mut c = VoicemailConfig::default();
        c.texts.insert(
            "de".into(),
            BTreeMap::from([
                ("vm_goodbye".into(), " Tschüss! ".into()),
                ("vm_and".into(), "und".into()),
            ]),
        );
        c.validate().unwrap();
        let n = c.clone().normalized();
        // Equal to the default: dropped; others trimmed.
        assert_eq!(
            n.texts["de"],
            BTreeMap::from([("vm_goodbye".into(), "Tschüss!".into())])
        );
        c.texts
            .get_mut("de")
            .unwrap()
            .insert("vm_main_menu".into(), "Drück {foo}".into());
        assert!(c.validate().is_err());
        c.texts
            .get_mut("de")
            .unwrap()
            .insert("vm_main_menu".into(), "Drück {listen}".into());
        c.validate().unwrap();
        c.texts
            .get_mut("de")
            .unwrap()
            .insert("rec_announcement".into(), "x".into());
        assert!(c.validate().is_err());
        let mut c = VoicemailConfig::default();
        c.voices.insert("de".into(), 2);
        c.validate().unwrap();
        assert_eq!(c.voice_model("de"), "de_DE-kerstin-low");
        c.voices.insert("de".into(), 9);
        assert!(c.validate().is_err());
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped_digits("015237566022"), "0 1 5, 2 3 7, 5 6 6, 0 2 2");
        assert_eq!(grouped_digits("030123456"), "0 3 0, 1 2 3, 4 5 6");
        assert_eq!(
            grouped_digits("0152 37566022"),
            "0 1 5 2, 3 7 5, 6 6 0, 2 2"
        );
        assert_eq!(grouped_digits("1234567"), "1 2 3, 4 5 6 7");
        assert_eq!(grouped_digits("21"), "2 1");
        assert_eq!(grouped_digits(""), "");
    }

    #[test]
    fn caller_announcement() {
        let c = VoicemailConfig::default();
        let tz: chrono_tz::Tz = "Europe/Berlin".parse().unwrap();
        let at = Utc.with_ymd_and_hms(2026, 10, 8, 12, 32, 0).unwrap();
        let caller = Caller {
            name: Some("Anna Müller".into()),
            cnam: Some("ANNA M".into()),
            number: Some("030123456".into()),
        };
        assert_eq!(
            message_info(&c, "de", &caller, at, tz).unwrap(),
            "von Anna Müller, 0 3 0, 1 2 3, 4 5 6. Empfangen am Donnerstag, 8. Oktober, um 14 Uhr 32."
        );
        assert_eq!(
            message_info(&c, "en", &caller, at, tz).unwrap(),
            "from Anna Müller, 0 3 0, 1 2 3, 4 5 6. Received on Thursday, October 8, at 2:32 PM."
        );
        // Not in the phone book: the provider's name; nothing known: unknown.
        let cnam = Caller {
            name: None,
            ..caller.clone()
        };
        assert!(
            message_info(&c, "de", &cnam, at, tz)
                .unwrap()
                .starts_with("von ANNA M, 0 3 0")
        );
        let mut only_date = c.clone();
        only_date.announce = Announce {
            name: false,
            number: false,
            cnam: false,
            date: true,
        };
        assert_eq!(
            message_info(&only_date, "de", &caller, at, tz).unwrap(),
            "Empfangen am Donnerstag, 8. Oktober, um 14 Uhr 32."
        );
        assert_eq!(
            message_info(&c, "de", &Caller::default(), at, tz).unwrap(),
            "von einem unbekannten Anrufer. Empfangen am Donnerstag, 8. Oktober, um 14 Uhr 32."
        );
        only_date.announce.date = false;
        assert!(message_info(&only_date, "de", &caller, at, tz).is_none());
    }
}
