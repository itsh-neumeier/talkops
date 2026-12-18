//! Runtime configuration, read from command-line flags or `TALKOPS_*` env vars.

use std::net::SocketAddr;
use std::path::PathBuf;

use talkops_core::telemetry::LogFormat;

#[derive(Debug, Clone, clap::Args)]
pub struct Config {
    /// Address the HTTP server binds to.
    #[arg(long, env = "TALKOPS_LISTEN", default_value = "0.0.0.0:8080")]
    pub listen: SocketAddr,

    #[command(flatten)]
    pub storage: Storage,

    #[arg(long, env = "TALKOPS_DB_MAX_CONNECTIONS", default_value_t = 10)]
    pub db_max_connections: u32,

    /// Apply pending database migrations on startup.
    #[arg(long, env = "TALKOPS_AUTO_MIGRATE", default_value_t = true, action = clap::ArgAction::Set)]
    pub auto_migrate: bool,

    /// 256-bit key (64 hex characters) encrypting SIP and trunk credentials.
    #[arg(long, env = "TALKOPS_SECRET_KEY", hide_env_values = true)]
    pub secret_key: String,

    /// Local bootstrap authorization for first-setup archive inspection.
    #[arg(long, env = "TALKOPS_SETUP_TOKEN", hide_env_values = true)]
    pub setup_token: Option<String>,

    /// Directory with the built web UI. Not served if it does not exist.
    #[arg(
        long,
        env = "TALKOPS_WEB_DIR",
        default_value = "/usr/share/talkops/web"
    )]
    pub web_dir: PathBuf,

    /// Directory with trunk presets (`*.yaml`).
    #[arg(
        long,
        env = "TALKOPS_PRESETS_DIR",
        default_value = "/usr/share/talkops/presets/trunks"
    )]
    pub presets_dir: PathBuf,

    /// Directory with the phone model catalog (`*.yaml`).
    #[arg(
        long,
        env = "TALKOPS_PHONES_DIR",
        default_value = "/usr/share/talkops/presets/phones"
    )]
    pub phones_dir: PathBuf,

    /// Directory with the number geolocation data of the call map (`*.tsv`).
    #[arg(
        long,
        env = "TALKOPS_GEO_DIR",
        default_value = "/usr/share/talkops/presets/geo"
    )]
    pub geo_dir: PathBuf,

    /// Address of the outbound Event Socket server FreeSWITCH hands
    /// interactive calls (voicemail) to.
    #[arg(
        long,
        env = "TALKOPS_ESL_OUTBOUND_LISTEN",
        default_value = "127.0.0.1:8084"
    )]
    pub esl_outbound_listen: String,

    /// FreeSWITCH's SIP-over-WebSocket listener for the browser softphone.
    #[arg(
        long,
        env = "TALKOPS_SIP_WS_URL",
        default_value = "ws://127.0.0.1:5066"
    )]
    pub sip_ws_url: String,

    /// Addresses/networks besides loopback FreeSWITCH may connect from
    /// (comma-separated, e.g. a macvlan IP). Default: same host only.
    #[arg(long, env = "TALKOPS_FS_PEERS", value_delimiter = ',', value_parser = parse_peer)]
    pub fs_peers: Vec<(std::net::IpAddr, u8)>,

    /// TURN servers for the browser softphone (comma-separated), e.g.
    /// `turn:pbx.example.com:3478?transport=udp,turn:pbx.example.com:3478?transport=tcp`.
    #[arg(long, env = "TALKOPS_TURN_URLS", value_delimiter = ',')]
    pub turn_urls: Vec<String>,

    /// Secret shared with coturn (`static-auth-secret`).
    #[arg(long, env = "TALKOPS_TURN_SECRET", hide_env_values = true)]
    pub turn_secret: Option<String>,

    /// Send all softphone media through TURN (for networks where direct UDP
    /// to the server is blocked).
    #[arg(long, env = "TALKOPS_TURN_RELAY_ONLY", default_value_t = false)]
    pub turn_relay_only: bool,

    /// Enables the Prometheus endpoint `/metrics`; scrapers send this as
    /// bearer token.
    #[arg(long, env = "TALKOPS_METRICS_TOKEN", hide_env_values = true)]
    pub metrics_token: Option<String>,

    /// FreeSWITCH Event Socket address.
    #[arg(long, env = "TALKOPS_ESL_ADDR", default_value = "127.0.0.1:8021")]
    pub esl_addr: String,

    #[arg(long, env = "TALKOPS_ESL_PASSWORD", hide_env_values = true)]
    pub esl_password: String,

    /// Password FreeSWITCH's mod_xml_curl and mod_xml_cdr use (HTTP basic auth, user `talkops`).
    #[arg(long, env = "TALKOPS_XMLCURL_PASSWORD", hide_env_values = true)]
    pub xmlcurl_password: String,

    /// IP the SIP profiles bind to; empty = FreeSWITCH's detected local IPv4.
    #[arg(long, env = "TALKOPS_SIP_IP", default_value = "")]
    pub sip_ip: String,

    /// SIP port for phones (internal profile).
    #[arg(long, env = "TALKOPS_SIP_PORT", default_value_t = 5060)]
    pub sip_port: u16,

    /// Optional dedicated volatile export directory for the Cisco Enterprise TFTP sidecar.
    #[arg(long, env = "TALKOPS_CISCO_TFTP_DIR")]
    pub cisco_tftp_dir: Option<PathBuf>,

    /// SIP port for trunks (external profile).
    #[arg(long, env = "TALKOPS_SIP_TRUNK_PORT", default_value_t = 5080)]
    pub sip_trunk_port: u16,

    /// Socket of the network service for trunks over WireGuard (ADR 0056).
    #[arg(
        long,
        env = "TALKOPS_NET_SOCKET",
        default_value = talkops_net::proto::DEFAULT_SOCKET
    )]
    pub net_socket: PathBuf,

    #[arg(long, env = "TALKOPS_LOG_FORMAT", default_value = "pretty")]
    pub log_format: LogFormat,
}

