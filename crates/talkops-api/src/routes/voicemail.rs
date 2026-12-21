//! Voicemail boxes and messages (owner or admin) and SMTP settings (admin).

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::json;
use talkops_core::extensions::{self, Extension};
use talkops_core::mail::{self, SmtpInput, SmtpSettings};
use talkops_core::voicemail::{self, Message, VoicemailBox, VoicemailBoxInput};
use talkops_core::voicemail_config::{self as vmc, VoicemailConfig};
use talkops_core::{audit, jobs, prompts, settings};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::active_calls::{Directory, Party};
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::voicemail::{VmContext, delete_message as remove_message, update_mwi};
use talkops_core::roles::Permission;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_box, update_box))
        .routes(routes!(greeting_audio))
        .routes(routes!(list_messages))
        .routes(routes!(update_message, delete_message))
        .routes(routes!(message_audio))
        .routes(routes!(message_transcript))
        .routes(routes!(get_smtp, update_smtp))
        .routes(routes!(test_smtp))
        .routes(routes!(get_vm_config, update_vm_config))
}

/// Voicemail is private: the extension's user, or an admin.
async fn owned_extension(state: &AppState, auth: &AuthUser, id: Uuid) -> ApiResult<Extension> {
    let ext = extensions::get(&state.db, auth.tenant, id).await?;
    if ext.user_id == Some(auth.id) || auth.can(Permission::VoicemailAccessAll) {
        Ok(ext)
    } else {
        Err(ApiError::Forbidden)
    }
}

#[derive(Serialize, ToSchema)]
pub struct VoicemailBoxView {
    #[serde(flatten)]
    pub settings: VoicemailBox,
    pub has_pin: bool,
    /// How long the extension rings before voicemail answers.
    pub ring_timeout_secs: i32,
    pub new_messages: u32,
    pub saved_messages: u32,
}

/// Voicemail settings of an extension.
#[utoipa::path(get, path = "/api/v1/extensions/{id}/voicemail", tag = "voicemail", params(("id" = Uuid, Path)), responses((status = 200, body = VoicemailBoxView)))]
pub async fn get_box(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<VoicemailBoxView>> {
    let ext = owned_extension(&state, &auth, id).await?;
    let vbox = voicemail::get_box(&state.db, auth.tenant, id).await?;
    let (new_messages, saved_messages) = voicemail::counts(&state.db, id).await?;
    Ok(Json(VoicemailBoxView {
        has_pin: vbox.has_pin(),
        ring_timeout_secs: ext.ring_timeout_secs,
        settings: vbox,
        new_messages,
        saved_messages,
    }))
}

/// Changes voicemail settings. A TTS greeting is rendered in the background.
#[utoipa::path(put, path = "/api/v1/extensions/{id}/voicemail", tag = "voicemail", params(("id" = Uuid, Path)), request_body = VoicemailBoxInput, responses((status = 200, body = VoicemailBoxView)))]
pub async fn update_box(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<VoicemailBoxInput>,
) -> ApiResult<Json<VoicemailBoxView>> {
    let ext = owned_extension(&state, &auth, id).await?;
    let lang = settings::get(&state.db, auth.tenant)
        .await?
        .default_language;
    if let Some(secs) = input.ring_timeout_secs {
        extensions::set_ring_timeout(&state.db, auth.tenant, id, secs).await?;
    }
    let was_enabled = voicemail::get_box(&state.db, auth.tenant, id)
        .await?
        .enabled;
    let vbox = voicemail::update_box(&state.db, auth.tenant, id, &input, &lang).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update_voicemail",
        "extension",
        Some(id.to_string()),
        json!({
            "number": ext.number,
            "enabled": vbox.enabled,
            "pin_changed": input.pin.is_some(),
            "greeting": vbox.greeting,
            "email_notify": vbox.email_notify,
            "ring_timeout_secs": input.ring_timeout_secs,
            "speech_speed": vbox.speech_speed,
        }),
    )
    .await?;
    // Switching the box off or on changes the indicator of the phones.
    if vbox.enabled != was_enabled {
        update_mwi(&VmContext::from(&state), id).await;
    }
    let (new_messages, saved_messages) = voicemail::counts(&state.db, id).await?;
    Ok(Json(VoicemailBoxView {
        has_pin: vbox.has_pin(),
        ring_timeout_secs: input.ring_timeout_secs.unwrap_or(ext.ring_timeout_secs),
        settings: vbox,
        new_messages,
        saved_messages,
    }))
}

