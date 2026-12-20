//! Per-call dialplan: FreeSWITCH asks for every new call, TalkOps decides
//! where it goes and answers with a single generated extension.
//!
//! - `internal` context: calls from authenticated devices (extensions,
//!   emergency/service numbers, external numbers via the caller's trunk).
//! - `public` context: calls arriving from trunks, routed by phone number.

use std::collections::HashMap;

use sqlx::PgPool;
use talkops_core::attendant::{self, Node, RingStrategy};
use talkops_core::cdr::Direction;
use talkops_core::dial_permissions::{self, DialingProfile};
use talkops_core::dialing::{DialPlanSettings, Dialed, NumberFormat};
use talkops_core::error::CoreResult;
use talkops_core::extensions::{self, CodecProfile, DeviceVideo, Extension};
use talkops_core::presets::{CallerIdHeader, Dtmf, PresetCatalog, Srtp};
use talkops_core::ring_groups::{self, RingGroup};
use talkops_core::settings::{self, TenantSettings};
use talkops_core::tenant::TenantId;
use talkops_core::trunks::{self, NumberDestination, OutboundRoute, gateway_name};
use talkops_core::voicemail;
use talkops_core::{doors, numbering, prompts, recordings};
use talkops_core::{queues, time_conditions, wifi_survey};
use uuid::Uuid;

use super::{
    CONTEXT_INTERNAL, CONTEXT_PUBLIC, CONTEXT_TRANSFER, SIP_DOMAIN, XmlWriter, ascii_name, codecs,
    sanitize_value,
};

/// The relevant parts of a dialplan lookup request.
#[derive(Debug, Clone, Default)]
pub struct CallRequest {
    pub context: String,
    pub destination: String,
    pub caller_number: String,
    pub caller_name: String,
    vars: HashMap<String, String>,
}

impl CallRequest {
    pub fn from_params(params: &HashMap<String, String>) -> Self {
        let get = |k: &str| params.get(k).cloned().unwrap_or_default();
        let mut vars: HashMap<String, String> = params
            .iter()
            .filter_map(|(k, v)| {
                k.strip_prefix("variable_")
                    .map(|k| (k.to_owned(), v.clone()))
            })
            .collect();
        if !vars.contains_key("uuid")
            && let Some(id) = params
                .get("Unique-ID")
                .or_else(|| params.get("Caller-Unique-ID"))
        {
            vars.insert("uuid".into(), id.clone());
        }
        Self {
            context: get("Caller-Context"),
            destination: get("Caller-Destination-Number"),
            caller_number: get("Caller-Caller-ID-Number"),
            caller_name: get("Caller-Caller-ID-Name"),
            vars,
        }
    }

    pub fn with_var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_owned(), value.to_owned());
        self
    }

    fn var(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn uuid_var(&self, name: &str) -> Option<Uuid> {
        self.var(name).and_then(|v| v.parse().ok())
    }
}

/// One dialplan application call.
pub type Action = (&'static str, String);

fn set(name: &str, value: impl Into<String>) -> Action {
    ("set", format!("{name}={}", value.into()))
}

fn reject(code: &str) -> Vec<Action> {
    vec![("respond", code.to_owned())]
}

/// What routing decisions need.
#[derive(Clone, Copy)]
pub struct Routing<'a> {
    pub pool: &'a PgPool,
    pub catalog: &'a PresetCatalog,
    /// Outbound Event Socket address for interactive calls (voicemail).
    pub socket: &'a str,
    /// Shared recordings volume.
    pub recordings: &'a std::path::Path,
    /// Shared sounds volume (system prompts).
    pub sounds: &'a std::path::Path,
    /// Live state (queue lengths).
    pub telephony: &'a crate::telephony::Telephony,
    /// Call blocking (own list, anonymous, PhoneBlock).
    pub spam: &'a crate::spam::SpamCheck,
    /// Number geolocation: the country for dialing profile rules (ADR 0045).
    pub geo: &'a talkops_core::geo::GeoIndex,
    /// Which called extensions get video on this call (ADR 0025). The plan
    /// of the call sets it; [`CallVideo::Off`] for a new lookup.
    pub video: CallVideo,
    /// Calls from an opted-in door station relay signaling only (ADR 0053).
    pub direct_media: bool,
}

/// Video policy of a call (ADR 0025). The SIP profiles offer audio only, so
/// a called device gets video only through a per-leg codec list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CallVideo {
    /// Audio only.
    #[default]
    Off,
    /// Video to the called extensions that have video switched on, with
    /// this codec list.
    Extensions(&'static str),
    /// Video to all called extensions (a door station rings).
    All(&'static str),
}

impl CallVideo {
    /// Codec list with video for the devices of `ext`, if they get video.
    fn codecs_for(self, ext: &Extension) -> Option<&'static str> {
        match self {
            CallVideo::Off => None,
            CallVideo::Extensions(codecs) => ext.video_enabled.then_some(codecs),
            CallVideo::All(codecs) => Some(codecs),
        }
    }
}

/// Decides how to handle a call. Never fails open: errors become rejections.
pub async fn plan(r: &Routing<'_>, req: &CallRequest) -> Vec<Action> {
    let result = match req.context.as_str() {
        CONTEXT_INTERNAL => plan_internal(r, req)
            .await
            .map(|actions| with_caller_codecs(req, actions)),
        CONTEXT_PUBLIC => plan_public(r, req).await,
        CONTEXT_TRANSFER => plan_transfer(r, req).await,
        other => {
            tracing::warn!(context = other, "dialplan request for unknown context");
            Ok(reject("403 Forbidden"))
        }
    };
    let result = match result {
        Ok(actions) if req.context != CONTEXT_TRANSFER => with_recording(r, actions).await,
        other => other,
    };
    result.unwrap_or_else(|err| {
        tracing::error!(error = %err, "dialplan routing failed");
        reject("500 Server Internal Error")
    })
}

/// Applies the media settings of the caller's device to the caller's leg.
///
/// A codec profile pins the caller's leg to the profile's audio codecs (ADR
/// 0023). The codec lists the plan sets for the call then apply to the called
/// legs only; FreeSWITCH transcodes between the two. The video setting of the
/// device (ADR 0028) keeps only the video codecs the device accepts.
fn with_caller_codecs(req: &CallRequest, actions: Vec<Action>) -> Vec<Action> {
    if planned_var(&actions, "bypass_media") == Some("true") {
        return actions;
    }
    let video = caller_device_video(req);
    let Some(media) = req
        .var("talkops_codec_profile")
        .and_then(CodecProfile::parse)
        .and_then(codecs::leg_media)
    else {
        if video == DeviceVideo::Auto {
            return actions;
        }
        // Lists for the caller's leg: `set` and `export` without `nolocal:`.
        return actions
            .into_iter()
            .map(
                |(app, data)| match data.strip_prefix("absolute_codec_string=") {
                    Some(list) if app == "set" || app == "export" => (
                        app,
                        format!("absolute_codec_string={}", with_video(list, list, video)),
                    ),
                    _ => (app, data),
                },
            )
            .collect();
    };
    // Video codecs of the caller's own list (the last `set`), if any.
    let caller_list = actions
        .iter()
        .rev()
        .filter(|(app, _)| *app == "set")
        .find_map(|(_, data)| data.strip_prefix("absolute_codec_string="))
        .unwrap_or_default();
    let codecs = with_video(media.codecs, caller_list, video);
    let mut pinned: Vec<Action> = media
        .vars_with_codecs(&codecs)
        .iter()
        .map(|(name, value)| set(name, *value))
        .collect();
    pinned.extend(
        actions
            .into_iter()
            // The caller's leg keeps the profile's codecs (`inherit_codec`
            // would take over the codec of the answering device).
            .filter(|(app, data)| !(*app == "set" && data.starts_with("inherit_codec=")))
            .map(
                |(app, data)| match data.strip_prefix("absolute_codec_string=") {
                    // The caller's list with video: the called legs get its audio
                    // codecs; devices with video have their own list.
                    Some(list) if app == "set" => (
                        "export",
                        format!(
                            "nolocal:absolute_codec_string={}",
                            with_video(list, "", DeviceVideo::Off)
                        ),
                    ),
                    Some(list) if app == "export" => {
                        ("export", format!("nolocal:absolute_codec_string={list}"))
                    }
                    _ => (app, data),
                },
            ),
    );
    pinned
}

/// Video codec names TalkOps offers (see [`VIDEO_CODECS`]).
fn is_video_codec(name: &str) -> bool {
    VIDEO_CODECS
        .split(',')
        .any(|v| v.eq_ignore_ascii_case(name))
}

/// The audio codecs of `audio` plus the video codecs of `video_from` that
/// `video` accepts.
fn with_video(audio: &str, video_from: &str, video: DeviceVideo) -> String {
    audio
        .split(',')
        .filter(|c| !c.is_empty() && !is_video_codec(c))
        .chain(
            video_from
                .split(',')
                .filter(|c| is_video_codec(c) && video.allows(c)),
        )
        .collect::<Vec<_>>()
        .join(",")
}

/// Video setting of the caller's device (ADR 0028). Without the directory
/// variable (older registration data), a device with a codec profile has no
/// video, as before.
fn caller_device_video(req: &CallRequest) -> DeviceVideo {
    req.var("talkops_video")
        .and_then(DeviceVideo::parse)
        .unwrap_or(if has_codec_profile(req) {
            DeviceVideo::Off
        } else {
            DeviceVideo::Auto
        })
}

/// The caller's device has a codec profile (ADR 0023): a Wi-Fi handset,
/// which never gets video.
fn has_codec_profile(req: &CallRequest) -> bool {
    req.var("talkops_codec_profile")
        .and_then(CodecProfile::parse)
        .and_then(codecs::leg_media)
        .is_some()
}

/// The caller's SDP offer has an active video stream. Without it no called
/// phone gets a video offer (and asks to answer with video).
fn offers_video(req: &CallRequest) -> bool {
    req.var("switch_r_sdp").is_some_and(|sdp| {
        sdp.lines()
            .filter_map(|l| l.strip_prefix("m=video "))
            .any(|rest| !rest.starts_with('0'))
    })
}

/// A destination where a called phone can get video: an extension with
/// video (or one of the `extra` extensions that ring with it), or a ring
/// group, whose members get video per leg.
async fn video_destination(
    pool: &PgPool,
    tenant: TenantId,
    kind: NumberDestination,
    id: Option<Uuid>,
    extra: &[Uuid],
) -> bool {
    match (kind, id) {
        (NumberDestination::Extension, Some(main)) => {
            for ext in std::iter::once(main).chain(extra.iter().copied()) {
                if extensions::get(pool, tenant, ext)
                    .await
                    .is_ok_and(|e| e.video_enabled)
                {
                    return true;
                }
            }
            false
        }
        (NumberDestination::RingGroup, Some(_)) => true,
        _ => false,
    }
}

/// Media of a call that can carry video (ADR 0025): the caller's leg
/// accepts `with_video`. The called legs get `audio`, unless their own
/// per-leg codec list has video (see [`device_endpoint`]).
///
/// `inherit_codec`: when the called device answers (or sends early media),
/// the caller's leg takes over its audio and video codec, so FreeSWITCH
/// relays video without transcoding (it cannot transcode H264). A browser
/// that lists VP8 first thus gets H264 when the called device has H264 only.
fn video_media(audio: &str, with_video: &str) -> [Action; 3] {
    [
        set("absolute_codec_string", with_video),
        ("export", format!("nolocal:absolute_codec_string={audio}")),
        set("inherit_codec", "true"),
    ]
}

/// Value of a variable the plan sets (`set`/`export name=value`).
pub fn planned_var<'a>(actions: &'a [Action], name: &str) -> Option<&'a str> {
    actions.iter().rev().find_map(|(app, data)| {
        (*app == "set" || *app == "export")
            .then(|| data.strip_prefix(name)?.strip_prefix('='))
            .flatten()
    })
}

