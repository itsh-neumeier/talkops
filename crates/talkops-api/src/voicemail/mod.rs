//! Voicemail call flows, run over the outbound Event Socket:
//!
//! - `vm_deposit`: greeting, beep, record, store, notify (MWI, mail).
//! - `vm_check` (`*97`): the caller's own box, no PIN.
//! - `vm_login` (`*98`): any box after extension number and PIN.
//!
//! [`handle`] also dispatches Smart Attendants (`ivr`, see [`crate::attendant`]).
//!
//! Prompts come from the media worker (`talkops_core::prompts`); missing
//! prompt files are skipped, so a box keeps working without TTS.

pub mod ivr;

use std::path::PathBuf;
use std::sync::Arc;

use sqlx::PgPool;
use talkops_core::error::CoreResult;
use talkops_core::tenant::TenantId;
use talkops_core::voicemail::{self, NewMessage, VoicemailBox};
use talkops_core::voicemail_config::{self as vmc, CountPhrase, VoicemailConfig};
use talkops_core::{extensions, jobs, settings};
use talkops_esl::EslError;
use talkops_esl::outbound::OutboundSession;
use uuid::Uuid;

use crate::attendant::Outcome;
use crate::fsxml::sanitize_value;
use crate::telephony::{Telephony, mwi_state};
use crate::{AppState, MediaPaths};
use ivr::{Call, Ivr, Seq};

/// Messages shorter than this are discarded (hang-ups at the greeting).
const MIN_MESSAGE_SECS: u32 = 1;

/// What the flows need from the server.
#[derive(Clone)]
pub struct VmContext {
    pub db: PgPool,
    pub secrets: talkops_core::crypto::SecretBox,
    pub media: Arc<MediaPaths>,
    pub telephony: Telephony,
}

impl From<&AppState> for VmContext {
    fn from(state: &AppState) -> Self {
        Self {
            db: state.db.clone(),
            secrets: state.secrets.clone(),
            media: state.media.clone(),
            telephony: state.telephony.clone(),
        }
    }
}

impl VmContext {
    fn path(&self, relative: &str) -> PathBuf {
        self.media.voicemail.join(relative)
    }
}

/// Entry point for calls handed over by FreeSWITCH.
pub async fn handle(mut session: OutboundSession, ctx: VmContext) {
    let app = session.var("talkops_app").unwrap_or_default().to_owned();
    let uuid = session.uuid().to_owned();
    tracing::info!(%uuid, app, "interactive call");
    let result = match app.as_str() {
        "vm_deposit" | "vm_check" | "vm_login" => {
            run(&mut session, &ctx, &app).await.map(|()| Outcome::Done)
        }
        "ivr" => run_attendant(&mut session, &ctx).await,
        "queue_vm" => queue_voicemail(&mut session, &ctx)
            .await
            .map(|()| Outcome::Done),
        "door_open" => open_door(&mut session, &ctx).await.map(|()| Outcome::Done),
        other => {
            tracing::warn!(%uuid, app = other, "unknown interactive application");
            Ok(Outcome::Done)
        }
    };
    match result {
        Ok(Outcome::Transferred) => return,
        Ok(Outcome::Done) | Err(FlowError::Esl(EslError::Hangup)) => {}
        Err(err) => tracing::error!(%uuid, app, error = %err, "interactive call failed"),
    }
    session.hangup("NORMAL_CLEARING").await;
}