pub(crate) async fn wav(path: std::path::PathBuf) -> ApiResult<Response> {
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let len = file
        .metadata()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .len();
    Ok((
        [
            (header::CONTENT_TYPE, "audio/wav".to_owned()),
            (header::CONTENT_LENGTH, len.to_string()),
            (header::ACCEPT_RANGES, "bytes".to_owned()),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        Body::from_stream(tokio_util::io::ReaderStream::new(file)),
    )
        .into_response())
}

/// Parses a single `Range: bytes=…` request against a file of `len` bytes.
/// Returns the inclusive byte range, `Err` for an unsatisfiable range, and
/// `Ok(None)` without a usable header (the full file).
pub(crate) fn byte_range(header: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    // Several ranges: answer with the full file.
    if spec.contains(',') || len == 0 {
        return Ok(None);
    }
    let (start, end) = spec.split_once('-').ok_or(())?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().map_err(|_| ())?;
            if n == 0 {
                return Err(());
            }
            (len.saturating_sub(n), len - 1)
        }
        (s, "") => (s.parse().map_err(|_| ())?, len - 1),
        (s, e) => (
            s.parse().map_err(|_| ())?,
            e.parse::<u64>().map_err(|_| ())?.min(len - 1),
        ),
    };
    if start > end || start >= len {
        return Err(());
    }
    Ok(Some((start, end)))
}

/// A WAV file with HTTP range support, so the browser can start playback
/// at any position without loading the whole file.
pub(crate) async fn wav_range(
    path: std::path::PathBuf,
    headers: &axum::http::HeaderMap,
) -> ApiResult<Response> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let len = file
        .metadata()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .len();
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    match byte_range(range, len) {
        Ok(None) => wav(path).await,
        Err(()) => Ok((
            axum::http::StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{len}"))],
        )
            .into_response()),
        Ok(Some((start, end))) => {
            file.seek(std::io::SeekFrom::Start(start))
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
            let part = end - start + 1;
            Ok((
                axum::http::StatusCode::PARTIAL_CONTENT,
                [
                    (header::CONTENT_TYPE, "audio/wav".to_owned()),
                    (header::CONTENT_LENGTH, part.to_string()),
                    (header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}")),
                    (header::ACCEPT_RANGES, "bytes".to_owned()),
                    (header::CACHE_CONTROL, "no-store".to_owned()),
                ],
                Body::from_stream(tokio_util::io::ReaderStream::new(file.take(part))),
            )
                .into_response())
        }
    }
}

/// The custom greeting (recorded or TTS) as WAV.
#[utoipa::path(get, path = "/api/v1/extensions/{id}/voicemail/greeting", tag = "voicemail", params(("id" = Uuid, Path)), responses((status = 200, content_type = "audio/wav", body = Vec<u8>)))]
pub async fn greeting_audio(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    owned_extension(&state, &auth, id).await?;
    let vbox = voicemail::get_box(&state.db, auth.tenant, id).await?;
    let default_lang = settings::get(&state.db, auth.tenant)
        .await?
        .default_language;
    let lang = vbox.language.as_deref().unwrap_or(&default_lang);
    wav(voicemail::greeting_path(
        &state.media.voicemail,
        auth.tenant,
        &vbox,
        lang,
    )?)
    .await
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MessageQuery {
    pub extension_id: Uuid,
}

/// A voicemail message with its resolved caller.
#[derive(Serialize, ToSchema)]
pub struct MessageEntry {
    #[serde(flatten)]
    pub message: Message,
    /// Caller: an extension, or an external number with its phone book name.
    pub caller: Party,
}

/// Messages of a box, new ones first.
#[utoipa::path(get, path = "/api/v1/voicemail/messages", tag = "voicemail", params(MessageQuery), responses((status = 200, body = [MessageEntry])))]
pub async fn list_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<MessageQuery>,
) -> ApiResult<Json<Vec<MessageEntry>>> {
    owned_extension(&state, &auth, q.extension_id).await?;
    let (directory, messages) = tokio::try_join!(Directory::load(&state, auth.tenant), async {
        Ok(voicemail::list_messages(&state.db, auth.tenant, q.extension_id).await?)
    })?;
    Ok(Json(
        messages
            .into_iter()
            .map(|message| MessageEntry {
                caller: directory.voicemail_caller(
                    &message.caller_number,
                    &message.caller_name,
                    Some(message.extension_id),
                ),
                message,
            })
            .collect(),
    ))
}

