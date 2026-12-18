//! WireGuard connections for SIP trunks (ADR 0056). Responses, audit entries
//! and errors never contain a key.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use talkops_core::audit;
use talkops_core::roles::Permission;
use talkops_core::vpn::{self, ImportNote, VpnConnection, VpnInput};
use talkops_net::proto::{self, Request};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_vpn, create_vpn))
        .routes(routes!(import_vpn))
        .routes(routes!(get_vpn, update_vpn, delete_vpn))
        .routes(routes!(check_vpn))
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VpnState {
    /// The connection is switched off.
    Disabled,
    /// The network service does not answer or does not know the connection.
    Unknown,
    /// The configuration of the host failed.
    Error,
    /// The tunnel has no current handshake.
    NoHandshake,
    /// The handshake is current; the Internet path is not checked.
    Handshake,
    /// The handshake is current; the last Internet check failed.
    NoInternet,
    /// The tunnel and the Internet path work.
    Ready,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct VpnStatus {
    pub state: VpnState,
    /// Endpoint address that WireGuard uses now.
    pub endpoint: Option<String>,
    pub handshake_age_secs: Option<u64>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Public address of the customer line from the last good check.
    pub public_address: Option<String>,
    pub check_age_secs: Option<u64>,
    pub error: Option<String>,
}

impl VpnStatus {
    fn without_service(state: VpnState) -> Self {
        Self {
            state,
            endpoint: None,
            handshake_age_secs: None,
            rx_bytes: 0,
            tx_bytes: 0,
            public_address: None,
            check_age_secs: None,
            error: None,
        }
    }
}

impl From<proto::Status> for VpnStatus {
    fn from(s: proto::Status) -> Self {
        Self {
            state: match s.state {
                proto::State::Error => VpnState::Error,
                proto::State::NoHandshake => VpnState::NoHandshake,
                proto::State::Handshake => VpnState::Handshake,
                proto::State::NoInternet => VpnState::NoInternet,
                proto::State::Ready => VpnState::Ready,
            },
            endpoint: s.endpoint,
            handshake_age_secs: s.handshake_age_secs,
            rx_bytes: s.rx_bytes,
            tx_bytes: s.tx_bytes,
            public_address: s.public_address.map(|a| a.to_string()),
            check_age_secs: s.check_age_secs,
            error: s.error,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct VpnDetail {
    #[serde(flatten)]
    pub connection: VpnConnection,
    pub status: VpnStatus,
}

#[derive(Serialize, ToSchema)]
pub struct VpnOverview {
    /// The network service (Compose profile `vpn`) answers.
    pub service_available: bool,
    /// Error of the service or of the complete host configuration.
    pub service_error: Option<String>,
    pub connections: Vec<VpnDetail>,
}

#[derive(Deserialize, ToSchema)]
pub struct VpnImport {
    pub name: String,
    /// WireGuard client configuration from the customer gateway.
    pub config: String,
    #[serde(default)]
    pub provider_networks: Vec<String>,
    #[serde(default)]
    pub stun_server: String,
}

#[derive(Serialize, ToSchema)]
pub struct VpnImported {
    #[serde(flatten)]
    pub connection: VpnConnection,
    /// Values of the file that TalkOps does not use.
    pub notes: Vec<ImportNote>,
}

async fn overview(state: &AppState, connections: Vec<VpnConnection>) -> VpnOverview {
    let (available, error, mut status) = match state.vpn.call(&Request::Status).await {
        Ok(r) => (
            true,
            r.error,
            r.connections
                .into_iter()
                .map(|s| (s.id, VpnStatus::from(s)))
                .collect(),
        ),
        Err(e) => (false, Some(e.to_string()), HashMap::new()),
    };
    VpnOverview {
        service_available: available,
        service_error: error,
        connections: connections
            .into_iter()
            .map(|c| {
                let status = match status.remove(&c.id) {
                    _ if !c.enabled => VpnStatus::without_service(VpnState::Disabled),
                    Some(status) => status,
                    None => VpnStatus::without_service(VpnState::Unknown),
                };
                VpnDetail {
                    connection: c,
                    status,
                }
            })
            .collect(),
    }
}

async fn record(
    state: &AppState,
    auth: &AuthUser,
    action: &str,
    c: &VpnConnection,
    keys_changed: bool,
) -> ApiResult<()> {
    audit::record(
        &state.db,
        &auth.actor(),
        action,
        "vpn_connection",
        Some(c.id.to_string()),
        json!({"name": c.name, "enabled": c.enabled, "endpoint": c.endpoint,
            "local_address": c.local_address, "provider_networks": c.provider_networks,
            "keys_changed": keys_changed}),
    )
    .await?;
    Ok(())
}

/// Lists the VPN connections with their state (operator or admin).
#[utoipa::path(get, path = "/api/v1/vpn-connections", tag = "trunks", responses((status = 200, body = VpnOverview)))]
pub async fn list_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<VpnOverview>> {
    auth.require_perm(Permission::TrunksView)?;
    let connections = vpn::list(&state.db, auth.tenant).await?;
    Ok(Json(overview(&state, connections).await))
}

/// Creates a VPN connection (admin).
#[utoipa::path(post, path = "/api/v1/vpn-connections", tag = "trunks", request_body = VpnInput, responses((status = 200, body = VpnConnection)))]
pub async fn create_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(input): Json<VpnInput>,
) -> ApiResult<Json<VpnConnection>> {
    auth.require_perm(Permission::TrunksManage)?;
    let connection = vpn::create(&state.db, auth.tenant, &state.secrets, input).await?;
    record(&state, &auth, "create", &connection, true).await?;
    state.vpn.notify();
    Ok(Json(connection))
}

/// Creates a VPN connection from a WireGuard client configuration (admin).
/// A configuration with commands (`PostUp` and similar) is rejected.
#[utoipa::path(post, path = "/api/v1/vpn-connections/import", tag = "trunks", request_body = VpnImport, responses((status = 200, body = VpnImported)))]
pub async fn import_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(import): Json<VpnImport>,
) -> ApiResult<Json<VpnImported>> {
    auth.require_perm(Permission::TrunksManage)?;
    let (mut input, notes) = vpn::parse_config(&import.config)?;
    input.name = import.name;
    input.provider_networks = import.provider_networks;
    input.stun_server = import.stun_server;
    let connection = vpn::create(&state.db, auth.tenant, &state.secrets, input).await?;
    record(&state, &auth, "create", &connection, true).await?;
    state.vpn.notify();
    Ok(Json(VpnImported { connection, notes }))
}

async fn detail(state: &AppState, connection: VpnConnection) -> ApiResult<Json<VpnDetail>> {
    overview(state, vec![connection])
        .await
        .connections
        .pop()
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// Returns one VPN connection with its state.
#[utoipa::path(get, path = "/api/v1/vpn-connections/{id}", tag = "trunks", params(("id" = Uuid, Path)), responses((status = 200, body = VpnDetail)))]
pub async fn get_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<VpnDetail>> {
    auth.require_perm(Permission::TrunksView)?;
    let connection = vpn::get(&state.db, auth.tenant, id).await?;
    detail(&state, connection).await
}

/// Changes a VPN connection (admin). Keys that are not sent stay unchanged.
#[utoipa::path(put, path = "/api/v1/vpn-connections/{id}", tag = "trunks", params(("id" = Uuid, Path)), request_body = VpnInput, responses((status = 200, body = VpnConnection)))]
pub async fn update_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<VpnInput>,
) -> ApiResult<Json<VpnConnection>> {
    auth.require_perm(Permission::TrunksManage)?;
    let keys_changed = input.private_key.as_deref().is_some_and(|k| !k.is_empty())
        || input.preshared_key.is_some();
    let connection = vpn::update(&state.db, auth.tenant, &state.secrets, id, input).await?;
    record(&state, &auth, "update", &connection, keys_changed).await?;
    state.vpn.notify();
    Ok(Json(connection))
}

/// Deletes a VPN connection (admin). The network service removes the tunnel.
#[utoipa::path(delete, path = "/api/v1/vpn-connections/{id}", tag = "trunks", params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn delete_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require_perm(Permission::TrunksManage)?;
    let connection = vpn::get(&state.db, auth.tenant, id).await?;
    vpn::delete(&state.db, auth.tenant, id).await?;
    record(&state, &auth, "delete", &connection, false).await?;
    state.vpn.notify();
    Ok(StatusCode::NO_CONTENT)
}

/// Checks the Internet path of a VPN connection now (admin). This needs a
/// STUN server in the connection.
#[utoipa::path(post, path = "/api/v1/vpn-connections/{id}/check", tag = "trunks", params(("id" = Uuid, Path)), responses((status = 200, body = VpnStatus)))]
pub async fn check_vpn(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<VpnStatus>> {
    auth.require_perm(Permission::TrunksManage)?;
    let connection = vpn::get(&state.db, auth.tenant, id).await?;
    if !connection.enabled {
        return Err(ApiError::Conflict("the VPN connection is disabled".into()));
    }
    // The connection can be newer than the last list of the service.
    state
        .vpn
        .sync(&state.db, &state.secrets)
        .await
        .map_err(ApiError::Device)?;
    let response = state
        .vpn
        .call(&Request::Check { id })
        .await
        .map_err(|e| ApiError::Device(e.to_string()))?;
    let status = response.connections.into_iter().find(|s| s.id == id);
    match status {
        Some(status) => Ok(Json(status.into())),
        None => Err(ApiError::Device(response.error.unwrap_or_else(|| {
            "the network service does not know the connection".into()
        }))),
    }
}
