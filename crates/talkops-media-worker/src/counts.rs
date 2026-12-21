//! Renders the sentences with message counts ("You have, 2, new messages.").
//!
//! There are some hundred files per language and speed. They are rendered in
//! small batches beside the job queue, small counts first. The call flow
//! plays single prompts until a sentence is ready.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use talkops_core::tenant::TenantId;
use talkops_core::voicemail_config::{self as vmc, CountPhrase};
use talkops_core::{prompts, settings};

use crate::Ctx;

/// Sentences per Piper run.
const BATCH: usize = 24;
/// Files that no configuration needs are kept this long.
const KEEP_UNUSED: Duration = Duration::from_secs(60 * 60);

struct Sentence {
    n: u32,
    text: String,
    voice: &'static str,
}

/// Every sentence the current voicemail settings need.
async fn wanted(ctx: &Ctx) -> anyhow::Result<BTreeMap<PathBuf, Sentence>> {
    let mut out = BTreeMap::new();
    let tenants: Vec<TenantId> = sqlx::query_scalar("SELECT tenant_id FROM tenant_settings")
        .fetch_all(&ctx.pool)
        .await?;
    for tenant in tenants {
        let config = vmc::get(&ctx.pool, tenant).await?;
        let default_language = settings::get(&ctx.pool, tenant).await?.default_language;
        let mut variants: Vec<(Option<String>, f64)> = sqlx::query_as(
            "SELECT DISTINCT language, speech_speed FROM voicemail_boxes WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_all(&ctx.pool)
        .await?;
        variants.push((None, 1.0));
        for (lang, speed) in variants {
            let lang = prompts::language(lang.as_deref().unwrap_or(&default_language));
            for phrase in CountPhrase::ALL {
                for n in vmc::COUNT_PHRASES {
                    let (Some(text), Some(path)) = (
                        config.count_text(phrase, n, lang, speed),
                        config.count_path(&ctx.sounds_dir, phrase, n, lang, speed),
                    ) else {
                        continue;
                    };
                    let voice = config.voice_model(lang);
                    out.insert(path, Sentence { n, text, voice });
                }
            }
        }
    }
    Ok(out)
}

/// Renders missing sentences and removes unused ones. Returns the number of
/// rendered files.
pub(crate) async fn ensure(ctx: &Ctx) -> anyhow::Result<usize> {
    let wanted = wanted(ctx).await?;
    let mut missing: Vec<_> = wanted.iter().filter(|(p, _)| !p.is_file()).collect();
    missing.sort_by_key(|(_, s)| (s.voice, s.n));
    let mut rendered = 0;
    for group in missing.chunk_by(|a, b| a.1.voice == b.1.voice) {
        for batch in group.chunks(BATCH) {
            let items: Vec<(String, PathBuf)> = batch
                .iter()
                .map(|(path, s)| (s.text.clone(), (*path).clone()))
                .collect();
            ctx.piper.render_with(batch[0].1.voice, &items).await?;
            rendered += items.len();
        }
    }
    for lang in prompts::LANGUAGES {
        prune(&ctx.sounds_dir.join("system").join(lang), &wanted);
    }
    Ok(rendered)
}

/// Removes sentences of old texts, voices and speeds.
fn prune(dir: &Path, wanted: &BTreeMap<PathBuf, Sentence>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let unused = entry.file_name().to_string_lossy().starts_with("vm_count_")
            && !wanted.contains_key(&path)
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEEP_UNUSED));
        if unused && let Err(err) = std::fs::remove_file(&path) {
            tracing::warn!(error = %err, path = %path.display(), "unused prompt not removed");
        }
    }
}

/// Renders at start and after each change of the voicemail settings.
pub(crate) async fn run(ctx: std::sync::Arc<Ctx>) {
    loop {
        match ensure(&ctx).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(count = n, "message count sentences rendered"),
            Err(err) => {
                tracing::warn!(error = %err, "rendering message count sentences failed");
            }
        }
        ctx.counts_changed.notified().await;
    }
}