async fn owned_message(
    state: &AppState,
    auth: &AuthUser,
    id: Uuid,
) -> ApiResult<(Message, Extension)> {
    let msg = voicemail::get_message(&state.db, auth.tenant, id)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let ext = owned_extension(state, auth, msg.extension_id).await?;
    Ok((msg, ext))
}

/// Audit an admin listening to someone else's voicemail.
async fn audit_foreign(
    state: &AppState,
    auth: &AuthUser,
    ext: &Extension,
    action: &str,
    id: Uuid,
) -> ApiResult<()> {
    if ext.user_id != Some(auth.id) {
        audit::record(
            &state.db,
            &auth.actor(),
            action,
            "voicemail",
            Some(id.to_string()),
            json!({"extension": ext.number}),
        )
        .await?;
    }
    Ok(())
}

/// A message recording as WAV.
#[utoipa::path(get, path = "/api/v1/voicemail/messages/{id}/audio", tag = "voicemail", params(("id" = Uuid, Path)), responses((status = 200, content_type = "audio/wav", body = Vec<u8>)))]
pub async fn message_audio(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let (msg, ext) = owned_message(&state, &auth, id).await?;
    audit_foreign(&state, &auth, &ext, "listen", id).await?;
    wav(state.media.voicemail.join(&msg.file)).await
}

/// A message's transcript.
#[utoipa::path(get, path = "/api/v1/voicemail/messages/{id}/transcript", tag = "voicemail", params(("id" = Uuid, Path)), responses((status = 200, body = talkops_core::recordings::Transcript)))]
pub async fn message_transcript(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<talkops_core::recordings::Transcript>> {
    let (msg, ext) = owned_message(&state, &auth, id).await?;
    audit_foreign(&state, &auth, &ext, "read_transcript", id).await?;
    Ok(Json(
        talkops_core::recordings::transcript_of(
            &state.db,
            auth.tenant,
            talkops_core::recordings::Source::Voicemail(msg.id),
        )
        .await?,
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct MessageUpdate {
    /// `true` = heard (saved), `false` = new again.
    pub heard: bool,
}

/// Marks a message as heard or new; updates the phone's MWI lamp.
#[utoipa::path(put, path = "/api/v1/voicemail/messages/{id}", tag = "voicemail", params(("id" = Uuid, Path)), request_body = MessageUpdate, responses((status = 200, body = Message)))]
pub async fn update_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<MessageUpdate>,
) -> ApiResult<Json<Message>> {
    let (_, ext) = owned_message(&state, &auth, id).await?;
    let msg = voicemail::set_message_status(&state.db, auth.tenant, id, input.heard).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "voicemail",
        Some(id.to_string()),
        json!({"extension": ext.number, "heard": input.heard}),
    )
    .await?;
    update_mwi(&VmContext::from(&state), ext.id).await;
    Ok(Json(msg))
}

/// Deletes a message and its recording.
#[utoipa::path(delete, path = "/api/v1/voicemail/messages/{id}", tag = "voicemail", params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn delete_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let (_, ext) = owned_message(&state, &auth, id).await?;
    let ctx = VmContext::from(&state);
    remove_message(&ctx, auth.tenant, id).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "delete",
        "voicemail",
        Some(id.to_string()),
        json!({"extension": ext.number}),
    )
    .await?;
    update_mwi(&ctx, ext.id).await;
    Ok(StatusCode::NO_CONTENT)
}

