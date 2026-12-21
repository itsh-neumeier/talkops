//! DECT systems of Gigaset bases (ADR 0054): base stations (cells), the
//! DECT manager and the IPUI registration of handsets.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use talkops_core::audit;
use talkops_core::dect::{
    self, CellInput, DectCell, HandsetInput, HandsetPhonebook, HandsetRow, Registration,
};
use talkops_core::phones::{self, Phone};
use talkops_core::roles::Permission;
use talkops_core::tenant::TenantId;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_system))
        .routes(routes!(replace_cells))
        .routes(routes!(set_role))
        .routes(routes!(set_handset, delete_handset))
        .routes(routes!(set_phonebooks))
        .routes(routes!(set_handset_phonebook))
}

/// Registration data of the handset of one account.
#[derive(Serialize, ToSchema)]
pub struct HandsetView {
    pub device_id: Uuid,
    pub account_index: Option<i16>,
    pub ipui: String,
    /// The administrator enters it on the handset to register it.
    pub access_code: String,
    pub registration: Registration,
    /// Used if the system has separate phone books.
    pub phonebook: HandsetPhonebook,
}

impl HandsetView {
    fn new(state: &AppState, row: HandsetRow) -> ApiResult<Self> {
        Ok(Self {
            device_id: row.device_id,
            account_index: row.account_index,
            ipui: row.ipui,
            access_code: state
                .secrets
                .decrypt(&row.access_code_enc)
                .map_err(|e| ApiError::Internal(e.to_string()))?,
            registration: row.registration,
            phonebook: HandsetPhonebook {
                sections: row.phonebook_sections,
                name: row.phonebook_name,
            },
        })
    }
}

/// A DECT system: limits, base stations and handsets.
#[derive(Serialize, ToSchema)]
pub struct DectSystemView {
    /// Base stations the model supports in one system.
    pub max_cells: u16,
    /// Handsets (SIP accounts) the model supports.
    pub max_handsets: u16,
    /// The base has the role "All in one + internal telephony": separate SIP
    /// accounts, at most 8.
    pub internal_telephony: bool,
    /// Each handset has its own phone book (LDAP) instead of the central one.
    pub handset_phonebooks: bool,
    /// Port of the LDAP phone book; `null`: the listener does not run.
    pub ldap_port: Option<u16>,
    pub cells: Vec<DectCell>,
    pub handsets: Vec<HandsetView>,
}

#[derive(Deserialize, ToSchema)]
pub struct CellsInput {
    pub cells: Vec<CellInput>,
}

/// Role of the base as it is set on the device.
#[derive(Deserialize, ToSchema)]
pub struct RoleInput {
    pub internal_telephony: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct PhonebooksInput {
    /// `true`: a phone book for each handset (LDAP); `false`: the central one.
    pub per_handset: bool,
}

/// Checks that the phone is a DECT system model; returns its cell limit.
fn dect_model(state: &AppState, phone: &Phone) -> ApiResult<(u16, u16)> {
    let profile = talkops_provisioning::vendors::profile(&phone.model)
        .filter(|p| p.dect_cells > 0)
        .ok_or_else(|| ApiError::BadRequest("the phone model is not a DECT system".into()))?;
    let accounts = state
        .phone_catalog
        .get(&phone.model)
        .map_or(profile.accounts, |m| m.accounts);
    Ok((profile.dect_cells, accounts))
}

async fn view(
    state: &AppState,
    tenant: TenantId,
    phone: &Phone,
    limits: (u16, u16),
) -> ApiResult<DectSystemView> {
    let cells = dect::cells(&state.db, tenant, phone.id).await?;
    let mut handsets = Vec::new();
    for h in dect::handsets(&state.db, tenant, phone.id).await? {
        handsets.push(HandsetView::new(state, h)?);
    }
    let internal_telephony = dect::internal_telephony(&state.db, tenant, phone.id).await?;
    let role_limit = if internal_telephony {
        dect::INTERNAL_TELEPHONY_ACCOUNTS.unsigned_abs()
    } else {
        u16::MAX
    };
    Ok(DectSystemView {
        max_cells: limits.0,
        max_handsets: limits.1.min(role_limit),
        internal_telephony,
        handset_phonebooks: dect::handset_phonebooks(&state.db, tenant, phone.id).await?
            == Some(true),
        ldap_port: state.ldap_port,
        cells,
        handsets,
    })
}

/// Base stations and handsets of a DECT system (admin; shows access codes).
#[utoipa::path(get, path = "/api/v1/phones/{id}/dect", tag = "phones", params(("id" = Uuid, Path)), responses((status = 200, body = DectSystemView)))]
pub async fn get_system(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DectSystemView>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    let limits = dect_model(&state, &phone)?;
    Ok(Json(view(&state, auth.tenant, &phone, limits).await?))
}

/// Replaces the base stations of a DECT system. The cell with the role
/// `manager` is the DECT manager; the phone takes its MAC. An empty list makes
/// the phone a single cell. Change the role on the devices as well.
#[utoipa::path(put, path = "/api/v1/phones/{id}/dect/cells", tag = "phones", params(("id" = Uuid, Path)), request_body = CellsInput, responses((status = 200, body = DectSystemView)))]
pub async fn replace_cells(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<CellsInput>,
) -> ApiResult<Json<DectSystemView>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    let limits = dect_model(&state, &phone)?;
    let (cells, mac) = dect::replace_cells(
        &state.db,
        auth.tenant,
        id,
        &input.cells,
        usize::from(limits.0),
    )
    .await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "dect_cells",
        Some(id.to_string()),
        json!({
            "manager": mac,
            "previous_manager": (phone.mac != mac).then_some(&phone.mac),
            "cells": cells.iter().map(|c| json!({"mac": c.mac, "role": c.role})).collect::<Vec<_>>(),
        }),
    )
    .await?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    Ok(Json(view(&state, auth.tenant, &phone, limits).await?))
}

