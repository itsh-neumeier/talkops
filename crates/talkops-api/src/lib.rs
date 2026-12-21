//! TalkOps control plane HTTP server.

pub mod active_calls;
pub mod attendant;
pub mod audit_export;
pub mod auth;
pub mod backup;
pub mod backup_targets;
pub mod callcenter;
pub mod cdr_spool;
pub mod cisco_locale;
pub mod cisco_tftp;
pub mod conference;
pub mod config;
pub mod diagnostics;
pub mod door_dtmf;
pub mod doors;
pub mod error;
pub mod esl;
pub mod fax;
pub mod fsxml;
pub mod ldap;
pub mod mailer;
pub mod notifier;
pub mod phoneblock;
pub mod phonebook_ldap;
pub mod portainer;
pub mod rclone;
pub mod recovery;
pub mod retention;
pub mod routes;
pub mod sip_guard;
pub mod spam;
pub mod telephony;
pub mod util;
pub mod voicemail;
pub mod wifi_survey;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::response::IntoResponse;
use sqlx::PgPool;
use talkops_core::crypto::SecretBox;
use talkops_core::presets::PresetCatalog;
use talkops_provisioning::PhoneCatalog;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::auth::LoginLimiter;
use crate::fsxml::sofia::ProfileSettings;
use crate::telephony::Telephony;

/// Shared state handed to every request handler.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub telephony: Telephony,
    pub secrets: SecretBox,
    pub catalog: Arc<PresetCatalog>,
    pub phone_catalog: Arc<PhoneCatalog>,
    /// Writable provisioning data directory (firmware images).
    pub provisioning_dir: Arc<PathBuf>,
    pub media: Arc<MediaPaths>,
    /// `host:port` FreeSWITCH connects to for interactive calls (`socket`).
    pub outbound_socket: Arc<str>,
    /// FreeSWITCH's SIP-over-WebSocket listener (browser softphone).
    pub sip_ws_url: Arc<str>,
    /// Wakes the queue (mod_callcenter) sync after changes.
    pub queue_sync: Arc<tokio::sync::Notify>,
    pub profile: Arc<ProfileSettings>,
    pub xmlcurl_password: Arc<str>,
    pub limiter: Arc<LoginLimiter>,
    /// Bearer token for `/metrics`; `None` disables the endpoint.
    pub metrics_token: Option<Arc<str>>,
    /// Backup target; `None` disables the backup API.
    pub backup: Option<Arc<backup::BackupConfig>>,
    pub setup_token: Option<Arc<str>>,
    /// Networks besides loopback that may call `/fs/*` (FreeSWITCH on
    /// another address, e.g. macvlan).
    pub fs_peers: Arc<Vec<(std::net::IpAddr, u8)>>,
    /// TURN relay for the browser softphone; `None`: direct media only.
    pub turn: Option<Arc<TurnSettings>>,
    /// Log capture and restarts (settings → system).
    pub diagnostics: Arc<diagnostics::Diagnostics>,
    pub spam: Arc<spam::SpamCheck>,
    /// Number geolocation for the call map (ADR 0044); empty without data.
    pub geo: Arc<talkops_core::geo::GeoIndex>,
    /// Optional Cisco Enterprise TFTP export (`TALKOPS_CISCO_TFTP_DIR`).
    pub cisco_tftp: Option<cisco_tftp::Exporter>,
    /// Port of the LDAP phone book for DECT handsets (`TALKOPS_LDAP_LISTEN`);
    /// `None`: the listener does not run.
    pub ldap_port: Option<u16>,
}

/// TURN servers handed to browser softphones.
#[derive(Debug, Clone)]
pub struct TurnSettings {
    pub urls: Vec<String>,
    pub secret: String,
    /// Media only through TURN (`iceTransportPolicy: relay`).
    pub relay_only: bool,
}