/// Adds call recording (and the announcement) in front of the first
/// `bridge`/`callcenter` if the tenant or an involved extension wants it.
async fn with_recording(r: &Routing<'_>, mut actions: Vec<Action>) -> CoreResult<Vec<Action>> {
    if planned_var(&actions, "bypass_media") == Some("true") {
        return Ok(actions);
    }
    if actions
        .iter()
        .any(|(app, data)| *app == "set" && data.starts_with("talkops_app=fax_"))
    {
        return Ok(actions);
    }
    let Some(pos) = actions
        .iter()
        .position(|(app, _)| *app == "bridge" || *app == "callcenter")
    else {
        return Ok(actions);
    };
    let (Some(tenant), Some(direction)) = (
        planned_var(&actions, "talkops_tenant_id")
            .and_then(|v| v.parse().ok())
            .map(TenantId),
        planned_var(&actions, "talkops_direction"),
    ) else {
        return Ok(actions);
    };
    let direction = match direction {
        "inbound" => Direction::Inbound,
        "outbound" => Direction::Outbound,
        _ => Direction::Internal,
    };
    let mut involved = Vec::new();
    for var in ["talkops_extension_id", "talkops_dest_extension_id"] {
        if let Some(id) = planned_var(&actions, var).and_then(|v| v.parse().ok()) {
            if let Ok(ext) = extensions::get(r.pool, tenant, id).await {
                involved.push(ext);
            }
        }
    }
    let settings = settings::get(r.pool, tenant).await?;
    if !recordings::should_record(&settings, direction, &involved.iter().collect::<Vec<_>>()) {
        return Ok(actions);
    }
    let file = recordings::recording_file(tenant, chrono::Utc::now(), "${uuid}");
    if let Some(dir) = r.recordings.join(&file).parent() {
        if let Err(err) = std::fs::create_dir_all(dir) {
            tracing::error!(error = %err, "cannot create recording directory; not recording");
            return Ok(actions);
        }
    }
    let mut rec = vec![
        set("talkops_recording", file.clone()),
        set("RECORD_STEREO", "true"),
    ];
    let path = r.recordings.join(&file).display().to_string();
    if actions[..pos].iter().any(|(app, _)| *app == "answer") {
        // Already answered (queues): record from now on.
        rec.push(("record_session", path.clone()));
    } else {
        // Start when the call is answered: running record_session earlier
        // would set up the caller's media before the answer, which stalls
        // WebRTC callers (late codec negotiation).
        rec.push(set("execute_on_answer", format!("record_session {path}")));
    }
    let announcement = settings
        .recording_announcement
        .then(|| prompts::path(r.sounds, "rec_announcement", &settings.default_language))
        .flatten()
        .filter(|p| p.is_file())
        .map(|p| p.display().to_string());
    if let Some(prompt) = announcement {
        if actions[pos].0 == "callcenter" {
            // The queue answered already: tell the caller before waiting.
            rec.push(("playback", prompt));
        } else {
            // Both parties hear it once the call is answered.
            for leg in ["aleg", "bleg"] {
                rec.push(set(&format!("bridge_pre_execute_{leg}_app"), "playback"));
                rec.push(set(
                    &format!("bridge_pre_execute_{leg}_data"),
                    prompt.clone(),
                ));
            }
        }
    }
    let after = pos + rec.len() + 1;
    actions.splice(pos..pos, rec);
    // Unanswered: whatever follows (voicemail, fallback) is not part of it.
    if after < actions.len() && actions[after - 1].0 == "bridge" {
        actions.insert(after, ("stop_record_session", path));
    }
    Ok(actions)
}

async fn plan_internal(r: &Routing<'_>, req: &CallRequest) -> CoreResult<Vec<Action>> {
    let (pool, catalog) = (r.pool, r.catalog);
    let (Some(tenant), Some(ext_id)) = (
        req.uuid_var("talkops_tenant_id"),
        req.uuid_var("talkops_extension_id"),
    ) else {
        tracing::warn!("internal call without authenticated device");
        return Ok(reject("403 Forbidden"));
    };
    let tenant = TenantId(tenant);
    let Ok(caller) = extensions::get(pool, tenant, ext_id).await else {
        return Ok(reject("403 Forbidden"));
    };
    let settings = settings::get(pool, tenant).await?;
    // Video only from an extension with video that offers it; a device with
    // a codec profile (a Wi-Fi handset) stays audio-only (ADR 0025).
    let caller_video =
        caller.video_enabled && caller_device_video(req) != DeviceVideo::Off && offers_video(req);
    // BLF keys monitoring a park slot dial `park+*51`.
    let raw_dest = req
        .destination
        .strip_prefix("park+")
        .unwrap_or(&req.destination);
    let dest: String = raw_dest
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+' || *c == '*' || *c == '#')
        .collect();
    // Legacy `*<internal number>` (e.g. `*610`): the same as dialing `610`. Checked
    // before the star codes, so `*310` reaches 310 if it exists.
    let star_internal = match dest.strip_prefix('*') {
        Some(rest) if (3..=4).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_digit()) => {
            numbering::resolve(pool, tenant, rest)
                .await?
                .map(|_| rest.to_owned())
        }
        _ => None,
    };
    let dest = star_internal.unwrap_or(dest);
    // `*31<number>` or `#31#<number>`: hide the own number for this call.
    let (dest, hide_once) = match dest.strip_prefix("#31#").or(dest.strip_prefix("*31")) {
        Some(rest) if !rest.is_empty() => (rest.to_owned(), true),
        _ => (dest, false),
    };
    // Explicit internal calls never fall through to external number formatting,
    // including calls preceded by a caller-ID hiding prefix.
    let explicit_internal_call = dest.starts_with("**");
    let dest = if explicit_internal_call {
        let Some(number) = numbering::explicit_internal_number(&dest) else {
            return Ok(reject("404 Not Found"));
        };
        number.to_owned()
    } else {
        dest
    };

    let mut actions = vec![
        ("export", format!("talkops_tenant_id={tenant}")),
        // Blind transfers (SIP REFER) are routed by TalkOps, see plan_transfer.
        (
            "export",
            format!("force_transfer_context={CONTEXT_TRANSFER}"),
        ),
        // A blind transfer by the called party applies the caller's dialing
        // profile (ADR 0045). The caller's own leg learns the answering
        // extension from the directory (`dial-var-api_on_answer_…`).
        ("export", format!("nolocal:{XFER_VAR}={}", caller.id)),
        set("talkops_extension_id", caller.id.to_string()),
        set("talkops_caller_number", caller.number.clone()),
        set("talkops_caller_name", sanitize_value(&caller.display_name)),
        (
            "export",
            format!("hold_music={}", hold_music(r.sounds, tenant, &settings)),
        ),
    ];
    // Dialled into a softphone conference (loopback leg): offer the usual
    // codecs instead of the loopback's L16. Trunk routes set their own.
    if req.var("talkops_conference").is_some() {
        actions.push((
            "export",
            format!("nolocal:absolute_codec_string={CONFERENCE_CODECS}"),
        ));
    }

    // A door station rings: whatever it dials goes to its configured target.
    // Its picture goes to all called phones; it is a local call.
    if let Some(station) = doors::for_extension(pool, caller.id).await? {
        let (kind, id) = station.route(&dest);
        actions.push(set("talkops_direction", "internal"));
        actions.push(set("talkops_door_id", station.id.to_string()));
        actions.push(set("talkops_door_dialed", dest.clone()));
        // The called devices may not handle UTF-8 names (Dahua indoor
        // stations); the call record keeps the real name.
        actions.push(set(
            "effective_caller_id_name",
            ascii_name(&sanitize_value(&caller.display_name)),
        ));
        let mut video = CallVideo::Off;
        if station.direct_media {
            actions.push(set("bypass_media", "true"));
        } else if caller_device_video(req) != DeviceVideo::Off && offers_video(req) {
            let codecs = door_codecs(req);
            actions.extend(video_media(AUDIO_CODECS, codecs));
            video = CallVideo::All(codecs);
        }
        // All targets ring until one answers. Without this, the first
        // target with early media wins and FreeSWITCH cancels the others:
        // a Dahua indoor station answers a call from its own door station
        // with `180 Ringing` and SDP at once. Its preview picture comes from
        // the door station directly, not through TalkOps. `ring_ready` sends
        // `180 Ringing` to the station.
        actions.push(set("ignore_early_media", "true"));
        actions.push(("ring_ready", String::new()));
        let r = &Routing {
            video,
            direct_media: station.direct_media,
            ..*r
        };
        if !station.direct_media && station.detects_unlock_codes() {
            // The answering leg (not the station's own) listens for the
            // DTMF unlock code (`door_dtmf`).
            actions.push((
                "export",
                format!("nolocal:{}={}", crate::door_dtmf::MARK, station.id),
            ));
        }
        let name = ascii_name(&sanitize_value(&station.name));
        actions.extend(route_to(r, tenant, kind, id, &name, 0).await?);
        // Routing can add a ring-group prefix after the initial name.
        for (app, data) in &mut actions {
            if let ("set", Some(name)) = (*app, data.strip_prefix("effective_caller_id_name=")) {
                *data = format!("effective_caller_id_name={}", ascii_name(name));
            }
        }
        return Ok(actions);
    }

    if let Some((user, host, hide)) = sip_address(req).filter(|_| !explicit_internal_call) {
        if !settings.sip_uri_dialing {
            return Ok(reject("403 Forbidden"));
        }
        let profile = dial_permissions::effective(pool, tenant, caller.dialing_profile_id).await?;
        if !dial_permissions::sip_allowed(profile.as_ref()) {
            actions.extend(blocked_outbound(
                r,
                &settings,
                &caller,
                &format!("{user}@{host}"),
                dial_permissions::SIP_REASON,
            ));
            return Ok(actions);
        }
        actions.push(outbound_display(&settings.default_language));
        actions.extend(
            plan_sip_address(
                r,
                tenant,
                &caller,
                caller_video,
                &user,
                &host,
                hide_once || hide,
            )
            .await?,
        );
        return Ok(actions);
    }

    if dest == wifi_survey::SELF_DIAL_CODE {
        // Wi-Fi survey (ADR 0041): only a survey armed in the web interface
        // for the calling device starts.
        let (Some(device), Some(call)) = (req.uuid_var("talkops_device_id"), req.uuid_var("uuid"))
        else {
            return Ok(reject("403 Forbidden"));
        };
        actions.extend(
            crate::wifi_survey::self_dial(r.pool, r.socket, r.sounds, tenant, device, call).await?,
        );
        return Ok(actions);
    }
    if let Some(feature) = feature_code(r, tenant, &caller, &dest).await? {
        actions.extend(feature);
        return Ok(actions);
    }

    if let Some((kind, id)) = numbering::resolve(pool, tenant, &dest).await? {
        actions.push(set("talkops_direction", "internal"));
        // Video between extensions that have it switched on: to a single
        // extension, or to the members of a ring group that have it.
        // Everything else is audio-only.
        let video = caller_video && video_destination(pool, tenant, kind, Some(id), &[]).await;
        let mut call_video = CallVideo::Off;
        if video {
            actions.extend(video_media(AUDIO_CODECS, AUDIO_VIDEO_CODECS));
            call_video = CallVideo::Extensions(AUDIO_VIDEO_CODECS);
        } else {
            // Exported: the called leg must not be offered video either.
            actions.push(("export", format!("absolute_codec_string={AUDIO_CODECS}")));
        }
        let r = &Routing {
            video: call_video,
            ..*r
        };
        // A direct call to a door station: the caller's leg listens for the
        // DTMF unlock code (`door_dtmf`). The station gets an ASCII name: a
        // Dahua VTO may reject ACKs when the `From` name has an umlaut.
        // This workaround still needs a hardware test.
        if kind == NumberDestination::Extension {
            if let Some(station) = doors::for_extension(pool, id).await? {
                actions.push(set(
                    "effective_caller_id_name",
                    ascii_name(&sanitize_value(&caller.display_name)),
                ));
                if station.detects_unlock_codes() {
                    actions.push(set(crate::door_dtmf::MARK, station.id.to_string()));
                }
            }
        }
        let name = sanitize_value(&caller.display_name);
        actions.extend(route_to(r, tenant, kind, Some(id), &name, 0).await?);
        return Ok(actions);
    }

    if explicit_internal_call {
        return Ok(reject("404 Not Found"));
    }
    let dial_plan = settings.dial_plan();
    let dialed = dial_plan.classify(&dest);
    notify_emergency(pool, tenant, &caller, req, &dialed).await;
    // Emergency calls are never checked (ADR 0045).
    if let Some(reason) =
        profile_blocks(r, tenant, caller.dialing_profile_id, &dial_plan, &dialed).await?
    {
        let shown = match &dialed {
            Dialed::External(e164) => e164.clone(),
            Dialed::Service(digits) => digits.clone(),
            Dialed::Emergency(_) | Dialed::Invalid => dest.clone(),
        };
        actions.extend(blocked_outbound(r, &settings, &caller, &shown, &reason));
        return Ok(actions);
    }
    let (route_number, dialed_e164, raw_dial, emergency) = match dialed {
        Dialed::Emergency(n) => (settings.default_number_id, None, n, true),
        Dialed::Service(n) => (
            caller.outbound_number_id.or(settings.default_number_id),
            None,
            n,
            false,
        ),
        Dialed::External(e164) => (
            caller.outbound_number_id.or(settings.default_number_id),
            Some(e164.clone()),
            e164,
            false,
        ),
        Dialed::Invalid => return Ok(reject("404 Not Found")),
    };
    let Some(route_number) = route_number else {
        tracing::warn!(extension = %caller.number, "no outbound number configured");
        return Ok(reject("503 Service Unavailable"));
    };
    let Some(route) = trunks::outbound_route(pool, tenant, route_number).await? else {
        tracing::warn!(extension = %caller.number, "outbound trunk unavailable");
        return Ok(reject("503 Service Unavailable"));
    };

    // Emergency calls present the caller's own number if it is on the
    // emergency trunk, so the control centre can call back the right line.
    let mut caller_e164 = route.e164.clone();
    if emergency {
        if let Some(own) = caller
            .outbound_number_id
            .filter(|id| *id != route.number_id)
        {
            if let Some(own_route) = trunks::outbound_route(pool, tenant, own).await? {
                if own_route.trunk_id == route.trunk_id {
                    caller_e164 = own_route.e164;
                }
            }
        }
    }

    actions.push(set("talkops_direction", "outbound"));
    actions.push(outbound_display(&settings.default_language));
    actions.extend(outbound_actions(
        catalog,
        &dial_plan,
        &route,
        &caller_e164,
        dialed_e164.as_deref(),
        &raw_dial,
        (caller.hide_caller_id || hide_once) && !emergency,
    )?);
    // Video to the provider only when the trunk and the caller allow it.
    // Exported, so the provider leg is offered video too (the trunk
    // profile itself only lists audio codecs).
    if caller_video && route.video_enabled {
        for (app, data) in &mut actions {
            if *app == "set" && data.starts_with("absolute_codec_string=") {
                *app = "export";
                data.push(',');
                data.push_str(VIDEO_CODECS);
            }
        }
    }
    Ok(actions)
}