#[derive(Debug, thiserror::Error)]
pub enum FlowError {
    #[error(transparent)]
    Esl(#[from] EslError),
    #[error(transparent)]
    Core(#[from] talkops_core::error::CoreError),
    #[error("{0}")]
    Other(String),
}

impl From<std::io::Error> for FlowError {
    fn from(err: std::io::Error) -> Self {
        FlowError::Esl(EslError::Io(err))
    }
}

type FlowResult<T> = Result<T, FlowError>;

async fn run_attendant<C: Call>(call: &mut C, ctx: &VmContext) -> FlowResult<Outcome> {
    let tenant = call
        .var("talkops_tenant_id")
        .and_then(|v| v.parse().ok())
        .map(TenantId)
        .ok_or_else(|| FlowError::Other("call without tenant".into()))?;
    let attendant = call
        .var("talkops_ivr_id")
        .and_then(|v| v.parse::<Uuid>().ok())
        .ok_or_else(|| FlowError::Other("call without attendant".into()))?;
    // Back from ringing phones nobody answered: continue at this step.
    let step = call.var("talkops_attendant_step").filter(|s| !s.is_empty());
    crate::attendant::run(call, ctx, tenant, attendant, step.as_deref()).await
}

/// A queue nobody answered in time: a message for its voicemail recipients.
async fn queue_voicemail<C: Call>(call: &mut C, ctx: &VmContext) -> FlowResult<()> {
    let var = |c: &C, n: &str| c.var(n).and_then(|v| v.parse::<Uuid>().ok());
    let (Some(tenant), Some(queue)) = (
        var(call, "talkops_tenant_id").map(TenantId),
        var(call, "talkops_queue_id"),
    ) else {
        return Err(FlowError::Other(
            "queue voicemail without tenant/queue".into(),
        ));
    };
    let q = talkops_core::queues::get(&ctx.db, tenant, queue).await?;
    let lang = settings::get(&ctx.db, tenant).await?.default_language;
    let config = Arc::new(vmc::get(&ctx.db, tenant).await?);
    let mut ivr = Ivr::new(call, &ctx.media.sounds, &lang).with_config(config);
    ivr.set("playback_terminators", "#").await?;
    let mut greeting = Seq::default();
    match q
        .voicemail_clip_id
        .map(|id| {
            ctx.media
                .sounds
                .join(talkops_core::audio::clip_file(tenant, id))
        })
        .filter(|p| p.is_file())
    {
        Some(clip) => ivr.file(&mut greeting, &clip),
        None => ivr.prompt(&mut greeting, "vm_greeting_default"),
    }
    ivr.play(&greeting).await?;
    store_message(&mut ivr, ctx, tenant, &q.voicemail_recipients, 120).await
}

/// `*85`/`*86`: opens a door and says whether it worked.
async fn open_door<C: Call>(call: &mut C, ctx: &VmContext) -> FlowResult<()> {
    let var = |c: &C, n: &str| c.var(n).and_then(|v| v.parse::<Uuid>().ok());
    let (Some(tenant), Some(station), Some(caller)) = (
        var(call, "talkops_tenant_id").map(TenantId),
        var(call, "talkops_open_door_id"),
        var(call, "talkops_extension_id"),
    ) else {
        return Err(FlowError::Other("door open without tenant/station".into()));
    };
    let door: i16 = call
        .var("talkops_door")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let station = talkops_core::doors::get(&ctx.db, tenant, station).await?;
    let lang = settings::get(&ctx.db, tenant).await?.default_language;
    let door_ctx = crate::doors::DoorCtx {
        db: ctx.db.clone(),
        secrets: ctx.secrets.clone(),
        media: ctx.media.clone(),
    };
    let ok = door_ctx
        .open(
            tenant,
            &station,
            door,
            serde_json::json!({ "extension_id": caller }),
        )
        .await
        .is_ok();
    call.execute("answer", "").await?;
    call.execute("playback", "silence_stream://300").await?;
    let mut ivr = Ivr::new(call, &ctx.media.sounds, &lang);
    let seq = ivr.keys(&[if ok { "door_opened" } else { "door_failed" }]);
    ivr.play(&seq).await?;
    Ok(())
}

/// Runs one voicemail application on `call`.
pub async fn run<C: Call>(call: &mut C, ctx: &VmContext, app: &str) -> FlowResult<()> {
    let tenant = call
        .var("talkops_tenant_id")
        .and_then(|v| v.parse().ok())
        .map(TenantId)
        .ok_or_else(|| FlowError::Other("call without tenant".into()))?;
    let default_lang = settings::get(&ctx.db, tenant).await?.default_language;
    let config = Arc::new(vmc::get(&ctx.db, tenant).await?);
    let ext = call
        .var("talkops_vm_extension_id")
        .and_then(|v| v.parse::<Uuid>().ok());
    match (app, ext) {
        ("vm_deposit", Some(ext)) => deposit(call, ctx, &config, tenant, ext, &default_lang).await,
        ("vm_check", Some(ext)) => {
            let vbox = voicemail::get_box(&ctx.db, tenant, ext).await?;
            let lang = vbox.language.clone().unwrap_or(default_lang);
            call.execute("answer", "").await?;
            call.execute("playback", "silence_stream://500").await?;
            mailbox(call, ctx, &config, tenant, ext, &vbox, &lang).await
        }
        ("vm_login", _) => login(call, ctx, &config, tenant, &default_lang).await,
        _ => Err(FlowError::Other(format!("{app} without mailbox"))),
    }
}

/// Leaves a message in the box of `ext`.
async fn deposit<C: Call>(
    call: &mut C,
    ctx: &VmContext,
    config: &Arc<VoicemailConfig>,
    tenant: TenantId,
    ext: Uuid,
    default_lang: &str,
) -> FlowResult<()> {
    let vbox = voicemail::get_box(&ctx.db, tenant, ext).await?;
    if !vbox.enabled {
        return Ok(());
    }
    let lang = vbox.language.clone().unwrap_or(default_lang.to_owned());
    let mut ivr = Ivr::new(call, &ctx.media.sounds, &lang)
        .with_config(config.clone())
        .with_speed(vbox.speech_speed);
    ivr.call.execute("answer", "").await?;
    ivr.call.execute("playback", "silence_stream://500").await?;
    // `#` skips the greeting.
    ivr.set("playback_terminators", "#").await?;
    let mut greeting = Seq::default();
    let custom = voicemail::greeting_path(&ctx.media.voicemail, tenant, &vbox, &lang)?;
    let clip = vbox
        .greeting_clip_id
        .map(|id| {
            ctx.media
                .sounds
                .join(talkops_core::audio::clip_file(tenant, id))
        })
        .filter(|p| vbox.greeting == "clip" && p.is_file());
    if let Some(clip) = clip {
        ivr.file(&mut greeting, &clip);
    } else if vbox.uses_custom_greeting() && custom.is_file() {
        ivr.file(&mut greeting, &custom);
    } else if vbox.greeting != "none" {
        ivr.prompt(&mut greeting, "vm_greeting_default");
    }
    if !greeting.is_empty() {
        ivr.play(&greeting).await?;
    }
    store_message(&mut ivr, ctx, tenant, &[ext], vbox.max_message_secs).await
}

/// Beep, record, and store the message in every box of `recipients` (each
/// gets its own copy), then update their lamps.
pub(crate) async fn store_message<C: Call>(
    ivr: &mut Ivr<'_, C>,
    ctx: &VmContext,
    tenant: TenantId,
    recipients: &[Uuid],
    max_secs: i32,
) -> FlowResult<()> {
    let Some(&first) = recipients.first() else {
        return Ok(());
    };
    let mut beep = Seq::default();
    ivr.beep(&mut beep);
    ivr.play(&beep).await?;

    let id = Uuid::new_v4();
    let path = ctx.path(&voicemail::message_file(tenant, first, id));
    let secs = ivr.record(&path, max_secs).await?;
    if secs < MIN_MESSAGE_SECS {
        let _ = tokio::fs::remove_file(&path).await;
        return Ok(());
    }
    let caller_number = ivr
        .call
        .var("talkops_caller_number")
        .map(|n| sanitize_value(&n))
        .unwrap_or_default();
    let caller_name = ivr
        .call
        .var("talkops_caller_name")
        .map(|n| sanitize_value(&n))
        .filter(|n| *n != caller_number)
        .unwrap_or_default();
    let call_uuid = ivr.call.var("Unique-ID").or_else(|| ivr.call.var("uuid"));
    for &ext in recipients {
        let msg_id = if ext == first { id } else { Uuid::new_v4() };
        if ext != first {
            let copy = ctx.path(&voicemail::message_file(tenant, ext, msg_id));
            if let Some(dir) = copy.parent() {
                tokio::fs::create_dir_all(dir).await?;
            }
            tokio::fs::copy(&path, &copy).await?;
        }
        voicemail::create_message(
            &ctx.db,
            tenant,
            &NewMessage {
                id: msg_id,
                extension_id: ext,
                caller_number: caller_number.clone(),
                caller_name: caller_name.clone(),
                duration_secs: secs as i32,
                call_uuid: call_uuid.clone(),
            },
        )
        .await?;
        tracing::info!(extension = %ext, secs, "voicemail stored");
        if let Err(err) = announce_message(ctx, tenant, msg_id).await {
            tracing::warn!(error = %err, "caller announcement not queued");
        }
        update_mwi(ctx, ext).await;
    }
    if !ivr.call.is_hung_up() {
        let bye = ivr.keys(&["vm_saved"]);
        ivr.play(&bye).await?;
    }
    Ok(())
}

/// Queues the spoken announcement of a new message ("von Anna Müller, …
/// Empfangen am …") in the box's language and the tenant's voice.
async fn announce_message(ctx: &VmContext, tenant: TenantId, msg_id: Uuid) -> CoreResult<()> {
    let msg = voicemail::get_message(&ctx.db, tenant, msg_id).await?;
    let Some(payload) = vmc::message_info_job(&ctx.db, tenant, &msg).await? else {
        return Ok(());
    };
    let mut job = jobs::NewJob::new(
        vmc::JOB_TTS_MESSAGE_INFO,
        serde_json::to_value(&payload)
            .map_err(|e| talkops_core::error::CoreError::Validation(e.to_string()))?,
    );
    job.tenant_id = tenant;
    // Before anything else: the box owner may call in right away.
    job.priority = 5;
    jobs::enqueue(&ctx.db, job).await?;
    Ok(())
}

/// Failed PIN entries per box over all calls, so short PINs cannot be tried
/// out by calling again. The box stays open for its own phones (`*97`).
static PIN_ATTEMPTS: std::sync::LazyLock<crate::auth::LoginLimiter> =
    std::sync::LazyLock::new(crate::auth::LoginLimiter::default);

/// `*98`: extension number and PIN, three attempts.
async fn login<C: Call>(
    call: &mut C,
    ctx: &VmContext,
    config: &Arc<VoicemailConfig>,
    tenant: TenantId,
    lang: &str,
) -> FlowResult<()> {
    call.execute("answer", "").await?;
    call.execute("playback", "silence_stream://500").await?;
    for _ in 0..3 {
        let mut ivr = Ivr::new(call, &ctx.media.sounds, lang).with_config(config.clone());
        let ask_box = ivr.keys(&["vm_enter_box"]);
        let Some(number) = ivr.ask(&ask_box, 10, "^\\d+$").await? else {
            continue;
        };
        let ask_pin = ivr.keys(&["vm_enter_pin"]);
        let pin = ivr.ask(&ask_pin, 10, "^\\d+$").await?.unwrap_or_default();
        if let Some(ext) = extensions::find_by_number(&ctx.db, tenant, &number).await? {
            let vbox = voicemail::get_box(&ctx.db, tenant, ext.id).await?;
            let key = ext.id.to_string();
            let allowed = PIN_ATTEMPTS.allow(&key);
            if !allowed {
                tracing::warn!(extension = %ext.id, "voicemail PIN locked after failed attempts");
            }
            if allowed && vbox.enabled && vbox.verify_pin(&pin) {
                PIN_ATTEMPTS.reset(&key);
                let box_lang = vbox.language.clone().unwrap_or(lang.to_owned());
                return mailbox(call, ctx, config, tenant, ext.id, &vbox, &box_lang).await;
            }
        }
        tracing::info!(box_number = %sanitize_value(&number), "voicemail login failed");
        let failed = ivr.keys(&["vm_login_failed"]);
        ivr.play(&failed).await?;
    }
    let mut ivr = Ivr::new(call, &ctx.media.sounds, lang).with_config(config.clone());
    let bye = ivr.keys(&["vm_goodbye"]);
    ivr.play(&bye).await?;
    Ok(())
}

/// Main menu of a box: announce counts, listen, record greeting, exit
/// (keys from the tenant's voicemail settings).
async fn mailbox<C: Call>(
    call: &mut C,
    ctx: &VmContext,
    config: &Arc<VoicemailConfig>,
    tenant: TenantId,
    ext: Uuid,
    vbox: &VoicemailBox,
    lang: &str,
) -> FlowResult<()> {
    let mut ivr = Ivr::new(call, &ctx.media.sounds, lang)
        .with_config(config.clone())
        .with_speed(vbox.speech_speed);
    let keys = &config.keys;
    let choices = menu_regex(&keys.main());
    let mut announce = true;
    loop {
        let mut menu = Seq::default();
        if announce {
            let (new, saved) = voicemail::counts(&ctx.db, ext).await?;
            counts_prompt(&ivr, &mut menu, new, saved);
            announce = false;
        }
        ivr.prompt(&mut menu, "vm_main_menu");
        match ivr.ask(&menu, 1, &choices).await?.as_deref() {
            Some(k) if k == keys.listen => {
                listen(&mut ivr, ctx, config, tenant, ext).await?;
                announce = true;
            }
            Some(k) if k == keys.greeting => {
                record_greeting(&mut ivr, ctx, tenant, ext, vbox).await?
            }
            _ => break,
        }
    }
    let bye = ivr.keys(&["vm_goodbye"]);
    ivr.play(&bye).await?;
    Ok(())
}

/// `^[15*]$` for the keys of a menu.
fn menu_regex(keys: &[(&str, &str)]) -> String {
    format!("^[{}]$", keys.iter().map(|(_, k)| *k).collect::<String>())
}

/// "You have 2 new messages." "and one saved message."
fn counts_prompt<C: Call>(ivr: &Ivr<'_, C>, seq: &mut Seq, new: u32, saved: u32) {
    match new {
        0 if saved == 0 => ivr.prompt(seq, "vm_no_new_messages"),
        0 => {}
        1 => {
            ivr.prompt(seq, "vm_you_have");
            ivr.prompt(seq, "vm_one_new_message");
        }
        n => ivr.count(seq, CountPhrase::New, n),
    }
    match saved {
        0 => {}
        1 => {
            ivr.prompt(seq, if new > 0 { "vm_and" } else { "vm_you_have" });
            ivr.prompt(seq, "vm_one_saved_message");
        }
        n if new > 0 => ivr.count(seq, CountPhrase::AndSaved, n),
        n => ivr.count(seq, CountPhrase::Saved, n),
    }
}

/// Plays all messages, new ones first, each announced with its caller
/// and time; then the message menu (repeat, delete, save, next).
async fn listen<C: Call>(
    ivr: &mut Ivr<'_, C>,
    ctx: &VmContext,
    config: &VoicemailConfig,
    tenant: TenantId,
    ext: Uuid,
) -> FlowResult<()> {
    let keys = &config.keys;
    let choices = menu_regex(&keys.message());
    let messages = voicemail::list_messages(&ctx.db, tenant, ext).await?;
    for (i, msg) in messages.iter().enumerate() {
        let info_job = vmc::message_info_job(&ctx.db, tenant, msg).await?;
        let info = info_job.as_ref().map(|p| ctx.path(&p.file));
        if let Some(payload) = info_job.filter(|_| !info.as_ref().is_some_and(|p| p.is_file())) {
            let mut job = jobs::NewJob::new(
                vmc::JOB_TTS_MESSAGE_INFO,
                serde_json::to_value(payload)
                    .map_err(|e| talkops_core::error::CoreError::Validation(e.to_string()))?,
            );
            job.tenant_id = tenant;
            if let Err(err) = jobs::enqueue(&ctx.db, job).await {
                tracing::warn!(error = %err, "caller announcement not queued");
            }
        }
        loop {
            let mut seq = Seq::default();
            ivr.prompt(&mut seq, "vm_message");
            ivr.number(&mut seq, i as u32 + 1);
            ivr.prompt(&mut seq, "vm_of");
            ivr.number(&mut seq, messages.len() as u32);
            ivr.pause(&mut seq);
            if let Some(info) = info.as_ref().filter(|p| p.is_file()) {
                ivr.file(&mut seq, info);
            } else {
                // Announcement not (yet) rendered: the number digit by digit.
                let digits: String = msg
                    .caller_number
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect();
                if !digits.is_empty() && config.announce.number {
                    ivr.prompt(&mut seq, "vm_from");
                    ivr.digits(&mut seq, &msg.caller_number);
                }
            }
            ivr.file(&mut seq, &ctx.path(&msg.file));
            ivr.play(&seq).await?;
            let menu = ivr.keys(&["vm_message_menu"]);
            match ivr.ask(&menu, 1, &choices).await?.as_deref() {
                Some(k) if k == keys.repeat => continue,
                Some(k) if k == keys.delete => {
                    delete_message(ctx, tenant, msg.id).await?;
                    let done = ivr.keys(&["vm_deleted"]);
                    ivr.play(&done).await?;
                }
                choice => {
                    voicemail::set_message_status(&ctx.db, tenant, msg.id, true).await?;
                    if choice == Some(keys.save.as_str()) {
                        let done = ivr.keys(&["vm_message_saved"]);
                        ivr.play(&done).await?;
                    }
                }
            }
            update_mwi(ctx, ext).await;
            break;
        }
    }
    let done = ivr.keys(&["vm_no_more_messages"]);
    ivr.play(&done).await?;
    Ok(())
}

/// Records a new greeting on the phone; it replaces any previous one.
async fn record_greeting<C: Call>(
    ivr: &mut Ivr<'_, C>,
    ctx: &VmContext,
    tenant: TenantId,
    ext: Uuid,
    vbox: &VoicemailBox,
) -> FlowResult<()> {
    let mut seq = ivr.keys(&["vm_record_greeting"]);
    ivr.beep(&mut seq);
    ivr.play(&seq).await?;
    let path = ctx.path(&voicemail::greeting_file(tenant, ext));
    let tmp = ivr::temp_path(&path);
    let secs = ivr.record(&tmp, vbox.max_message_secs.min(120)).await?;
    if secs < MIN_MESSAGE_SECS {
        let _ = tokio::fs::remove_file(&tmp).await;
        let invalid = ivr.keys(&["vm_invalid"]);
        ivr.play(&invalid).await?;
        return Ok(());
    }
    tokio::fs::rename(&tmp, &path).await?;
    voicemail::set_recorded_greeting(&ctx.db, tenant, ext).await?;
    let saved = ivr.keys(&["vm_greeting_saved"]);
    ivr.play(&saved).await?;
    Ok(())
}

/// Deletes a message and its recording.
pub async fn delete_message(ctx: &VmContext, tenant: TenantId, id: Uuid) -> CoreResult<()> {
    let msg = voicemail::delete_message(&ctx.db, tenant, id).await?;
    if let Err(err) = tokio::fs::remove_file(ctx.path(&msg.file)).await {
        tracing::warn!(error = %err, file = %msg.file, "could not remove voicemail file");
    }
    // Remove legacy and content-addressed announcements for this message.
    let file = ctx.path(&msg.file);
    if let (Some(parent), Some(stem)) = (file.parent(), file.file_stem().and_then(|s| s.to_str())) {
        if let Ok(mut entries) = tokio::fs::read_dir(parent).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(&format!("{stem}-")) && name.ends_with("-info.wav") {
                    let _ = tokio::fs::remove_file(entry.path()).await;
                }
            }
        }
    }
    Ok(())
}

/// Sends the current message counts to all devices of the extension.
pub async fn update_mwi(ctx: &VmContext, ext: Uuid) {
    let result = async {
        for user in voicemail::mwi_targets(&ctx.db, ext).await? {
            if let Some((user, new, saved)) = mwi_state(&ctx.db, &user).await? {
                ctx.telephony.send_mwi(&user, new, saved).await;
            }
        }
        CoreResult::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(error = %err, "MWI update failed");
    }
}

#[cfg(test)]
mod tests;