fn parse_peer(s: &str) -> Result<(std::net::IpAddr, u8), String> {
    talkops_core::sip_guard::parse_network(s)
        .ok_or_else(|| format!("not an address or network: {s}"))
}

/// Database and data directories: everything a backup contains.
#[derive(Debug, Clone, clap::Args)]
pub struct Storage {
    /// Shared fax documents, prepared TIFF files and received faxes.
    #[arg(long, env = "TALKOPS_FAX_DIR", default_value = "/var/lib/talkops/fax")]
    pub fax_dir: PathBuf,
    /// Postgres connection string.
    #[arg(long, env = "TALKOPS_DATABASE_URL", hide_env_values = true)]
    pub database_url: String,

    /// Shared spool of call records that FreeSWITCH could not deliver.
    #[arg(
        long,
        env = "TALKOPS_CDR_SPOOL_DIR",
        default_value = "/var/lib/talkops/cdr-spool"
    )]
    pub cdr_spool_dir: PathBuf,

    /// Writable directory for provisioning data (firmware images).
    #[arg(
        long,
        env = "TALKOPS_PROVISIONING_DIR",
        default_value = "/var/lib/talkops/provisioning"
    )]
    pub provisioning_dir: PathBuf,

    /// Shared voicemail volume (messages, greetings).
    #[arg(
        long,
        env = "TALKOPS_VOICEMAIL_DIR",
        default_value = "/var/lib/talkops/voicemail"
    )]
    pub voicemail_dir: PathBuf,

    /// Shared recordings volume (call recordings).
    #[arg(
        long,
        env = "TALKOPS_RECORDINGS_DIR",
        default_value = "/var/lib/talkops/recordings"
    )]
    pub recordings_dir: PathBuf,

    /// Door station snapshots.
    #[arg(
        long,
        env = "TALKOPS_SNAPSHOTS_DIR",
        default_value = "/var/lib/talkops/snapshots"
    )]
    pub snapshots_dir: PathBuf,

    /// Shared sounds volume (system prompts rendered by the media worker).
    #[arg(
        long,
        env = "TALKOPS_SOUNDS_DIR",
        default_value = "/var/lib/talkops/sounds"
    )]
    pub sounds_dir: PathBuf,

    /// Backup archives (`talkops-*.tar.gz`).
    #[arg(
        long,
        env = "TALKOPS_BACKUP_DIR",
        default_value = "/var/lib/talkops/backups"
    )]
    pub backup_dir: PathBuf,

    /// Directory with `pg_dump`/`pg_restore` (default: from `PATH`).
    #[arg(long, env = "TALKOPS_PG_BIN_DIR")]
    pub pg_bin_dir: Option<PathBuf>,

    /// Separate password for age-encrypted backups. Never include it in deployment files.
    #[arg(long, env = "TALKOPS_BACKUP_PASSWORD", hide_env_values = true)]
    pub backup_password: Option<String>,

    #[arg(long, env = "TALKOPS_BACKUP_PASSWORD_FILE")]
    pub backup_password_file: Option<PathBuf>,

    /// Read-only directory with selected deployment source files.
    #[arg(long, env = "TALKOPS_DEPLOYMENT_DIR")]
    pub deployment_dir: Option<PathBuf>,

    /// `auto` (default): `.env`, `*.env` and Compose files of the directory.
    /// Otherwise a comma-separated list of file names.
    #[arg(
        long,
        env = "TALKOPS_DEPLOYMENT_FILES",
        value_delimiter = ',',
        default_value = "auto"
    )]
    pub deployment_files: Vec<String>,

    #[arg(long, env = "TALKOPS_COMPOSE_PROJECT", default_value = "talkops")]
    pub compose_project: String,

    #[arg(long, env = "TALKOPS_COMPOSE_PROFILES", default_value = "")]
    pub compose_profiles: String,

    #[arg(
        long,
        env = "TALKOPS_RESTORE_MAX_BYTES",
        default_value_t = 68_719_476_736
    )]
    pub restore_max_bytes: u64,

    /// rclone binary for backup targets (ADR 0031).
    #[arg(long, env = "TALKOPS_RCLONE", default_value = "rclone")]
    pub rclone: PathBuf,

    /// Directories that local backup targets may use (mounted USB disks,
    /// NFS or SMB volumes), comma-separated.
    #[arg(
        long,
        env = "TALKOPS_BACKUP_TARGET_ROOTS",
        value_delimiter = ',',
        default_value = "/var/lib/talkops/targets"
    )]
    pub backup_target_roots: Vec<PathBuf>,
}