/// A SIP address dialed by a phone (`sip:test.echo@sip5060.net`): user
/// from the request URI's user part (or `user@host` dialed as a whole),
/// host from the request URI. Only users with letters or `.`/`_`/`-`
/// count, so phones that put TalkOps' own host name into the request URI
/// keep dialing numbers; both parts are restricted to characters that are
/// safe in a dial string.
fn sip_address(req: &CallRequest) -> Option<(String, String, bool)> {
    let dest = req.destination.trim();
    let dest = dest.strip_prefix("sip:").unwrap_or(dest);
    // `*31` / `#31#` in front: hide the own number for this call.
    let (dest, hide) = match dest.strip_prefix("*31").or(dest.strip_prefix("#31#")) {
        Some(rest) => (rest, true),
        None => (dest, false),
    };
    let (user, host) = match dest.split_once('@') {
        Some((user, host)) => (user, host),
        None => (dest, req.var("sip_req_host")?),
    };
    let host = host
        .split([':', ';', '>'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let user_ok = (1..=64).contains(&user.len())
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-+~!*()'".contains(c))
        && user
            .chars()
            .any(|c| c.is_ascii_alphabetic() || "._-".contains(c));
    let host_ok = (3..=253).contains(&host.len())
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && host.contains('.')
        && host.chars().any(|c| c.is_ascii_alphabetic())
        && !host.starts_with(['.', '-'])
        && host != SIP_DOMAIN
        && !host.ends_with(".local")
        && !host.ends_with(".invalid");
    (user_ok && host_ok).then(|| (user.to_owned(), host, hide))
}

/// Calls a SIP address: through an account of a trunk with the same
/// domain (e.g. a sip2sip account calling another sip2sip user), else
/// directly over the internet via the external profile.
async fn plan_sip_address(
    r: &Routing<'_>,
    tenant: TenantId,
    caller: &Extension,
    caller_video: bool,
    user: &str,
    host: &str,
    hide_once: bool,
) -> CoreResult<Vec<Action>> {
    let gateway = trunks::active_gateways(r.pool)
        .await?
        .into_iter()
        .filter(|g| g.tenant_id == tenant)
        .find(|g| {
            r.catalog
                .get(&g.preset)
                .and_then(|p| p.effective_sip(&g.overrides).ok())
                .is_some_and(|sip| {
                    [&sip.realm, &sip.registrar, &sip.from_domain]
                        .into_iter()
                        .flatten()
                        .any(|d| d.split([':', ';']).next() == Some(host))
                })
        });
    let hide = caller.hide_caller_id || hide_once;
    let mut a = vec![
        set("talkops_direction", "outbound"),
        set("talkops_destination", format!("{user}@{host}")),
        set("hangup_after_bridge", "true"),
        set("dtmf_type", "rfc2833"),
    ];
    // Internet peers: Opus first. Video only through a trunk with video
    // and from a caller with video; a direct peer is external and gets
    // audio only (ADR 0025).
    let video = match &gateway {
        Some(g) if caller_video => trunks::get(r.pool, tenant, g.trunk_id)
            .await
            .is_ok_and(|t| t.video_enabled),
        _ => false,
    };
    let codecs = if video {
        AUDIO_VIDEO_CODECS
    } else {
        AUDIO_CODECS
    };
    a.push(("export", format!("absolute_codec_string={codecs}")));
    match gateway {
        Some(g) => {
            a.push(set("talkops_trunk_id", g.trunk_id.to_string()));
            if hide {
                a.push(("privacy", "full".to_owned()));
            }
            a.push((
                "bridge",
                format!("sofia/gateway/{}/{user}@{host}", gateway_name(g.account_id)),
            ));
        }
        None => {
            let (number, name) = if hide {
                ("anonymous".to_owned(), "Anonymous".to_owned())
            } else {
                (caller.number.clone(), sanitize_value(&caller.display_name))
            };
            a.push(set("effective_caller_id_number", number));
            a.push(set("effective_caller_id_name", name));
            a.push(set("sip_cid_type", "none"));
            a.push(("bridge", format!("sofia/external/sip:{user}@{host}")));
        }
    }
    Ok(a)
}

/// Audio codecs for internal calls without video (browser and phones).
const AUDIO_CODECS: &str = "OPUS,G722,PCMA,PCMU";
/// [`AUDIO_CODECS`] and [`VIDEO_CODECS`]: legs of internal calls with video.
const AUDIO_VIDEO_CODECS: &str = "OPUS,G722,PCMA,PCMU,H264,VP8";
/// Offered to phones on calls from a trunk. Without it FreeSWITCH offers
/// only the trunk's codec (e.g. just G722), and a phone that does not take
/// that one answers `488 Not Acceptable Here` (seen with a Yealink AX86R).
/// The trunk's own codecs come first so most calls need no transcoding.
const TRUNK_TO_PHONE_CODECS: &str = "G722,PCMA,PCMU,OPUS";
/// [`TRUNK_TO_PHONE_CODECS`] and [`VIDEO_CODECS`]: legs to phones with video
/// on calls from a trunk with video.
const TRUNK_TO_PHONE_VIDEO_CODECS: &str = "G722,PCMA,PCMU,OPUS,H264,VP8";
/// Codecs of the trunk leg on calls from a trunk with video: the audio
/// codecs of the external profile and [`VIDEO_CODECS`].
const TRUNK_VIDEO_CODECS: &str = "G722,PCMA,PCMU,H264,VP8";
/// Video codecs added where video is allowed.
const VIDEO_CODECS: &str = "H264,VP8";
/// [`AUDIO_CODECS`] and H264 or VP8: legs of a door station call. FreeSWITCH
/// relays video without transcoding, so only the codec the station sends
/// can show its picture (Dahua stations send H264 only).
const AUDIO_H264_CODECS: &str = "OPUS,G722,PCMA,PCMU,H264";
const AUDIO_VP8_CODECS: &str = "OPUS,G722,PCMA,PCMU,VP8";

/// Codec list with the video codecs the door station offers (see
/// [`AUDIO_H264_CODECS`]). H264 if the offer names neither.
fn door_codecs(req: &CallRequest) -> &'static str {
    let sdp = req.var("switch_r_sdp").unwrap_or_default();
    let mut in_video = false;
    let mut payloads: Vec<&str> = Vec::new();
    let (mut h264, mut vp8) = (false, false);
    for line in sdp.lines() {
        if let Some(media) = line.strip_prefix("m=") {
            let mut media = media.split_whitespace();
            let kind = media.next();
            let port = media.next().unwrap_or_default().split('/').next();
            in_video = kind == Some("video")
                && port
                    .and_then(|p| p.parse::<u16>().ok())
                    .is_some_and(|p| p != 0);
            let _ = media.next(); // Transport protocol; remaining tokens are payload IDs.
            payloads = if in_video {
                media.collect()
            } else {
                Vec::new()
            };
            continue;
        }
        let Some(map) = line.strip_prefix("a=rtpmap:").filter(|_| in_video) else {
            continue;
        };
        let mut mapping = map.split_whitespace();
        if !mapping.next().is_some_and(|p| payloads.contains(&p)) {
            continue;
        }
        let name = mapping.next().unwrap_or_default();
        let name = name.split('/').next().unwrap_or_default();
        h264 |= name.eq_ignore_ascii_case("H264");
        vp8 |= name.eq_ignore_ascii_case("VP8");
    }
    match (h264, vp8) {
        (true, true) => AUDIO_VIDEO_CODECS,
        (false, true) => AUDIO_VP8_CODECS,
        _ => AUDIO_H264_CODECS,
    }
}

/// Codecs offered to participants dialled into a conference.
const CONFERENCE_CODECS: &str = "OPUS,G722,PCMA,PCMU";

/// Confirmation tone for feature codes (rising two-tone beep).
const CONFIRM_TONE: &str = "tone_stream://%(200,100,800);%(300,0,1200)";

/// Parking lot used for all slots.
pub const PARK_LOT: &str = "talkops";

/// `*51` … `*59`: call park slots.
fn park_slot(dest: &str) -> Option<&str> {
    let n = dest.strip_prefix("*5")?;
    (n.len() == 1 && ('1'..='9').contains(&n.chars().next()?)).then_some(dest)
}

/// Parks the call in `slot`, or picks up the call parked there.
fn park(slot: &str) -> Vec<Action> {
    vec![
        // Parked calls ring back nobody but give up after 10 minutes.
        set("valet_parking_timeout", "600"),
        ("valet_park", format!("{PARK_LOT} {slot}")),
        ("hangup", String::new()),
    ]
}

/// Falling two-tone beep: a time condition is now forced closed.
const CLOSED_TONE: &str = "tone_stream://%(300,100,1200);%(400,0,600)";

fn confirm() -> Vec<Action> {
    vec![
        ("answer", String::new()),
        ("sleep", "300".to_owned()),
        ("playback", CONFIRM_TONE.to_owned()),
        ("hangup", String::new()),
    ]
}

/// Name of the pickup group every extension's calls are registered in, so
/// `*8*<ext>` and BLF keys can grab them.
fn pickup_group(ext: &Extension) -> String {
    format!("ext-{}", ext.id.simple())
}

/// Feature codes dialed from a phone. Returns `None` for ordinary numbers.
/// Keep `numbering::FIXED_FEATURE_CODES` / `FEATURE_CODE_PREFIXES` in sync
/// (Yealink dial-now rules are computed from them).
///
/// - `*78` / `*79`: do not disturb on / off
/// - `*72<number>` / `*73`: unconditional call forwarding on / off
/// - `*8*<ext>`: pick up a call ringing at `<ext>`
/// - `*97` / `*98`: own voicemail / any voicemail with PIN
/// - `*30<number>`: toggle a time condition between schedule and closed
/// - `*51` … `*59`: park in / pick up from a park slot
/// - `*39`: start an armed Wi-Fi survey (handled before this function)
async fn feature_code(
    r: &Routing<'_>,
    tenant: TenantId,
    caller: &Extension,
    dest: &str,
) -> CoreResult<Option<Vec<Action>>> {
    let pool = r.pool;
    // Toggles are not calls: no `talkops_direction`, so no CDR is written.
    let mut a = Vec::new();
    if dest == "*97" {
        // Own mailbox, no PIN needed from the extension's own devices.
        if !voicemail::get_box(pool, tenant, caller.id).await?.enabled {
            return Ok(Some(reject("404 Not Found")));
        }
        a.extend(vm_socket(r, "vm_check", caller.id));
        return Ok(Some(a));
    }
    if let Some(slot) = park_slot(dest) {
        a.extend(park(slot));
        return Ok(Some(a));
    }
    if let Some(number) = dest.strip_prefix("*30") {
        // Toggle a time condition between its schedule and "closed".
        let Some((NumberDestination::TimeCondition, id)) =
            numbering::resolve(pool, tenant, number).await?
        else {
            return Ok(Some(reject("404 Not Found")));
        };
        let tc = time_conditions::get(pool, tenant, id).await?;
        let next = if tc.r#override == "auto" {
            "closed"
        } else {
            "auto"
        };
        time_conditions::set_override(pool, tenant, id, next).await?;
        tracing::info!(time_condition = %tc.name, state = next, "override toggled by feature code");
        if next == "closed" {
            a.extend([
                ("answer", String::new()),
                ("sleep", "300".to_owned()),
                ("playback", CLOSED_TONE.to_owned()),
                ("hangup", String::new()),
            ]);
        } else {
            a.extend(confirm());
        }
        return Ok(Some(a));
    }
    if let Some((door, number)) = dest
        .strip_prefix("*85")
        .map(|n| (1, n))
        .or_else(|| dest.strip_prefix("*86").map(|n| (2, n)))
    {
        // Open the door of a station: `*85` (first station) or `*85<number>`;
        // `*86…` for the second lock.
        let station = if number.is_empty() {
            doors::list(pool, tenant)
                .await?
                .into_iter()
                .find(|s| s.enabled && s.has_api())
        } else {
            match extensions::find_by_number(pool, tenant, number).await? {
                Some(ext) => doors::for_extension(pool, ext.id).await?,
                None => None,
            }
        };
        let Some(station) = station.filter(|s| s.has_api() && door <= s.doors) else {
            return Ok(Some(reject("404 Not Found")));
        };
        a.push(set("talkops_app", "door_open"));
        // Not `talkops_door_id`: that marks a ring.
        a.push(set("talkops_open_door_id", station.id.to_string()));
        a.push(set("talkops_door", door.to_string()));
        a.push(("socket", format!("{} async full", r.socket)));
        return Ok(Some(a));
    }
    if dest == "*98" {
        a.push(set("talkops_app", "vm_login"));
        a.push(set("verbose_events", "true"));
        a.push(("socket", format!("{} async full", r.socket)));
        return Ok(Some(a));
    }
    if dest == "*78" || dest == "*79" {
        extensions::set_dnd(pool, tenant, caller.id, dest == "*78").await?;
        a.extend(confirm());
        return Ok(Some(a));
    }
    if dest == "*73" {
        extensions::set_forward_all(pool, tenant, caller.id, None).await?;
        a.extend(confirm());
        return Ok(Some(a));
    }
    if let Some(target) = dest.strip_prefix("*72") {
        if !extensions::valid_forward_target(target) || target == caller.number {
            return Ok(Some(reject("484 Address Incomplete")));
        }
        // An external target must be allowed by the caller's dialing profile.
        if extensions::find_by_number(pool, tenant, target)
            .await?
            .is_none()
        {
            let dial_plan = settings::get(pool, tenant).await?.dial_plan();
            let dialed = dial_plan.classify(target);
            if let Some(reason) =
                profile_blocks(r, tenant, caller.dialing_profile_id, &dial_plan, &dialed).await?
            {
                tracing::info!(extension = %caller.number, reason, "call forwarding target blocked by dialing profile");
                return Ok(Some(reject("403 Forbidden")));
            }
        }
        extensions::set_forward_all(pool, tenant, caller.id, Some(target)).await?;
        a.extend(confirm());
        return Ok(Some(a));
    }
    if let Some(number) = dest.strip_prefix("*8*") {
        let Some(target) = extensions::find_by_number(pool, tenant, number).await? else {
            return Ok(Some(reject("404 Not Found")));
        };
        a.push(set("talkops_direction", "internal"));
        a.push(set("talkops_destination", target.number.clone()));
        a.push(("pickup", pickup_group(&target)));
        a.push(("hangup", String::new()));
        return Ok(Some(a));
    }
    Ok(None)
}