impl AppState {
    pub fn new(
        db: PgPool,
        secrets: SecretBox,
        catalog: PresetCatalog,
        phone_catalog: PhoneCatalog,
        provisioning_dir: PathBuf,
        profile: ProfileSettings,
        xmlcurl_password: &str,
    ) -> Self {
        let spam = Arc::new(spam::SpamCheck::new(secrets.clone()));
        Self {
            db,
            telephony: Telephony::default(),
            secrets,
            catalog: Arc::new(catalog),
            phone_catalog: Arc::new(phone_catalog),
            provisioning_dir: Arc::new(provisioning_dir),
            media: Arc::new(MediaPaths::default()),
            outbound_socket: Arc::from("127.0.0.1:8084"),
            sip_ws_url: Arc::from("ws://127.0.0.1:5066"),
            queue_sync: Arc::new(tokio::sync::Notify::new()),
            profile: Arc::new(profile),
            xmlcurl_password: Arc::from(xmlcurl_password),
            limiter: Arc::new(LoginLimiter::default()),
            metrics_token: None,
            backup: None,
            setup_token: None,
            ldap_port: None,
            fs_peers: Arc::new(Vec::new()),
            turn: None,
            diagnostics: Arc::default(),
            spam,
            geo: Arc::default(),
            cisco_tftp: None,
        }
    }
}

/// Shared media volumes (same paths in the FreeSWITCH container).
#[derive(Debug, Clone)]
pub struct MediaPaths {
    pub fax: PathBuf,
    pub voicemail: PathBuf,
    pub sounds: PathBuf,
    pub recordings: PathBuf,
    /// Door station snapshots.
    pub snapshots: PathBuf,
}

impl Default for MediaPaths {
    fn default() -> Self {
        Self {
            fax: PathBuf::from("/var/lib/talkops/fax"),
            voicemail: PathBuf::from("/var/lib/talkops/voicemail"),
            sounds: PathBuf::from("/var/lib/talkops/sounds"),
            recordings: PathBuf::from("/var/lib/talkops/recordings"),
            snapshots: PathBuf::from("/var/lib/talkops/snapshots"),
        }
    }
}

impl AppState {
    pub fn with_spam(mut self, spam: spam::SpamCheck) -> Self {
        self.spam = Arc::new(spam);
        self
    }

    pub fn with_diagnostics(mut self, diagnostics: diagnostics::Diagnostics) -> Self {
        self.diagnostics = Arc::new(diagnostics);
        self
    }

    pub fn with_media(mut self, media: MediaPaths) -> Self {
        self.media = Arc::new(media);
        self
    }

    pub fn with_cisco_tftp(mut self, root: std::path::PathBuf) -> Self {
        self.cisco_tftp = Some(cisco_tftp::Exporter::new(root));
        self
    }

    pub fn with_ldap_port(mut self, port: Option<u16>) -> Self {
        self.ldap_port = port;
        self
    }

    pub fn with_queue_sync(mut self, trigger: Arc<tokio::sync::Notify>) -> Self {
        self.queue_sync = trigger;
        self
    }

    pub fn with_sip_ws(mut self, url: &str) -> Self {
        self.sip_ws_url = Arc::from(url);
        self
    }

    /// Enables `/metrics` with this bearer token (empty: disabled).
    pub fn with_metrics_token(mut self, token: Option<&str>) -> Self {
        self.metrics_token = token.filter(|t| !t.is_empty()).map(Arc::from);
        self
    }

    pub fn with_fs_peers(mut self, peers: Vec<(std::net::IpAddr, u8)>) -> Self {
        self.fs_peers = Arc::new(peers);
        self
    }

    /// Number geolocation data for the call map.
    pub fn with_geo(mut self, geo: talkops_core::geo::GeoIndex) -> Self {
        self.geo = Arc::new(geo);
        self
    }

    /// Enables TURN for softphones when URLs and a secret are set.
    pub fn with_turn(
        mut self,
        urls: Vec<String>,
        secret: Option<String>,
        relay_only: bool,
    ) -> Self {
        let urls: Vec<String> = urls
            .into_iter()
            .map(|u| u.trim().to_owned())
            .filter(|u| !u.is_empty())
            .collect();
        self.turn = match secret.filter(|s| !s.is_empty()) {
            Some(secret) if !urls.is_empty() => Some(Arc::new(TurnSettings {
                urls,
                secret,
                relay_only,
            })),
            _ => None,
        };
        self
    }