/// Records the role of the base: "All in one" or "All in one + internal
/// telephony". TalkOps does not change the role on the device, because the
/// base then deletes its configuration.
#[utoipa::path(put, path = "/api/v1/phones/{id}/dect/role", tag = "phones", params(("id" = Uuid, Path)), request_body = RoleInput, responses((status = 200, body = DectSystemView)))]
pub async fn set_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<RoleInput>,
) -> ApiResult<Json<DectSystemView>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    let limits = dect_model(&state, &phone)?;
    dect::set_internal_telephony(&state.db, auth.tenant, id, input.internal_telephony).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "dect_role",
        Some(id.to_string()),
        json!({"internal_telephony": input.internal_telephony}),
    )
    .await?;
    Ok(Json(view(&state, auth.tenant, &phone, limits).await?))
}

/// Sets the IPUI, access code and registration request of the handset that
/// uses a device on the system. Resync the base to apply it.
#[utoipa::path(put, path = "/api/v1/phones/{id}/dect/handsets/{device_id}", tag = "phones", params(("id" = Uuid, Path), ("device_id" = Uuid, Path)), request_body = HandsetInput, responses((status = 200, body = HandsetView)))]
pub async fn set_handset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, device_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<HandsetInput>,
) -> ApiResult<Json<HandsetView>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    dect_model(&state, &phone)?;
    let row = dect::set_handset(
        &state.db,
        auth.tenant,
        &state.secrets,
        id,
        device_id,
        &input,
    )
    .await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "dect_handset",
        Some(device_id.to_string()),
        json!({"phone_id": id, "ipui": row.ipui, "registration": row.registration}),
    )
    .await?;
    Ok(Json(HandsetView::new(&state, row)?))
}

/// Removes the handset data of a device. A registered handset stays on the
/// base: request `deregister` and resync first.
#[utoipa::path(delete, path = "/api/v1/phones/{id}/dect/handsets/{device_id}", tag = "phones", params(("id" = Uuid, Path), ("device_id" = Uuid, Path)), responses((status = 204)))]
pub async fn delete_handset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, device_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    auth.require_perm(Permission::PhonesManage)?;
    dect::delete_handset(&state.db, auth.tenant, id, device_id).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "delete",
        "dect_handset",
        Some(device_id.to_string()),
        json!({"phone_id": id}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Selects the phone book of a DECT system: one for all handsets (central
/// phone book) or a separate one for each handset (LDAP, ADR 0062).
#[utoipa::path(put, path = "/api/v1/phones/{id}/dect/phonebooks", tag = "phones", params(("id" = Uuid, Path)), request_body = PhonebooksInput, responses((status = 200, body = DectSystemView)))]
pub async fn set_phonebooks(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<PhonebooksInput>,
) -> ApiResult<Json<DectSystemView>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phones::get(&state.db, auth.tenant, id).await?;
    let limits = dect_model(&state, &phone)?;
    if input.per_handset && state.ldap_port.is_none() {
        return Err(ApiError::BadRequest(
            "the LDAP phone book is not available: check TALKOPS_LDAP_LISTEN and the server log"
                .into(),
        ));
    }
    dect::set_handset_phonebooks(&state.db, auth.tenant, id, input.per_handset).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "dect_phonebooks",
        Some(id.to_string()),
        json!({"per_handset": input.per_handset}),
    )
    .await?;
    Ok(Json(view(&state, auth.tenant, &phone, limits).await?))
}

/// Sets the sections and the name of the phone book of one handset. Changed
/// sections apply at once, a changed name after a resync of the base.
#[utoipa::path(put, path = "/api/v1/phones/{id}/dect/handsets/{device_id}/phonebook", tag = "phones", params(("id" = Uuid, Path), ("device_id" = Uuid, Path)), request_body = HandsetPhonebook, responses((status = 200, body = HandsetPhonebook)))]
pub async fn set_handset_phonebook(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, device_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<HandsetPhonebook>,
) -> ApiResult<Json<HandsetPhonebook>> {
    auth.require_perm(Permission::PhonesManage)?;
    let saved = dect::set_handset_phonebook(&state.db, auth.tenant, id, device_id, &input).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "update",
        "dect_handset_phonebook",
        Some(device_id.to_string()),
        json!({"phone_id": id, "sections": saved.sections, "name": saved.name}),
    )
    .await?;
    Ok(Json(saved))
}