/// Rings all devices of `target`, honouring DND and unconditional
/// forwarding (one hop only, so forwarding loops are impossible).
async fn ring_extension(
    r: &Routing<'_>,
    tenant: TenantId,
    target: &Extension,
) -> CoreResult<Vec<Action>> {
    let pool = r.pool;
    if !target.enabled {
        return Ok(reject("480 Temporarily Unavailable"));
    }
    if target.dnd {
        return Ok(match voicemail_of(r, tenant, target).await? {
            Some(vm) => vm,
            None => reject("486 Busy Here"),
        });
    }
    if let Some(forward) = target.forward_all.as_deref() {
        let mut a = vec![set("talkops_forwarded_from", target.number.clone())];
        if let Some(next) = extensions::find_by_number(pool, tenant, forward).await? {
            if next.id != target.id {
                if !next.enabled {
                    return Ok(reject("480 Temporarily Unavailable"));
                }
                if next.dnd {
                    return Ok(match voicemail_of(r, tenant, &next).await? {
                        Some(vm) => vm,
                        None => reject("486 Busy Here"),
                    });
                }
                a.extend(bridge_devices(r, tenant, &next).await?);
                return Ok(a);
            }
        } else if r.direct_media {
            // External forwarding cannot guarantee direct RTP connectivity.
            return Ok(reject("480 Temporarily Unavailable"));
        } else {
            match forward_external(r, tenant, target, forward).await? {
                Forward::Route(out) => {
                    a.extend(out);
                    return Ok(a);
                }
                Forward::Unavailable => return Ok(reject("480 Temporarily Unavailable")),
                // The dialing profile blocks the target: ring the extension
                // as if no forwarding were set.
                Forward::Blocked => {}
            }
        }
    }
    bridge_devices(r, tenant, target).await
}

/// Hands the call to the TalkOps voicemail application.
fn vm_socket(r: &Routing<'_>, app: &str, extension: Uuid) -> Vec<Action> {
    vec![
        set("talkops_app", app),
        set("talkops_vm_extension_id", extension.to_string()),
        // Channel variables in CHANNEL_EXECUTE_COMPLETE (DTMF results).
        set("verbose_events", "true"),
        ("socket", format!("{} async full", r.socket)),
    ]
}

/// Voicemail deposit for `target`, if its box is enabled.
async fn voicemail_of(
    r: &Routing<'_>,
    tenant: TenantId,
    target: &Extension,
) -> CoreResult<Option<Vec<Action>>> {
    if r.direct_media || !voicemail::get_box(r.pool, tenant, target.id).await?.enabled {
        return Ok(None);
    }
    let mut a = vec![
        set("talkops_destination", target.number.clone()),
        set("talkops_dest_extension_id", target.id.to_string()),
    ];
    a.extend(vm_socket(r, "vm_deposit", target.id));
    Ok(Some(a))
}

/// Rings all devices; unanswered, busy or unreachable calls go to voicemail
/// if the box is enabled.
async fn bridge_devices(
    r: &Routing<'_>,
    tenant: TenantId,
    target: &Extension,
) -> CoreResult<Vec<Action>> {
    let devices = extensions::ring_targets(r.pool, target.id).await?;
    let vm = voicemail_of(r, tenant, target).await?;
    if devices.is_empty() {
        return Ok(vm.unwrap_or_else(|| reject("480 Temporarily Unavailable")));
    }
    let video = r.video.codecs_for(target);
    let mut endpoints: Vec<String> = devices
        .iter()
        .filter_map(|d| ring_endpoint(r, d, video, target.id))
        .collect();
    if endpoints.is_empty() {
        return Ok(vm.unwrap_or_else(|| reject("480 Temporarily Unavailable")));
    }
    if !r.direct_media {
        endpoints.push(format!("pickup/{}", pickup_group(target)));
    }
    let dial = dial_string(&[endpoints], false, 0);
    Ok([
        set("talkops_destination", target.number.clone()),
        set("talkops_dest_extension_id", target.id.to_string()),
        set("call_timeout", target.ring_timeout_secs.to_string()),
        set("hangup_after_bridge", "true"),
        set("continue_on_fail", "true"),
        ("bridge", dial),
    ]
    .into_iter()
    .chain(vm.unwrap_or_else(|| vec![("hangup", String::new())]))
    .collect())
}

/// Result of [`forward_external`].
enum Forward {
    Route(Vec<Action>),
    /// No route: the number is invalid or no trunk is available.
    Unavailable,
    /// The forwarding extension's dialing profile blocks the number.
    Blocked,
}

/// Forwards a call to an external number through the forwarding
/// extension's outbound number (or the tenant default). The forwarding
/// extension's dialing profile applies (ADR 0045).
async fn forward_external(
    r: &Routing<'_>,
    tenant: TenantId,
    ext: &Extension,
    number: &str,
) -> CoreResult<Forward> {
    let pool = r.pool;
    let settings = settings::get(pool, tenant).await?;
    let dial_plan = settings.dial_plan();
    let dialed = dial_plan.classify(number);
    if let Some(reason) =
        profile_blocks(r, tenant, ext.dialing_profile_id, &dial_plan, &dialed).await?
    {
        tracing::warn!(extension = %ext.number, reason, "call forwarding blocked by dialing profile; ringing the extension");
        return Ok(Forward::Blocked);
    }
    let (dialed_e164, raw) = match dialed {
        Dialed::External(e164) => (Some(e164.clone()), e164),
        Dialed::Service(n) => (None, n),
        Dialed::Emergency(_) | Dialed::Invalid => return Ok(Forward::Unavailable),
    };
    let Some(number_id) = ext.outbound_number_id.or(settings.default_number_id) else {
        return Ok(Forward::Unavailable);
    };
    let Some(route) = trunks::outbound_route(pool, tenant, number_id).await? else {
        return Ok(Forward::Unavailable);
    };
    // The call keeps its original direction for the call log.
    outbound_actions(
        r.catalog,
        &dial_plan,
        &route,
        &route.e164,
        dialed_e164.as_deref(),
        &raw,
        false,
    )
    .map(Forward::Route)
}

/// Channel variable with the extension whose dialing profile applies to a
/// blind transfer of the channel (ADR 0045).
pub const XFER_VAR: &str = "talkops_xfer_extension_id";