    pub fn with_setup_token(mut self, token: Option<&str>) -> Self {
        self.setup_token = token.filter(|s| s.len() >= 32).map(Arc::from);
        self
    }

    pub fn with_backup(mut self, cfg: backup::BackupConfig) -> Self {
        self.backup = Some(Arc::new(cfg));
        self
    }

    pub fn with_outbound_socket(mut self, addr: &str) -> Self {
        self.outbound_socket = Arc::from(addr);
        self
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "TalkOps API", description = "Control plane API of the TalkOps PBX. \
        Authenticate with POST /api/v1/auth/login; state-changing requests need the headers \
        `X-Requested-With: TalkOps` and `X-CSRF-Token` (from /api/v1/auth/me)."),
    tags(
        (name = "system", description = "Health and status"),
        (name = "auth", description = "Login, session and first-run setup"),
        (name = "users", description = "Users and roles"),
        (name = "extensions", description = "Extensions and devices"),
        (name = "trunks", description = "SIP trunks, accounts, numbers and presets"),
        (name = "settings", description = "Telephony settings, call log and audit log"),
        (name = "phones", description = "Provisioned phones, firmware and phonebook"),
        (name = "voicemail", description = "Voicemail boxes and messages"),
        (name = "routing", description = "Ring groups, time conditions, menus and queues"),
        (name = "recordings", description = "Call recordings, transcripts and search"),
        (name = "doors", description = "Door stations: opener, live picture, events"),
        (name = "audio", description = "Audio clips: computer voice, uploads, recordings"),
    )
)]
pub struct ApiDoc;

/// Builds the API router together with its OpenAPI document.
pub fn api_router() -> (Router<AppState>, utoipa::openapi::OpenApi) {
    let (router, api) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(routes::health::router())
        .merge(routes::auth::router())
        .merge(routes::oidc::router())
        .merge(routes::identity::router())
        .merge(routes::users::router())
        .merge(routes::roles::router())
        .merge(routes::fax::router())
        .merge(routes::extensions::router())
        .merge(routes::trunks::router())
        .merge(routes::settings::router())
        .merge(routes::call_map::router())
        .merge(routes::transcription::router())
        .merge(routes::transcription_jobs::router())
        .merge(routes::phones::router())
        .merge(routes::dect::router())
        .merge(routes::gigaset::router())
        .merge(routes::cisco_locales::router())
        .merge(routes::provisioning_files::router())
        .merge(routes::provisioning_admin::router())
        .merge(routes::voicemail::router())
        .merge(routes::mail::router())
        .merge(routes::notifications::router())
        .merge(routes::groups::router())
        .merge(routes::time_conditions::router())
        .merge(routes::attendants::router())
        .merge(routes::queues::router())
        .merge(routes::recordings::router())
        .merge(routes::wifi_survey::router())
        .merge(routes::unifi_write::router())
        .merge(routes::wifi_handset::router())
        .merge(routes::phone_network::router())
        .merge(routes::doors::router())
        .merge(routes::webrtc::router())
        .merge(routes::backups::router())
        .merge(routes::backup_targets::router())
        .merge(routes::storage_targets::router())
        .merge(routes::audit::router())
        .merge(routes::recovery::router())
        .merge(routes::diagnostics::router())
        .merge(routes::coral_diagnostics::router())
        .merge(routes::speech_models::router())
        .merge(routes::blocking::router())
        .merge(routes::dialing::router())
        .merge(routes::dashboard::router())
        .merge(routes::live_transcripts::router())
        .merge(routes::audio::router())
        .merge(routes::security::router())
        .split_for_parts();
    (router, api)
}