/// SMTP settings for notification mails (admin).
#[utoipa::path(get, path = "/api/v1/settings/smtp", tag = "settings", responses((status = 200, body = SmtpSettings)))]
pub async fn get_smtp(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<SmtpSettings>> {
    auth.require_perm(Permission::VoicemailSettings)?;
    Ok(Json(mail::get(&state.db, auth.tenant).await?))
}

/// Changes the SMTP settings (admin). The password is stored encrypted.
#[utoipa::path(put, path = "/api/v1/settings/smtp", tag = "settings", request_body = SmtpInput, responses((status = 200, body = SmtpSettings)))]
pub async fn update_smtp(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(input): Json<SmtpInput>,
) -> ApiResult<Json<SmtpSettings>> {
    auth.require_perm(Permission::VoicemailSettings)?;
    let s = mail::update(&state.db, auth.tenant, &state.secrets, &input).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "smtp",
        None,
        json!({"host": s.host, "port": s.port, "security": s.security,
               "password_changed": input.password.is_some()}),
    )
    .await?;
    Ok(Json(s))
}

#[derive(Deserialize, ToSchema)]
pub struct SmtpTest {
    /// Recipient of the test mail.
    pub to: String,
}

/// Sends a test mail with the saved settings (admin).
#[utoipa::path(post, path = "/api/v1/settings/smtp/test", tag = "settings", request_body = SmtpTest, responses((status = 204)))]
pub async fn test_smtp(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(input): Json<SmtpTest>,
) -> ApiResult<StatusCode> {
    auth.require_perm(Permission::VoicemailSettings)?;
    let cfg = mail::config(&state.db, auth.tenant, &state.secrets)
        .await?
        .ok_or_else(|| ApiError::BadRequest("SMTP is not configured".into()))?;
    let lang = settings::get(&state.db, auth.tenant)
        .await?
        .default_language;
    crate::mailer::send_test(&state.db, auth.tenant, &cfg, &input.to, &lang)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    audit::record(&state.db, &auth.actor(), "test", "smtp", None, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A prompt that can be reworded, with its default texts.
#[derive(Debug, Serialize, ToSchema)]
pub struct EditablePrompt {
    pub key: &'static str,
    /// `{placeholders}` the text may use.
    pub placeholders: &'static [&'static str],
    /// Default text per language (with placeholders).
    pub defaults: std::collections::BTreeMap<&'static str, String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VmConfigView {
    pub config: VoicemailConfig,
    pub prompts: Vec<EditablePrompt>,
}

fn vm_config_view(config: VoicemailConfig) -> VmConfigView {
    let prompts = vmc::EDITABLE
        .iter()
        .map(|(key, placeholders)| EditablePrompt {
            key,
            placeholders,
            defaults: prompts::LANGUAGES
                .iter()
                .filter_map(|l| Some((*l, prompts::template(key, l)?.into_owned())))
                .collect(),
        })
        .collect();
    VmConfigView { config, prompts }
}

/// Voicemail control: menu keys, prompt texts, voices, caller announcement (admin).
#[utoipa::path(get, path = "/api/v1/settings/voicemail", tag = "voicemail", responses((status = 200, body = VmConfigView)))]
pub async fn get_vm_config(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<VmConfigView>> {
    auth.require_perm(Permission::VoicemailSettings)?;
    Ok(Json(vm_config_view(
        vmc::get(&state.db, auth.tenant).await?,
    )))
}

/// Changes the voicemail control; changed prompts are rendered in the
/// background (until then the default prompt plays).
#[utoipa::path(put, path = "/api/v1/settings/voicemail", tag = "voicemail", request_body = VoicemailConfig, responses((status = 200, body = VmConfigView)))]
pub async fn update_vm_config(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(input): Json<VoicemailConfig>,
) -> ApiResult<Json<VmConfigView>> {
    auth.require_perm(Permission::VoicemailSettings)?;
    let config = input.normalized();
    vmc::set(&state.db, auth.tenant, &config).await?;
    let mut job = jobs::NewJob::new(vmc::JOB_TTS_PROMPTS, json!({}));
    job.tenant_id = auth.tenant;
    jobs::enqueue(&state.db, job).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "voicemail_config",
        None,
        json!({"keys": config.keys, "voices": config.voices, "speeds": config.speeds, "announce": config.announce,
               "texts_changed": config.texts.values().map(|t| t.len()).sum::<usize>()}),
    )
    .await?;
    Ok(Json(vm_config_view(config)))
}