/// The reason if the dialing profile `own` (or the tenant's default
/// profile) blocks `dialed`; `None` if the call is allowed. Emergency
/// numbers are never blocked (ADR 0045).
async fn profile_blocks(
    r: &Routing<'_>,
    tenant: TenantId,
    own: Option<Uuid>,
    dial_plan: &DialPlanSettings,
    dialed: &Dialed,
) -> CoreResult<Option<String>> {
    let Some(number) = dial_permissions::number_to_check(dial_plan, dialed) else {
        return Ok(None);
    };
    let profile: Option<DialingProfile> = dial_permissions::effective(r.pool, tenant, own).await?;
    let decision = dial_permissions::check(profile.as_ref(), &number, r.geo);
    Ok((!decision.allowed).then(|| decision.reason()))
}

/// The `dialing_blocked` prompt, if it exists.
fn blocked_prompt(r: &Routing<'_>, settings: &TenantSettings) -> Option<String> {
    prompts::path(r.sounds, "dialing_blocked", &settings.default_language)
        .filter(|p| p.is_file())
        .map(|p| p.display().to_string())
}

/// Rejects an outbound call that the caller's dialing profile blocks (ADR
/// 0045): `403 Forbidden`, after the `dialing_blocked` prompt as early media
/// if the prompt exists. The call record keeps the reason.
fn blocked_outbound(
    r: &Routing<'_>,
    settings: &TenantSettings,
    caller: &Extension,
    destination: &str,
    reason: &str,
) -> Vec<Action> {
    let destination = sanitize_value(destination);
    let reason = sanitize_value(reason);
    tracing::info!(extension = %caller.number, %destination, %reason, "outbound call blocked by dialing profile");
    let mut a = vec![
        set("talkops_direction", "outbound"),
        set("talkops_destination", destination),
        set("talkops_blocked", reason),
    ];
    if let Some(prompt) = blocked_prompt(r, settings) {
        a.push(("pre_answer", String::new()));
        a.push(("playback", prompt));
    }
    a.push(("respond", "403 Forbidden".to_owned()));
    a
}

fn codec_string(codecs: &[String]) -> String {
    codecs
        .iter()
        .map(|c| c.to_ascii_uppercase())
        .filter(|c| {
            c.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '.')
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// FreeSWITCH otherwise sends the fixed English label "Outbound Call".
/// Set only the called leg's default; a later connected-party update can
/// still provide the actual destination name.
fn outbound_display(language: &str) -> Action {
    (
        "export",
        format!(
            "nolocal:origination_callee_id_name={}",
            if language == "de" {
                "Ausgehender Anruf"
            } else {
                "Outbound Call"
            }
        ),
    )
}

/// Some handsets render only the SIP display name. Keep the public caller
/// number there as well, while call records retain the original name/number.
fn incoming_display_name(
    plan: &DialPlanSettings,
    caller: Option<&str>,
    name: &str,
    display: &str,
) -> String {
    let numeric_name = name
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'));
    if caller.is_none()
        || name == display
        || numeric_name && plan.normalize_incoming(name).as_deref() == caller
    {
        return display.to_owned();
    }
    if name.contains(display) {
        name.to_owned()
    } else {
        format!("{name} ({display})")
    }
}

pub(crate) fn outbound_actions(
    catalog: &PresetCatalog,
    dial_plan: &DialPlanSettings,
    route: &OutboundRoute,
    caller_e164: &str,
    dialed_e164: Option<&str>,
    raw_dial: &str,
    hide_caller_id: bool,
) -> CoreResult<Vec<Action>> {
    let preset = catalog.get(&route.preset).ok_or_else(|| {
        talkops_core::error::CoreError::Validation(format!("unknown preset {}", route.preset))
    })?;
    let sip = preset
        .effective_sip(&route.overrides)
        .map_err(talkops_core::error::CoreError::Validation)?;
    let dialed = match dialed_e164 {
        Some(e164) => dial_plan.format(e164, sip.number_format),
        None => raw_dial.to_owned(), // emergency/service numbers go out as dialed
    };
    let caller_formatted = dial_plan.format(caller_e164, sip.caller_id_format);
    let domain = sip
        .from_domain
        .clone()
        .or(sip.realm.clone())
        .or(sip.registrar.clone())
        .unwrap_or_default();

    let mut a = vec![
        set("talkops_trunk_id", route.trunk_id.to_string()),
        set("talkops_number_id", route.number_id.to_string()),
        set(
            "talkops_destination",
            dialed_e164.unwrap_or(raw_dial).to_owned(),
        ),
        set("effective_caller_id_number", caller_formatted.clone()),
        set("effective_caller_id_name", caller_formatted.clone()),
        set("absolute_codec_string", codec_string(&sip.codecs)),
        set(
            "dtmf_type",
            match sip.dtmf {
                Dtmf::Rfc2833 => "rfc2833",
                Dtmf::Info => "info",
                Dtmf::Inband => "none",
            },
        ),
    ];
    match sip.caller_id_header {
        CallerIdHeader::Pai => a.push(set("sip_cid_type", "pid")),
        CallerIdHeader::Ppi => {
            a.push(set("sip_cid_type", "none"));
            a.push(set(
                "sip_h_P-Preferred-Identity",
                format!(
                    "<sip:{}@{}>",
                    caller_formatted,
                    domain.split(':').next().unwrap_or_default()
                ),
            ));
        }
        CallerIdHeader::From => a.push(set("sip_cid_type", "none")),
    }
    match sip.srtp {
        Srtp::Off => {}
        Srtp::Optional => a.push(set("rtp_secure_media", "optional")),
        Srtp::Required => a.push(set("rtp_secure_media", "mandatory")),
    }
    if hide_caller_id {
        // CLIR (RFC 3325): From and display show "anonymous"; the provider
        // still learns the line from P-Asserted-Identity, and `Privacy: id`
        // tells it not to pass the number on.
        a.retain(|(app, data)| {
            !(*app == "set"
                && (data.starts_with("effective_caller_id_") || data.starts_with("sip_cid_type=")))
        });
        a.push(set("effective_caller_id_name", "Anonymous"));
        a.push(set("effective_caller_id_number", "anonymous"));
        a.push(set("sip_cid_type", "none"));
        if sip.caller_id_header != CallerIdHeader::Ppi {
            a.push(set(
                "sip_h_P-Asserted-Identity",
                format!(
                    "<sip:{}@{}>",
                    caller_formatted,
                    domain.split(':').next().unwrap_or_default()
                ),
            ));
        }
        a.push(set("sip_h_Privacy", "id"));
    }
    a.push(set("hangup_after_bridge", "true"));
    a.push(set("continue_on_fail", "true"));
    a.push((
        "bridge",
        format!(
            "sofia/gateway/{}/{}",
            gateway_name(route.account_id),
            sanitize_value(&dialed)
        ),
    ));
    a.push(("hangup", String::new()));
    Ok(a)
}

async fn plan_public(r: &Routing<'_>, req: &CallRequest) -> CoreResult<Vec<Action>> {
    let pool = r.pool;
    let gw_tenant = req
        .uuid_var("talkops_tenant_id")
        .map(TenantId)
        .unwrap_or(TenantId::DEFAULT);
    let dial_plan = settings::get(pool, gw_tenant)
        .await
        .map(|s| s.dial_plan())
        .unwrap_or_default();

    // Which of our numbers was called? Try the usual places in order.
    let mut found = None;
    for candidate in [
        Some(req.destination.as_str()),
        req.var("sip_to_user"),
        req.var("sip_req_user"),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(e164) = dial_plan.normalize_incoming(candidate) {
            if let Some(hit) = trunks::find_number(pool, &e164).await? {
                found = Some(hit);
                break;
            }
        }
    }
    // Per-number registrations: the account identifies the number.
    if found.is_none() {
        if let Some(account) = req.uuid_var("talkops_account_id") {
            let numbers = trunks::numbers_of_account(pool, account).await?;
            if numbers.len() == 1 {
                found = numbers.into_iter().next();
            }
        }
    }
    // Extensions ringing together with the number's main extension.
    let extra_extensions = found
        .as_ref()
        .map(|(_, n)| n.extra_extensions.clone())
        .unwrap_or_default();
    // (tenant, trunk, number, destination)
    let target = match found {
        Some((tenant, number)) => Some((
            tenant,
            number.trunk_id,
            Some(number.id),
            number.destination_type,
            number.destination_id,
        )),
        // An account without (matching) numbers, e.g. a SIP address: its
        // own destination. Only calls the gateway received carry the id.
        None => match req.uuid_var("talkops_account_id") {
            Some(id) => trunks::active_account(pool, id)
                .await?
                .filter(|(_, a)| a.destination_type != NumberDestination::None)
                .map(|(tenant, a)| {
                    (
                        tenant,
                        a.trunk_id,
                        None,
                        a.destination_type,
                        a.destination_id,
                    )
                }),
            None => None,
        },
    };
    let Some((tenant, trunk_id, number_id, destination_type, destination_id)) = target else {
        tracing::info!(destination = %sanitize_value(&req.destination), "inbound call for unknown number");
        return Ok(reject("404 Not Found"));
    };
    let tenant_settings: TenantSettings = settings::get(pool, tenant).await?;
    let dial_plan = tenant_settings.dial_plan();

    let caller_e164 = dial_plan.normalize_incoming(&req.caller_number);
    let display = caller_e164
        .as_deref()
        .map(|e| dial_plan.for_display(e))
        .unwrap_or_else(|| "anonymous".to_owned());
    let name = Some(sanitize_value(&req.caller_name))
        .filter(|n| !n.is_empty() && *n != req.caller_number)
        .unwrap_or_else(|| display.clone());

    let caller_display = incoming_display_name(&dial_plan, caller_e164.as_deref(), &name, &display);
    let mut actions = vec![
        ("export", format!("talkops_tenant_id={tenant}")),
        (
            "export",
            format!("force_transfer_context={CONTEXT_TRANSFER}"),
        ),
        set("talkops_direction", "inbound"),
        set("talkops_destination", sanitize_value(&req.destination)),
        set("talkops_trunk_id", trunk_id.to_string()),
        // Only for the legs to phones; the trunk leg keeps its codec.
        (
            "export",
            format!("nolocal:absolute_codec_string={TRUNK_TO_PHONE_CODECS}"),
        ),
        set(
            "talkops_caller_number",
            caller_e164.clone().unwrap_or_else(|| "anonymous".into()),
        ),
        set("talkops_caller_name", name.clone()),
        set("effective_caller_id_number", display),
        set("effective_caller_id_name", caller_display.clone()),
        (
            "export",
            format!(
                "hold_music={}",
                hold_music(r.sounds, tenant, &tenant_settings)
            ),
        ),
    ];
    if let Some(id) = number_id {
        actions.push(set("talkops_number_id", id.to_string()));
    }
    let blocked = r
        .spam
        .check(pool, tenant, caller_e164.as_deref())
        .await
        .unwrap_or_else(|err| {
            tracing::warn!(error = %err, "call blocking check failed");
            None
        });
    if let Some(blocked) = blocked {
        tracing::info!(
            caller = caller_e164.as_deref().unwrap_or("anonymous"),
            reason = %blocked.reason(),
            "inbound call blocked"
        );
        actions.push(set("talkops_blocked", sanitize_value(&blocked.reason())));
        actions.push(("respond", "603 Decline".to_owned()));
        return Ok(actions);
    }
    if destination_type == NumberDestination::Extension {
        if let Some(ext) = destination_id {
            actions.push(set("talkops_extension_id", ext.to_string()));
            // A direct call from an allowed external number to a door
            // station: the caller's leg listens for the unlock code.
            if let (Some(station), Some(caller)) =
                (doors::for_extension(pool, ext).await?, caller_e164.as_ref())
            {
                if station.detects_unlock_codes() && station.dtmf_allowed_numbers.contains(caller) {
                    actions.push(set(crate::door_dtmf::MARK, station.id.to_string()));
                }
            }
        }
    }
    // Most providers have no video: only a trunk with video switched on
    // sends video to the called extensions that have it (ADR 0025).
    // The trunk leg accepts video only if the provider offers it and a
    // called phone can get it.
    let trunk_video = offers_video(req)
        && trunks::get(pool, tenant, trunk_id)
            .await
            .is_ok_and(|t| t.video_enabled)
        && video_destination(
            pool,
            tenant,
            destination_type,
            destination_id,
            &extra_extensions,
        )
        .await;
    let mut video = CallVideo::Off;
    if trunk_video {
        actions.push(set("absolute_codec_string", TRUNK_VIDEO_CODECS));
        video = CallVideo::Extensions(TRUNK_TO_PHONE_VIDEO_CODECS);
    }
    let r = &Routing { video, ..*r };
    let routed = match (destination_type, destination_id) {
        (NumberDestination::Extension, Some(main)) if !extra_extensions.is_empty() => {
            ring_extensions(r, tenant, main, &extra_extensions).await?
        }
        _ => {
            route_to(
                r,
                tenant,
                destination_type,
                destination_id,
                &caller_display,
                0,
            )
            .await?
        }
    };
    // A bare rejection needs no call variables.
    if routed.first().is_some_and(|(app, _)| *app == "respond") {
        return Ok(routed);
    }
    actions.extend(routed);
    Ok(actions)
}

/// Target of a transfer from a TalkOps application:
/// `dest:<kind>:<uuid>` or `dial:<internal number>`.
pub fn transfer_target(kind: NumberDestination, id: Uuid) -> String {
    let kind = serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("dest:{kind}:{id}")
}

async fn plan_transfer(r: &Routing<'_>, req: &CallRequest) -> CoreResult<Vec<Action>> {
    let Some(tenant) = req.uuid_var("talkops_tenant_id").map(TenantId) else {
        return Ok(reject("403 Forbidden"));
    };
    let name = req
        .var("talkops_caller_name")
        .unwrap_or_default()
        .to_owned();
    if let Some(rest) = req.destination.strip_prefix("attendant:") {
        let (id, step) = rest.split_once(':').unwrap_or_default();
        return match id.parse::<Uuid>() {
            Ok(id) => attendant_ring(r, tenant, id, step).await,
            Err(_) => Ok(reject("404 Not Found")),
        };
    }
    let target = if let Some(rest) = req.destination.strip_prefix("dest:") {
        let (kind, id) = rest.split_once(':').unwrap_or_default();
        let kind: Option<NumberDestination> = serde_json::from_value(serde_json::json!(kind)).ok();
        kind.zip(id.parse::<Uuid>().ok())
    } else if let Some(number) = req.destination.strip_prefix("dial:") {
        numbering::resolve(r.pool, tenant, number).await?
    } else if req.destination.starts_with("**") {
        let Some(number) = numbering::explicit_internal_number(&req.destination) else {
            return Ok(reject("404 Not Found"));
        };
        // An explicit internal REFER target must not become an external call.
        numbering::resolve(r.pool, tenant, number).await?
    } else if let Some(slot) = park_slot(
        req.destination
            .strip_prefix("park+")
            .unwrap_or(&req.destination),
    ) {
        return Ok(park(slot));
    } else {
        // Blind transfer by a phone: an internal or an external number.
        let dest: String = req
            .destination
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+')
            .collect();
        match numbering::resolve(r.pool, tenant, &dest).await? {
            Some(target) => Some(target),
            None => return transfer_external(r, req, tenant, &dest).await,
        }
    };
    let Some((kind, id)) = target else {
        tracing::warn!(destination = %sanitize_value(&req.destination), "invalid transfer target");
        return Ok(reject("404 Not Found"));
    };
    let mut a = vec![set("talkops_tenant_id", tenant.to_string())];
    if kind == NumberDestination::Extension {
        a.push(set("talkops_dest_extension_id", id.to_string()));
    }
    a.extend(route_to(r, tenant, kind, Some(id), &sanitize_value(&name), 1).await?);
    Ok(a)
}

/// Blind transfer to an external number, via the tenant's default number.
/// The dialing profile of the transferring extension applies; without it,
/// the tenant's default profile (ADR 0045).
async fn transfer_external(
    r: &Routing<'_>,
    req: &CallRequest,
    tenant: TenantId,
    dest: &str,
) -> CoreResult<Vec<Action>> {
    let settings = settings::get(r.pool, tenant).await?;
    let dial_plan = settings.dial_plan();
    let dialed = dial_plan.classify(dest);
    // The device that answered marks the call (`xfer_mark`); a queue agent
    // is `cc_agent` (`a-<extension>`, set by mod_callcenter).
    let transferor_id = req.uuid_var(XFER_VAR).or_else(|| {
        req.var("cc_agent")
            .and_then(|a| a.strip_prefix("a-"))
            .and_then(|id| id.parse().ok())
    });
    let transferor = match transferor_id {
        Some(id) => extensions::get(r.pool, tenant, id).await.ok(),
        None => None,
    };
    let own = transferor.as_ref().and_then(|e| e.dialing_profile_id);
    if let Some(caller) = &transferor {
        notify_emergency(r.pool, tenant, caller, req, &dialed).await;
    }
    if let Some(reason) = profile_blocks(r, tenant, own, &dial_plan, &dialed).await? {
        tracing::info!(
            extension = transferor.as_ref().map(|e| e.number.as_str()).unwrap_or("unknown"),
            destination = %sanitize_value(dest),
            reason,
            "blind transfer blocked by dialing profile"
        );
        // The transferred call is already answered.
        let mut a: Vec<Action> = blocked_prompt(r, &settings)
            .map(|prompt| ("playback", prompt))
            .into_iter()
            .collect();
        a.push(("hangup", "CALL_REJECTED".to_owned()));
        return Ok(a);
    }
    let (dialed_e164, raw) = match dialed {
        Dialed::External(e164) => (Some(e164.clone()), e164),
        Dialed::Service(n) | Dialed::Emergency(n) => (None, n),
        Dialed::Invalid => return Ok(reject("404 Not Found")),
    };
    let Some(number_id) = settings.default_number_id else {
        return Ok(reject("503 Service Unavailable"));
    };
    let Some(route) = trunks::outbound_route(r.pool, tenant, number_id).await? else {
        return Ok(reject("503 Service Unavailable"));
    };
    outbound_actions(
        r.catalog,
        &dial_plan,
        &route,
        &route.e164,
        dialed_e164.as_deref(),
        &raw,
        false,
    )
}

/// Destinations may point to each other (group → fallback → menu …); this
/// bounds the chain so misconfigurations cannot loop.
const MAX_DEPTH: u8 = 5;

/// Alert on an authenticated dialing attempt even when no outbound route exists.
async fn notify_emergency(
    pool: &PgPool,
    tenant: TenantId,
    caller: &Extension,
    req: &CallRequest,
    dialed: &Dialed,
) {
    let Dialed::Emergency(number) = dialed else {
        return;
    };
    let Some(call) = req.uuid_var("uuid") else {
        tracing::warn!("emergency attempt without a call UUID; alert not stored");
        return;
    };
    let result = tokio::time::timeout(
        std::time::Duration::from_millis(250),
        talkops_core::notifications::emergency_dialed(
            pool,
            tenant,
            call,
            &caller.number,
            &caller.display_name,
            number,
        ),
    )
    .await;
    if !matches!(result, Ok(Ok(()))) {
        tracing::warn!("cannot store emergency dialing alert; call routing continues");
    }
}

type Planned<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = CoreResult<Vec<Action>>> + Send + 'a>>;

/// Actions sending the call to a destination. `caller_name` is the name
/// shown to the called phones (ring groups may prefix it).
pub fn route_to<'a>(
    r: &'a Routing<'a>,
    tenant: TenantId,
    kind: NumberDestination,
    id: Option<Uuid>,
    caller_name: &'a str,
    depth: u8,
) -> Planned<'a> {
    Box::pin(async move {
        let unavailable = || Ok(reject("480 Temporarily Unavailable"));
        if depth > MAX_DEPTH {
            tracing::warn!("destination chain too long, rejecting call");
            return unavailable();
        }
        if r.direct_media
            && !matches!(
                kind,
                NumberDestination::Extension
                    | NumberDestination::RingGroup
                    | NumberDestination::TimeCondition
            )
        {
            // These destinations need server-side audio processing.
            return unavailable();
        }
        let Some(id) = id else {
            return unavailable();
        };
        match kind {
            NumberDestination::Fax => {
                let enabled = talkops_core::fax::settings(r.pool, tenant).await?.enabled;
                if !enabled
                    || !talkops_core::fax::endpoints(r.pool, tenant)
                        .await?
                        .iter()
                        .any(|e| e.id == id && e.enabled)
                {
                    return unavailable();
                }
                Ok(vec![
                    set("talkops_app", "fax_in"),
                    set("talkops_fax_endpoint", id.to_string()),
                    ("socket", format!("{} async full", r.socket)),
                ])
            }
            NumberDestination::Extension => match extensions::get(r.pool, tenant, id).await {
                Ok(ext) => ring_extension(r, tenant, &ext).await,
                Err(_) => unavailable(),
            },
            NumberDestination::Voicemail => match extensions::get(r.pool, tenant, id).await {
                Ok(ext) => Ok(voicemail_of(r, tenant, &ext)
                    .await?
                    .unwrap_or_else(|| reject("480 Temporarily Unavailable"))),
                Err(_) => unavailable(),
            },
            NumberDestination::RingGroup => match ring_groups::get(r.pool, tenant, id).await {
                Ok(group) => ring_group(r, tenant, &group, caller_name, depth).await,
                Err(_) => unavailable(),
            },
            NumberDestination::Ivr => {
                if attendant::get(r.pool, tenant, id).await.is_err() {
                    return unavailable();
                }
                Ok(attendant_socket(r, id, None))
            }
            NumberDestination::Queue => match queues::get(r.pool, tenant, id).await {
                Ok(q) => queue(r, tenant, &q, caller_name, depth).await,
                Err(_) => unavailable(),
            },
            NumberDestination::TimeCondition => {
                let Ok(tc) = time_conditions::get(r.pool, tenant, id).await else {
                    return unavailable();
                };
                let zone = settings::get(r.pool, tenant).await?.timezone;
                let state = tc.state(chrono::Utc::now(), &zone);
                let (kind, target) = tc.destination(state.open);
                let mut a = vec![set(
                    "talkops_time_condition",
                    if state.open { "open" } else { "closed" },
                )];
                a.extend(route_to(r, tenant, kind, target, caller_name, depth + 1).await?);
                Ok(a)
            }
            _ => unavailable(),
        }
    })
}