/// Builds the full application router. The web UI is served from `web_dir`
/// as a single-page app (unknown paths fall back to `index.html`).
pub fn app(state: AppState, web_dir: Option<&Path>) -> Router {
    let root_files_state = state.clone();
    let spa_state = state.clone();
    let (api, openapi) = api_router();
    let openapi = Arc::new(openapi);
    let mut router = Router::new()
        .merge(api)
        .route(
            "/api/v1/openapi.json",
            axum::routing::get(move || {
                let doc = openapi.clone();
                async move { axum::Json((*doc).clone()) }
            }),
        )
        .route("/metrics", axum::routing::get(routes::metrics::metrics))
        .merge(
            Router::new()
                .route("/fs/xml", axum::routing::post(routes::fs::xml_curl))
                .route("/fs/cdr", axum::routing::post(routes::fs::xml_cdr))
                .route_layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    routes::fs::only_local,
                )),
        )
        .route(
            "/api/v1/webrtc/ws",
            axum::routing::get(routes::webrtc::sip_ws),
        )
        .route(
            "/hooks/door/{id}/open",
            axum::routing::post(routes::doors::hook_open),
        )
        .route(
            "/provisioning/{*path}",
            axum::routing::get(routes::provisioning::serve),
        )
        .route(
            "/provisioning",
            axum::routing::get(|| async { axum::http::StatusCode::NOT_FOUND }),
        )
        .route(
            "/provisioning/",
            axum::routing::get(|| async { axum::http::StatusCode::NOT_FOUND }),
        )
        .with_state(state);

    if let Some(dir) = web_dir.filter(|d| d.join("index.html").is_file()) {
        let spa = ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")));
        router = router.fallback_service(Router::new().fallback_service(spa).layer(
            axum::middleware::from_fn_with_state(spa_state, map_tile_csp),
        ));
    }

    // Before the web UI fallback, which answers every unknown path with HTML.
    router = router.layer(axum::middleware::from_fn_with_state(
        root_files_state,
        routes::provisioning::root_files,
    ));

    with_security_headers(router).layer(TraceLayer::new_for_http().make_span_with(|request: &axum::http::Request<axum::body::Body>| {
        let uri = crate::util::trace_uri(request.uri());
        tracing::debug_span!("request", method = %request.method(), uri = %uri, version = ?request.version())
    }))
}

/// Allows the tile server of the call map (ADR 0044) in the Content
/// Security Policy of the web UI. The policy is a `<meta>` tag in
/// `index.html`; a header could only restrict it further. Without a tile
/// URL the page stays unchanged.
async fn map_tile_csp(
    axum::extract::State(state): axum::extract::State<AppState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::header;
    let source = match talkops_core::settings::get_map_tiles(
        &state.db,
        talkops_core::tenant::TenantId::DEFAULT,
    )
    .await
    {
        Ok(tiles) if !tiles.tile_url.is_empty() => {
            routes::call_map::tile_source(&tiles.tile_url).ok()
        }
        _ => None,
    };
    let Some(source) = source else {
        return next.run(req).await;
    };
    // A cached page would keep an old policy.
    req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    req.headers_mut().remove(header::IF_NONE_MATCH);
    let res = next.run(req).await;
    let html = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if !html {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 4 << 20).await else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let page = String::from_utf8_lossy(&bytes).replacen(
        "img-src 'self'",
        &format!("img-src 'self' {source}"),
        1,
    );
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::ETAG);
    parts.headers.remove(header::LAST_MODIFIED);
    parts.headers.insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    );
    axum::response::Response::from_parts(parts, axum::body::Body::from(page))
}

/// Browser hardening for every response. The page's own Content Security
/// Policy is a `<meta>` tag in the web UI (it carries the script hashes);
/// `frame-ancestors` only works as a header.
fn with_security_headers(router: Router) -> Router {
    use axum::http::{HeaderName, HeaderValue, header};
    let headers: [(HeaderName, &'static str); 6] = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
        (header::REFERRER_POLICY, "same-origin"),
        (
            HeaderName::from_static("permissions-policy"),
            "camera=(self), microphone=(self), geolocation=(), payment=(), usb=()",
        ),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ];
    headers.into_iter().fold(router, |r, (name, value)| {
        r.layer(SetResponseHeaderLayer::if_not_present(
            name,
            HeaderValue::from_static(value),
        ))
    })
}