/// Actions for a destination the call continues to after an application
/// returns; a rejection becomes a hangup (the call is already answered).
async fn then_route(
    r: &Routing<'_>,
    tenant: TenantId,
    kind: NumberDestination,
    id: Option<Uuid>,
    caller_name: &str,
    depth: u8,
) -> CoreResult<Vec<Action>> {
    let after = route_to(r, tenant, kind, id, caller_name, depth + 1).await?;
    Ok(if after.first().is_some_and(|(app, _)| *app == "respond") {
        vec![("hangup", String::new())]
    } else {
        after
    })
}

/// A call queue: business hours, a full queue, greeting, waiting with music
/// (mod_callcenter), and what happens when nobody answers in time.
async fn queue(
    r: &Routing<'_>,
    tenant: TenantId,
    q: &queues::Queue,
    caller_name: &str,
    depth: u8,
) -> CoreResult<Vec<Action>> {
    if !q.enabled {
        return route_to(
            r,
            tenant,
            q.timeout_type,
            q.timeout_id,
            caller_name,
            depth + 1,
        )
        .await;
    }
    if let Some(tc) = q.time_condition_id {
        let open = match time_conditions::get(r.pool, tenant, tc).await {
            Ok(tc) => {
                let zone = settings::get(r.pool, tenant).await?.timezone;
                tc.state(chrono::Utc::now(), &zone).open
            }
            Err(_) => true,
        };
        if !open {
            let mut a = vec![set("talkops_queue_closed", "true")];
            a.extend(
                route_to(
                    r,
                    tenant,
                    q.closed_type,
                    q.closed_id,
                    caller_name,
                    depth + 1,
                )
                .await?,
            );
            return Ok(a);
        }
    }
    if q.max_callers > 0 {
        let waiting = r.telephony.queue_waiting(&q.cc_name()).await;
        if waiting.is_some_and(|n| n >= q.max_callers as usize) {
            tracing::info!(queue = %q.name, "queue full, overflow");
            let mut a = vec![set("talkops_queue_full", "true")];
            a.extend(
                route_to(
                    r,
                    tenant,
                    q.overflow_type,
                    q.overflow_id,
                    caller_name,
                    depth + 1,
                )
                .await?,
            );
            return Ok(a);
        }
    }
    let mut a = vec![
        set(
            "talkops_destination",
            q.number.clone().unwrap_or_else(|| sanitize_value(&q.name)),
        ),
        set("talkops_queue_id", q.id.to_string()),
        set("hangup_after_bridge", "true"),
        ("answer", String::new()),
    ];
    if let Some(greeting) = clip_path(r, tenant, q.greeting_clip_id) {
        a.push(("sleep", "500".to_owned()));
        a.push(("playback", greeting));
    }
    // The answering agent comes from `cc_agent` (see `transfer_external`),
    // not from an earlier bridge of the caller.
    a.push(set(XFER_VAR, ""));
    a.push(("callcenter", q.cc_name()));
    // Back here only if the caller left the queue unanswered.
    if q.voicemail_recipients.is_empty() {
        a.extend(then_route(r, tenant, q.timeout_type, q.timeout_id, caller_name, depth).await?);
    } else {
        a.extend([
            set("talkops_app", "queue_vm"),
            set("verbose_events", "true"),
            ("socket", format!("{} async full", r.socket)),
        ]);
    }
    Ok(a)
}

/// Path of an audio clip FreeSWITCH can play, if it exists.
/// What the other party hears while a call is on hold: the tenant's own
/// clip, a chosen built-in piece, or all built-in pieces shuffled.
pub fn hold_music(sounds: &std::path::Path, tenant: TenantId, s: &TenantSettings) -> String {
    let usable = |file: String| {
        let path = sounds.join(file);
        let text = path.to_string_lossy().into_owned();
        (path.is_file() && !text.contains([' ', '$', '{', '}'])).then_some(text)
    };
    s.hold_music_clip_id
        .and_then(|id| usable(talkops_core::audio::clip_file(tenant, id)))
        .or_else(|| talkops_core::audio::music_file(&s.hold_music).and_then(usable))
        .unwrap_or_else(|| super::callcenter::MOH.to_owned())
}

fn clip_path(r: &Routing<'_>, tenant: TenantId, clip: Option<Uuid>) -> Option<String> {
    let path = r.sounds.join(talkops_core::audio::clip_file(tenant, clip?));
    let text = path.to_string_lossy().into_owned();
    (path.is_file() && !text.contains([' ', '$', '{', '}'])).then_some(text)
}

/// Rings the members of a group; unanswered calls go to its fallback.
async fn ring_group(
    r: &Routing<'_>,
    tenant: TenantId,
    group: &RingGroup,
    caller_name: &str,
    depth: u8,
) -> CoreResult<Vec<Action>> {
    let fallback = || {
        route_to(
            r,
            tenant,
            group.fallback_type,
            group.fallback_id,
            caller_name,
            depth + 1,
        )
    };
    if !group.enabled {
        return fallback().await;
    }
    let timeout = group.ring_timeout_secs;
    let legs = ring_legs(r, tenant, &group.members).await?;
    if legs.is_empty() {
        return fallback().await;
    }
    let dial = dial_string(&legs, group.strategy == "sequential", timeout);
    let mut a = vec![
        set(
            "talkops_destination",
            group
                .number
                .clone()
                .unwrap_or_else(|| sanitize_value(&group.name)),
        ),
        set("talkops_ring_group_id", group.id.to_string()),
    ];
    if !group.caller_id_prefix.is_empty() {
        a.push(set(
            "effective_caller_id_name",
            format!(
                "{}{}{caller_name}",
                sanitize_value(&group.caller_id_prefix),
                // Keep the separator space sanitizing trims away.
                if group.caller_id_prefix.ends_with(' ') {
                    " "
                } else {
                    ""
                }
            ),
        ));
    }
    if group.strategy != "sequential" {
        a.push(set("call_timeout", timeout.to_string()));
    }
    a.push(set("hangup_after_bridge", "true"));
    a.push(set("continue_on_fail", "true"));
    a.push(("bridge", dial));
    let after = fallback().await?;
    if after.first().is_some_and(|(app, _)| *app == "respond") {
        a.push(("hangup", String::new()));
    } else {
        a.extend(after);
    }
    Ok(a)
}

/// A number that rings several extensions at once: the main one and
/// `extra`. Unanswered calls go to the main extension's voicemail (its ring
/// time counts); do not disturb and unavailable extensions are skipped.
async fn ring_extensions(
    r: &Routing<'_>,
    tenant: TenantId,
    main: Uuid,
    extra: &[Uuid],
) -> CoreResult<Vec<Action>> {
    let Ok(main_ext) = extensions::get(r.pool, tenant, main).await else {
        return Ok(reject("480 Temporarily Unavailable"));
    };
    let members: Vec<Uuid> = std::iter::once(main).chain(extra.iter().copied()).collect();
    let legs = ring_legs(r, tenant, &members).await?;
    let vm = voicemail_of(r, tenant, &main_ext).await?;
    if legs.is_empty() {
        return Ok(vm.unwrap_or_else(|| reject("480 Temporarily Unavailable")));
    }
    let timeout = main_ext.ring_timeout_secs;
    Ok([
        set("talkops_destination", main_ext.number.clone()),
        set("talkops_dest_extension_id", main_ext.id.to_string()),
        set("call_timeout", timeout.to_string()),
        set("hangup_after_bridge", "true"),
        set("continue_on_fail", "true"),
        ("bridge", dial_string(&legs, false, timeout)),
    ]
    .into_iter()
    .chain(vm.unwrap_or_else(|| vec![("hangup", String::new())]))
    .collect())
}

/// Dial strings of the extensions that can ring now (enabled, not on do
/// not disturb, with devices), one leg per extension.
async fn ring_legs(
    r: &Routing<'_>,
    tenant: TenantId,
    members: &[Uuid],
) -> CoreResult<Vec<Vec<String>>> {
    let mut legs: Vec<Vec<String>> = Vec::new();
    for member in members {
        let Ok(ext) = extensions::get(r.pool, tenant, *member).await else {
            continue;
        };
        if !ext.enabled || ext.dnd {
            continue;
        }
        let video = r.video.codecs_for(&ext);
        let mut endpoints: Vec<String> = extensions::ring_targets(r.pool, ext.id)
            .await?
            .iter()
            .filter_map(|d| ring_endpoint(r, d, video, ext.id))
            .collect();
        if endpoints.is_empty() {
            continue;
        }
        if !r.direct_media {
            endpoints.push(format!("pickup/{}", pickup_group(&ext)));
        }
        legs.push(endpoints);
    }
    Ok(legs)
}

/// Per-leg variable that runs when a device answers: the calling leg
/// (`${uuid}`, expanded by the bridge on that leg) learns the answering
/// extension, so its blind transfer applies this extension's dialing profile
/// (ADR 0045). FreeSWITCH runs all `api_on_answer*` variables.
fn xfer_mark(extension: Uuid) -> String {
    format!("[api_on_answer_talkops_xfer=uuid_setvar ${{uuid}} {XFER_VAR} {extension}]")
}

/// [`device_endpoint`] with the [`xfer_mark`] of the device's extension.
fn marked_endpoint(
    target: &extensions::RingTarget,
    video: Option<&str>,
    extension: Uuid,
) -> String {
    format!("{}{}", xfer_mark(extension), device_endpoint(target, video))
}

/// Direct RTP requires SIP endpoints that can reach each other. Browser
/// accounts need FreeSWITCH for DTLS/SRTP and cannot join this call.
fn ring_endpoint(
    r: &Routing<'_>,
    target: &extensions::RingTarget,
    video: Option<&str>,
    extension: Uuid,
) -> Option<String> {
    if !r.direct_media {
        return Some(marked_endpoint(target, video, extension));
    }
    if target.sip_username.starts_with("web-") {
        return None;
    }
    Some(format!(
        "{}user/{}@{SIP_DOMAIN}",
        xfer_mark(extension),
        sanitize_value(&target.sip_username)
    ))
}

/// Bridge endpoint of a device. A device with a codec profile gets its codec
/// list and jitter buffer as per-leg variables (ADR 0023): the bridge sets
/// the caller's exported variables on the new channel after it is created,
/// so only `[…]` variables with `local_var_clobber` win over the exported
/// codec list. `^^;` keeps the commas of the codec list in the variable.
///
/// `video` is the codec list with video if the call allows video to this
/// device (ADR 0025). The device gets the video codecs of this list that its
/// video setting accepts (ADR 0028).
fn device_endpoint(target: &extensions::RingTarget, video: Option<&str>) -> String {
    let user = format!("user/{}@{SIP_DOMAIN}", sanitize_value(&target.sip_username));
    let device_video = target.effective_video();
    match (codecs::leg_media(target.effective_codec_profile()), video) {
        (Some(m), _) => {
            let list = with_video(m.codecs, video.unwrap_or_default(), device_video);
            let vars: Vec<String> = m
                .vars_with_codecs(&list)
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            format!("[^^;{}]{user}", vars.join(";"))
        }
        (None, Some(list)) => format!(
            "[^^;absolute_codec_string={}]{user}",
            with_video(list, list, device_video)
        ),
        (None, None) => user,
    }
}

/// All legs at once, or one after the other with `timeout` seconds each.
/// With per-leg codec variables (see [`device_endpoint`]) the per-leg
/// variables must win over the exported ones (`local_var_clobber`).
fn dial_string(legs: &[Vec<String>], sequential: bool, timeout: i32) -> String {
    let dial = dial_endpoints(legs, sequential, timeout);
    if legs
        .iter()
        .flatten()
        .any(|e| e.contains("absolute_codec_string="))
    {
        format!("{{local_var_clobber=true}}{dial}")
    } else {
        dial
    }
}

fn dial_endpoints(legs: &[Vec<String>], sequential: bool, timeout: i32) -> String {
    if sequential {
        legs.iter()
            .map(|eps| {
                eps.iter()
                    .map(|e| format!("[leg_timeout={timeout}]{e}"))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
            .join("|")
    } else {
        legs.concat().join(",")
    }
}

/// Hands the call to the Smart Attendant engine (outbound socket), at its
/// first step or at `step`.
fn attendant_socket(r: &Routing<'_>, id: Uuid, step: Option<&str>) -> Vec<Action> {
    vec![
        set("talkops_app", "ivr"),
        set("talkops_ivr_id", id.to_string()),
        // Empty unsets a step left over from another attendant.
        set("talkops_attendant_step", step.unwrap_or_default()),
        set("verbose_events", "true"),
        ("socket", format!("{} async full", r.socket)),
    ]
}

/// The "ring phones" step of a Smart Attendant; unanswered calls return to
/// the attendant at the following step.
async fn attendant_ring(
    r: &Routing<'_>,
    tenant: TenantId,
    id: Uuid,
    step: &str,
) -> CoreResult<Vec<Action>> {
    let Ok(att) = attendant::get(r.pool, tenant, id).await else {
        return Ok(reject("404 Not Found"));
    };
    let index = att.flow.index();
    let Some(Node::Ring {
        extensions,
        strategy,
        ring_secs,
        next,
        ..
    }) = index.get(step).copied()
    else {
        return Ok(reject("404 Not Found"));
    };
    let mut a = vec![set(
        "talkops_destination",
        att.number
            .clone()
            .unwrap_or_else(|| sanitize_value(&att.name)),
    )];
    let legs = ring_legs(r, tenant, extensions).await?;
    if !legs.is_empty() {
        let sequential = *strategy == RingStrategy::Sequential;
        if !sequential {
            a.push(set("call_timeout", ring_secs.to_string()));
        }
        a.push(set("hangup_after_bridge", "true"));
        a.push(set("continue_on_fail", "true"));
        a.push(("bridge", dial_string(&legs, sequential, *ring_secs)));
    }
    match next {
        Some(next) => a.extend(attendant_socket(r, id, Some(next.id()))),
        None => a.push(("hangup", String::new())),
    }
    Ok(a)
}

/// Renders the dialplan response for `context`.
pub fn render(context: &str, actions: &[Action]) -> String {
    let mut w = XmlWriter::document();
    w.open(
        "section",
        &[("name", "dialplan"), ("description", "TalkOps")],
    );
    w.open("context", &[("name", context)]);
    w.open("extension", &[("name", "talkops")]);
    w.open("condition", &[]);
    for (app, data) in actions {
        if data.is_empty() {
            w.empty("action", &[("application", app)]);
        } else {
            w.empty("action", &[("application", app), ("data", data)]);
        }
    }
    w.close("condition");
    w.close("extension");
    w.close("context");
    w.close("section");
    w.finish()
}

/// Helper for tests and the API: format a number the way a trunk expects it.
pub fn format_for(dial_plan: &DialPlanSettings, e164: &str, format: NumberFormat) -> String {
    dial_plan.format(e164, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use talkops_core::extensions::{DeviceKind, RingTarget};

    fn target(user: &str, kind: DeviceKind, profile: Option<CodecProfile>) -> RingTarget {
        RingTarget {
            sip_username: user.into(),
            kind,
            codec_profile: profile,
            video: None,
        }
    }

    #[test]
    fn incoming_display_retains_the_number_and_does_not_duplicate_numeric_names() {
        let plan = DialPlanSettings::default();
        assert_eq!(
            incoming_display_name(&plan, Some("+4930999888"), "Gertrud Zweig", "030999888"),
            "Gertrud Zweig (030999888)"
        );
        assert_eq!(
            incoming_display_name(&plan, Some("+4930999888"), "+4930999888", "030999888"),
            "030999888"
        );
        assert_eq!(
            incoming_display_name(
                &plan,
                Some("+4930999888"),
                "Gertrud (030999888)",
                "030999888"
            ),
            "Gertrud (030999888)"
        );
        assert_eq!(
            incoming_display_name(&plan, None, "Private caller name", "anonymous"),
            "anonymous"
        );
    }

    #[test]
    fn device_endpoints_carry_the_codec_profile() {
        let desk = device_endpoint(&target("20-1", DeviceKind::Desk, None), None);
        assert_eq!(desk, "user/20-1@talkops.local");
        let robust = device_endpoint(
            &target("21-1", DeviceKind::Wifi, Some(CodecProfile::Robust)),
            None,
        );
        assert_eq!(
            robust,
            "[^^;absolute_codec_string=iLBC@20i,iLBC@30i,PCMA,PCMU;jitterbuffer_msec=60:200;\
             rtp_jitter_buffer_during_bridge=true]user/21-1@talkops.local"
        );

        // Without a profile the dial string stays as before.
        let plain = vec![vec![desk.clone()]];
        assert_eq!(dial_string(&plain, false, 20), "user/20-1@talkops.local");
        // Sequential groups keep the leg timeout as a second `[…]` block.
        let legs = vec![vec![desk], vec![robust.clone()]];
        assert_eq!(
            dial_string(&legs, true, 15),
            format!(
                "{{local_var_clobber=true}}[leg_timeout=15]user/20-1@talkops.local|\
                 [leg_timeout=15]{robust}"
            )
        );
    }

    #[test]
    fn video_goes_only_to_legs_that_allow_it() {
        let desk = target("20-1", DeviceKind::Desk, None);
        assert_eq!(
            device_endpoint(&desk, Some(AUDIO_VIDEO_CODECS)),
            "[^^;absolute_codec_string=OPUS,G722,PCMA,PCMU,H264,VP8]user/20-1@talkops.local"
        );
        // A Wi-Fi handset keeps its audio-only codec profile.
        let handset = target("21-1", DeviceKind::Wifi, None);
        let endpoint = device_endpoint(&handset, Some(AUDIO_VIDEO_CODECS));
        assert!(endpoint.starts_with("[^^;absolute_codec_string=G722,PCMA,PCMU;"));
        // The per-leg list must win over the exported audio list.
        let legs = vec![vec![device_endpoint(&desk, Some(AUDIO_VIDEO_CODECS))]];
        assert!(dial_string(&legs, false, 20).starts_with("{local_var_clobber=true}"));
    }

    #[test]
    fn device_video_settings_select_the_video_codecs() {
        let with = |video: Option<DeviceVideo>, profile: Option<CodecProfile>| {
            let mut t = target("8002", DeviceKind::Door, profile);
            t.video = video;
            device_endpoint(&t, Some(AUDIO_VIDEO_CODECS))
        };
        assert_eq!(
            with(Some(DeviceVideo::H264), None),
            "[^^;absolute_codec_string=OPUS,G722,PCMA,PCMU,H264]user/8002@talkops.local"
        );
        assert_eq!(
            with(Some(DeviceVideo::Vp8), None),
            "[^^;absolute_codec_string=OPUS,G722,PCMA,PCMU,VP8]user/8002@talkops.local"
        );
        // Off: an explicit audio list, so the exported list cannot add video.
        assert_eq!(
            with(Some(DeviceVideo::Off), None),
            "[^^;absolute_codec_string=OPUS,G722,PCMA,PCMU]user/8002@talkops.local"
        );
        // A codec profile with video switched on keeps its audio codecs.
        assert_eq!(
            with(Some(DeviceVideo::H264), Some(CodecProfile::G711)),
            "[^^;absolute_codec_string=PCMA,PCMU,H264]user/8002@talkops.local"
        );
        // A codec profile without a video setting stays audio-only.
        assert_eq!(
            with(None, Some(CodecProfile::G711)),
            "[^^;absolute_codec_string=PCMA,PCMU]user/8002@talkops.local"
        );
        // A call without video gets no video, whatever the setting.
        let mut t = target("8002", DeviceKind::Door, Some(CodecProfile::G711));
        t.video = Some(DeviceVideo::H264);
        assert_eq!(
            device_endpoint(&t, None),
            "[^^;absolute_codec_string=PCMA,PCMU]user/8002@talkops.local"
        );
    }

    #[test]
    fn caller_device_settings_apply_to_the_caller_leg() {
        let plan = || {
            let mut a = vec![set("talkops_direction", "internal")];
            a.extend(video_media(AUDIO_CODECS, AUDIO_VIDEO_CODECS));
            a.push(("bridge", "user/20@talkops.local".to_owned()));
            a
        };
        // Standard device, automatic video: unchanged.
        let req = CallRequest::default().with_var("talkops_codec_profile", "standard");
        assert_eq!(with_caller_codecs(&req, plan()), plan());
        // A browser set to H264 only.
        let req = req.with_var("talkops_video", "h264");
        let out = with_caller_codecs(&req, plan());
        assert_eq!(
            planned_var(&out, "absolute_codec_string"),
            Some("OPUS,G722,PCMA,PCMU,H264")
        );
        assert_eq!(planned_var(&out, "inherit_codec"), Some("true"));
        // A G.711 device with H264: profile audio plus H264, no
        // `inherit_codec`, and the called legs get audio only.
        let req = CallRequest::default()
            .with_var("talkops_codec_profile", "g711")
            .with_var("talkops_video", "h264");
        let out = with_caller_codecs(&req, plan());
        assert_eq!(out[0], set("absolute_codec_string", "PCMA,PCMU,H264"));
        assert_eq!(planned_var(&out, "inherit_codec"), None);
        assert!(!out.iter().any(|(app, data)| *app == "export"
            && data.starts_with("nolocal:absolute_codec_string=")
            && data.contains("H264")));
        // Older directory data without `talkops_video`: a profile means no
        // video, as before.
        let req = CallRequest::default().with_var("talkops_codec_profile", "hd");
        assert_eq!(caller_device_video(&req), DeviceVideo::Off);
        assert_eq!(
            caller_device_video(&CallRequest::default()),
            DeviceVideo::Auto
        );
    }

    #[test]
    fn call_video_selects_the_extensions() {
        let mut ext = Extension {
            id: Uuid::nil(),
            number: "20".into(),
            display_name: String::new(),
            user_id: None,
            outbound_number_id: None,
            hide_caller_id: false,
            ring_timeout_secs: 20,
            enabled: true,
            dnd: false,
            forward_all: None,
            record_calls: "inherit".into(),
            video_enabled: false,
            dialing_profile_id: None,
        };
        let codecs = AUDIO_VIDEO_CODECS;
        assert_eq!(CallVideo::Off.codecs_for(&ext), None);
        assert_eq!(CallVideo::Extensions(codecs).codecs_for(&ext), None);
        assert_eq!(CallVideo::All(codecs).codecs_for(&ext), Some(codecs));
        ext.video_enabled = true;
        assert_eq!(CallVideo::Off.codecs_for(&ext), None);
        assert_eq!(CallVideo::Extensions(codecs).codecs_for(&ext), Some(codecs));
    }

    #[test]
    fn only_an_active_video_stream_is_a_video_offer() {
        let req = |sdp: &str| CallRequest::default().with_var("switch_r_sdp", sdp);
        let audio = "v=0\r\nm=audio 4000 RTP/AVP 0\r\n";
        assert!(!offers_video(&CallRequest::default()));
        assert!(!offers_video(&req(audio)));
        assert!(offers_video(&req(&format!(
            "{audio}m=video 4002 RTP/AVP 96\r\n"
        ))));
        assert!(!offers_video(&req(&format!(
            "{audio}m=video 0 RTP/AVP 96\r\n"
        ))));
    }

    #[test]
    fn door_calls_offer_the_video_codec_of_the_station() {
        let req = |sdp: &str| CallRequest::default().with_var("switch_r_sdp", sdp);
        // Offer of a Dahua VTO4202F (firmware V4.600).
        let dahua = "v=0\r\nm=audio 20000 RTP/AVP 0 97 101\r\na=rtpmap:97 PCM/16000\r\n\
                     m=video 20001 RTP/AVP 96\r\na=framerate:25.000000\r\n\
                     a=rtpmap:96 H264/90000\r\na=sendrecv\r\n";
        assert_eq!(door_codecs(&req(dahua)), "OPUS,G722,PCMA,PCMU,H264");
        let vp8 = "v=0\r\nm=video 4002 RTP/AVP 100\r\na=rtpmap:100 VP8/90000\r\n";
        assert_eq!(door_codecs(&req(vp8)), "OPUS,G722,PCMA,PCMU,VP8");
        let both = "v=0\r\nm=video 4002 RTP/AVP 96 100\r\na=rtpmap:96 H264/90000\r\n\
                    a=rtpmap:100 VP8/90000\r\n";
        assert_eq!(door_codecs(&req(both)), AUDIO_VIDEO_CODECS);
        // A VP8 name in the audio section does not count.
        let audio_only = "v=0\r\nm=audio 4000 RTP/AVP 100\r\na=rtpmap:100 VP8/90000\r\n\
                          m=video 4002 RTP/AVP 96\r\n";
        assert_eq!(door_codecs(&req(audio_only)), AUDIO_H264_CODECS);
        // Rejected streams and unadvertised payloads must not add VP8.
        let rejected = format!("{dahua}m=video 0 RTP/AVP 100\r\na=rtpmap:100 VP8/90000\r\n");
        assert_eq!(door_codecs(&req(&rejected)), AUDIO_H264_CODECS);
        let unlisted = format!("{dahua}a=rtpmap:100 VP8/90000\r\n");
        assert_eq!(door_codecs(&req(&unlisted)), AUDIO_H264_CODECS);
    }

    #[test]
    fn video_codec_lists_add_video_to_the_audio_lists() {
        assert_eq!(AUDIO_VIDEO_CODECS, format!("{AUDIO_CODECS},{VIDEO_CODECS}"));
        assert_eq!(
            TRUNK_TO_PHONE_VIDEO_CODECS,
            format!("{TRUNK_TO_PHONE_CODECS},{VIDEO_CODECS}")
        );
        assert_eq!(TRUNK_VIDEO_CODECS, "G722,PCMA,PCMU,H264,VP8");
    }
}
