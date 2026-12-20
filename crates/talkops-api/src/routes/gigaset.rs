//! Gigaset desired policies, redacted artifact previews and authenticated asset delivery.
use crate::{
    AppState,
    auth::AuthUser,
    error::{ApiError, ApiResult},
    util::constant_time_eq,
};
use axum::{
    Json,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use talkops_core::{
    audit, dect, gigaset as store,
    phones::{self, Phone},
    roles::Permission,
    tenant::TenantId,
};
use talkops_provisioning::gigaset_policy::{self as policy, Policy};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_catalog))
        .routes(routes!(get_defaults, put_defaults))
        .routes(routes!(get_policy, put_policy))
        .routes(routes!(preview))
        .routes(routes!(list_assets, add_asset))
        .routes(routes!(delete_asset))
        .layer(DefaultBodyLimit::max(90 * 1024 * 1024))
}
fn decode(value: Value) -> ApiResult<Policy> {
    serde_json::from_value(value)
        .map_err(|_| ApiError::BadRequest("invalid Gigaset policy document".into()))
}
fn encode(p: &Policy) -> ApiResult<Value> {
    serde_json::to_value(p).map_err(|e| ApiError::Internal(e.to_string()))
}
async fn phone(state: &AppState, tenant: TenantId, id: Uuid) -> ApiResult<Phone> {
    let phone = phones::get(&state.db, tenant, id).await?;
    if state
        .phone_catalog
        .get(&phone.model)
        .is_none_or(|m| m.vendor != "gigaset")
    {
        return Err(ApiError::BadRequest("select a Gigaset DECT system".into()));
    }
    Ok(phone)
}
pub async fn load(
    state: &AppState,
    tenant: TenantId,
    id: Uuid,
) -> ApiResult<(Policy, i64, i64, Value)> {
    let own = store::get(&state.db, &state.secrets, tenant, Some(id)).await?;
    let defaults = store::get(&state.db, &state.secrets, tenant, None).await?;
    Ok((
        decode(own.policy)?.inherit(&decode(defaults.policy)?),
        own.revision,
        defaults.revision,
        own.downloaded,
    ))
}
async fn view(state: &AppState, tenant: TenantId, id: Option<Uuid>) -> ApiResult<Value> {
    let row = store::get(&state.db, &state.secrets, tenant, id).await?;
    let mut p = decode(row.policy)?;
    p.redact();
    let defaults = store::get(&state.db, &state.secrets, tenant, None).await?;
    let mut d = decode(defaults.policy)?;
    d.redact();
    Ok(
        json!({"revision":row.revision,"policy":p,"downloaded":row.downloaded,"defaults_revision":defaults.revision,"defaults":d}),
    )
}
#[utoipa::path(get,path="/api/v1/gigaset/catalog",tag="phones",responses((status=200,body=Object)))]
async fn get_catalog(auth: AuthUser) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    Ok(Json(
        json!({"catalog":policy::catalog(),"models":policy::MODELS}),
    ))
}
#[utoipa::path(get,path="/api/v1/gigaset/defaults",tag="phones",responses((status=200,body=Object)))]
async fn get_defaults(State(state): State<AppState>, auth: AuthUser) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    Ok(Json(view(&state, auth.tenant, None).await?))
}
#[utoipa::path(put,path="/api/v1/gigaset/defaults",tag="phones",request_body=Object,responses((status=200,body=Object)))]
async fn put_defaults(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    save(&state, &auth, None, input).await
}
#[utoipa::path(get,path="/api/v1/phones/{id}/gigaset",tag="phones",params(("id"=Uuid,Path)),responses((status=200,body=Object)))]
async fn get_policy(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    phone(&state, auth.tenant, id).await?;
    Ok(Json(view(&state, auth.tenant, Some(id)).await?))
}
#[utoipa::path(put,path="/api/v1/phones/{id}/gigaset",tag="phones",params(("id"=Uuid,Path)),request_body=Object,responses((status=200,body=Object)))]
async fn put_policy(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    phone(&state, auth.tenant, id).await?;
    save(&state, &auth, Some(id), input).await
}
async fn save(
    state: &AppState,
    auth: &AuthUser,
    id: Option<Uuid>,
    input: Value,
) -> ApiResult<Json<Value>> {
    let expected = input["revision"]
        .as_i64()
        .ok_or_else(|| ApiError::BadRequest("revision is required".into()))?;
    let old = store::get(&state.db, &state.secrets, auth.tenant, id).await?;
    let mut next = input["policy"].clone();
    policy::restore_secrets(&mut next, &encode(&decode(old.policy)?)?)
        .map_err(ApiError::BadRequest)?;
    let next = decode(next)?;
    next.validate(id.is_none()).map_err(ApiError::BadRequest)?;
    if let Some(id) = id {
        validate_system(state, auth.tenant, id, &next).await?;
    } else {
        for phone in phones::list(&state.db, auth.tenant).await? {
            if state
                .phone_catalog
                .get(&phone.model)
                .is_some_and(|m| m.vendor == "gigaset")
            {
                let own =
                    store::get(&state.db, &state.secrets, auth.tenant, Some(phone.id)).await?;
                decode(own.policy)?
                    .inherit(&next)
                    .validate(false)
                    .map_err(ApiError::BadRequest)?;
            }
        }
    }
    let row = store::save(
        &state.db,
        &state.secrets,
        auth.tenant,
        id,
        expected,
        &encode(&next)?,
    )
    .await?;
    audit::record(&state.db,&auth.actor(),"update","gigaset_policy",id.map(|v|v.to_string()),json!({"revision":row.revision,"tenant_defaults":id.is_none(),"maintenance_armed":next.maintenance_armed})).await?;
    Ok(Json(view(state, auth.tenant, id).await?))
}
async fn validate_system(
    state: &AppState,
    tenant: TenantId,
    id: Uuid,
    p: &Policy,
) -> ApiResult<()> {
    let defaults = store::get(&state.db, &state.secrets, tenant, None).await?;
    p.inherit(&decode(defaults.policy)?)
        .validate(false)
        .map_err(ApiError::BadRequest)?;
    let handsets = dect::handsets(&state.db, tenant, id).await?;
    if p.handsets
        .keys()
        .any(|ipui| !handsets.iter().any(|h| &h.ipui == ipui))
    {
        return Err(ApiError::BadRequest(
            "policy handset is not assigned to this system".into(),
        ));
    }
    let cells = dect::cells(&state.db, tenant, id).await?;
    let base = phones::get(&state.db, tenant, id).await?;
    if p.cells
        .keys()
        .any(|mac| mac != &base.mac && !cells.iter().any(|c| &c.mac == mac))
    {
        return Err(ApiError::BadRequest(
            "policy cell is not assigned to this system".into(),
        ));
    }
    let assets = store::assets(&state.db, tenant, id).await?;
    for (reference, kind) in asset_refs(p) {
        if !assets
            .iter()
            .any(|a| a.id.to_string() == reference && a.kind == kind)
        {
            return Err(ApiError::BadRequest(
                "missing or incompatible system asset".into(),
            ));
        }
    }
    if let Some(client) = &p.client_certificate {
        let cert = Uuid::parse_str(&client.certificate)
            .map_err(|_| ApiError::BadRequest("invalid certificate ID".into()))?;
        let key = Uuid::parse_str(&client.key)
            .map_err(|_| ApiError::BadRequest("invalid private key ID".into()))?;
        let cert = store::asset_bytes(&state.db, &state.secrets, tenant, id, cert).await?;
        let key = store::asset_bytes(&state.db, &state.secrets, tenant, id, key).await?;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
        let certs = CertificateDer::pem_slice_iter(&cert)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ApiError::BadRequest("invalid certificate PEM".into()))?;
        let key = PrivateKeyDer::from_pem_slice(&key)
            .map_err(|_| ApiError::BadRequest("invalid unencrypted private key PEM".into()))?;
        rustls::sign::CertifiedKey::from_der(certs, key, &rustls::crypto::ring::default_provider())
            .and_then(|c| c.keys_match())
            .map_err(|_| {
                ApiError::BadRequest(
                    "certificate and private key do not match or are unsupported".into(),
                )
            })?;
    }
    for w in &p.update_windows {
        if w.enabled && w.asset_id.is_none() {
            return Err(ApiError::BadRequest(
                "an enabled update window requires a firmware asset".into(),
            ));
        }
        if let Some(asset) = w
            .asset_id
            .as_ref()
            .and_then(|id| assets.iter().find(|a| a.id.to_string() == *id))
        {
            if p.handsets
                .values()
                .any(|h| h.suota_window == w.slot && h.model != asset.model)
            {
                return Err(ApiError::BadRequest(
                    "firmware model does not match the assigned handsets".into(),
                ));
            }
        }
    }
    Ok(())
}
fn asset_refs(p: &Policy) -> Vec<(&str, &str)> {
    let mut refs: Vec<_> = p
        .ca_certificates
        .iter()
        .map(|id| (id.as_str(), "certificate"))
        .collect();
    if let Some(c) = &p.client_certificate {
        refs.extend([
            (c.certificate.as_str(), "certificate"),
            (c.key.as_str(), "private_key"),
        ]);
    }
    refs.extend(
        p.update_windows
            .iter()
            .filter_map(|w| w.asset_id.as_deref().map(|id| (id, "firmware"))),
    );
    refs
}
#[utoipa::path(get,path="/api/v1/phones/{id}/gigaset/assets",tag="phones",params(("id"=Uuid,Path)),responses((status=200,body=Object)))]
async fn list_assets(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    phone(&state, auth.tenant, id).await?;
    Ok(Json(json!(
        store::assets(&state.db, auth.tenant, id).await?
    )))
}
fn validate_pem_asset(kind: &str, bytes: &[u8]) -> ApiResult<()> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
    let invalid =
        || ApiError::BadRequest("invalid or unsupported PEM certificate/private key".into());
    match kind {
        "certificate" => {
            let certs = CertificateDer::pem_slice_iter(bytes)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| invalid())?;
            if certs.is_empty() {
                return Err(invalid());
            }
            let mut store = rustls::RootCertStore::empty();
            for cert in certs {
                store.add(cert).map_err(|_| invalid())?;
            }
        }
        "private_key" => {
            let key = PrivateKeyDer::from_pem_slice(bytes).map_err(|_| invalid())?;
            rustls::crypto::ring::sign::any_supported_type(&key).map_err(|_| invalid())?;
        }
        _ => {}
    }
    Ok(())
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct AssetInput {
    name: String,
    kind: String,
    model: String,
    version: String,
    content_base64: String,
}
#[utoipa::path(post,path="/api/v1/phones/{id}/gigaset/assets",tag="phones",params(("id"=Uuid,Path)),request_body=AssetInput,responses((status=200,body=Object)))]
async fn add_asset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<AssetInput>,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    phone(&state, auth.tenant, id).await?;
    if input.kind == "firmware"
        && (!policy::MODELS.contains(&input.model.as_str()) || input.version.is_empty())
    {
        return Err(ApiError::BadRequest(
            "handset firmware requires a supported model and version".into(),
        ));
    }
    let bytes = STANDARD
        .decode(&input.content_base64)
        .map_err(|_| ApiError::BadRequest("invalid asset base64".into()))?;
    if bytes.len() > store::MAX_ASSET || input.kind != "firmware" && bytes.len() > 1024 * 1024 {
        return Err(ApiError::BadRequest(
            "Gigaset asset exceeds size limit".into(),
        ));
    }
    validate_pem_asset(&input.kind, &bytes)?;
    let row = store::add_asset(
        &state.db,
        &state.secrets,
        auth.tenant,
        id,
        store::NewAsset {
            name: &input.name,
            kind: &input.kind,
            model: &input.model,
            version: &input.version,
            bytes: &bytes,
        },
    )
    .await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "create",
        "gigaset_asset",
        Some(row.id.to_string()),
        json!({"phone_id":id,"kind":row.kind,"size":row.size}),
    )
    .await?;
    Ok(Json(json!(row)))
}
#[utoipa::path(delete,path="/api/v1/phones/{id}/gigaset/assets/{asset}",tag="phones",params(("id"=Uuid,Path),("asset"=Uuid,Path)),responses((status=204)))]
async fn delete_asset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, asset)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    auth.require_perm(Permission::PhonesManage)?;
    phone(&state, auth.tenant, id).await?;
    let (p, _, _, _) = load(&state, auth.tenant, id).await?;
    if asset_refs(&p)
        .iter()
        .any(|(id, _)| *id == asset.to_string())
    {
        return Err(ApiError::BadRequest(
            "remove the asset assignment before deleting this file".into(),
        ));
    }
    store::delete_asset(&state.db, &state.secrets, auth.tenant, id, asset).await?;
    audit::record(
        &state.db,
        &auth.actor(),
        "delete",
        "gigaset_asset",
        Some(asset.to_string()),
        json!({"phone_id":id}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
#[utoipa::path(post,path="/api/v1/phones/{id}/gigaset/preview",tag="phones",params(("id"=Uuid,Path)),responses((status=200,body=Object)))]
async fn preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    auth.require_perm(Permission::PhonesManage)?;
    let phone = phone(&state, auth.tenant, id).await?;
    let (mut p, revision, defaults_revision, downloaded) = load(&state, auth.tenant, id).await?;
    p.redact();
    let base = super::provisioning::preview_phone(&state, auth.tenant, &phone, &headers).await?;
    let enrolled = active_handsets(&state, auth.tenant, id).await?;
    let handsets: BTreeMap<_, _> = p
        .handsets
        .iter()
        .filter(|(ipui, _)| enrolled.contains(*ipui))
        .map(|(ipui, h)| (ipui.clone(), policy::handset_xml(&p.handset_values(h))))
        .collect();
    Ok(Json(
        json!({"base":base,"handsets":handsets,"revision":revision,"defaults_revision":defaults_revision,"downloaded":downloaded,"maintenance_armed":p.maintenance_armed}),
    ))
}
async fn active_handsets(
    state: &AppState,
    tenant: TenantId,
    id: Uuid,
) -> ApiResult<BTreeSet<String>> {
    let accounts = phones::accounts(&state.db, id).await?;
    Ok(dect::handsets(&state.db, tenant, id)
        .await?
        .into_iter()
        .filter(|h| {
            h.registration == dect::Registration::Register
                && accounts.iter().any(|a| a.device_id == h.device_id)
        })
        .map(|h| h.ipui)
        .collect())
}
/// Overlay generated XML after the vendor template. No managed identities enter this map.
pub async fn apply(
    state: &AppState,
    tenant: TenantId,
    phone: &Phone,
    xml: &str,
    endpoint: &str,
    token: &str,
    redacted: bool,
) -> ApiResult<String> {
    let (mut p, revision, defaults_revision, _) = load(state, tenant, phone.id).await?;
    p.validate(false).map_err(ApiError::BadRequest)?;
    if redacted {
        p.redact();
    }
    let root = format!(
        "{}/gs/{}/{token}",
        endpoint.trim_end_matches('/'),
        phone.mac
    );
    let mut values = BTreeMap::new();
    for (k, v) in &p.base {
        if let Some(v) = v {
            let v = if k.starts_with("WebUIAccounts.") && k.ends_with(".Password") && !redacted {
                store::admin_password(v)
            } else {
                v.clone()
            };
            values.insert(k.clone(), v);
        }
    }
    let enrolled = active_handsets(state, tenant, phone.id).await?;
    // With internal telephony, the SIP account is separate from the handset.
    let internal = dect::internal_telephony(&state.db, tenant, phone.id).await?;
    let mut trunks = BTreeMap::new();
    if internal {
        for h in dect::handsets(&state.db, tenant, phone.id).await? {
            let index = h.account_index.and_then(|i| u16::try_from(i).ok());
            if let Some(id) = index.and_then(talkops_provisioning::gigaset::trunk_id) {
                trunks.insert(h.ipui, id);
            }
        }
    }
    for ipui in &enrolled {
        let mut account = p.account_defaults.clone();
        let h = p.handsets.get(ipui);
        if policy::version(&p.base_firmware).is_some_and(|v| v >= (2, 68, 0)) {
            values.insert(
                format!("hs.{ipui}.HsProvisioningId"),
                h.map_or(0, |h| h.provisioning_window).to_string(),
            );
            values.insert(
                format!("hs.{ipui}.SuotaWindow"),
                h.map_or(0, |h| h.suota_window).to_string(),
            );
        }
        if let Some(h) = h {
            account.extend(h.account.clone());
        }
        for (k, v) in account {
            if let Some(v) = v {
                let mut owner = ipui;
                if internal && k.starts_with("SipAccount.") {
                    // Gigaset documents only the mailbox for these accounts.
                    match trunks.get(ipui) {
                        Some(trunk) if k.contains(".VoiceMail") => owner = trunk,
                        _ => continue,
                    }
                }
                values.insert(k.replace("{ipui}", owner), v);
            }
        }
    }
    for (mac, fields) in &p.cells {
        for (k, v) in fields {
            if let Some(v) = v {
                values.insert(format!("ConfirmedBaseStations.{mac}.{k}"), v.clone());
            }
        }
    }
    if policy::version(&p.base_firmware).is_some_and(|v| v >= (2, 68, 0)) {
        for slot in 1..=2 {
            values.insert(format!("HsProvisioning.{slot}.Enabled"), "0".into());
        }
    }
    for w in &p.windows {
        let prefix = format!("HsProvisioning.{}", w.slot);
        for (k, v) in [
            ("Enabled", u8::from(w.enabled).to_string()),
            ("Name", w.name.clone()),
            ("StartTime", w.start.clone()),
            ("DaysOfWeek", w.days.join(",")),
            ("Url", format!("{root}/handsets/%IPUI.xml")),
            ("Version", format!("{:014}", revision + defaults_revision)),
            ("ForceProvisioning", u8::from(w.force).to_string()),
        ] {
            values.insert(format!("{prefix}.{k}"), v);
        }
    }
    if policy::version(&p.base_firmware).is_some_and(|v| v >= (2, 68, 0)) {
        values.insert(
            "DmGlobal.0.SuotaEnable".into(),
            u8::from(
                p.update_windows.iter().any(|w| w.enabled)
                    || p.handsets.values().any(|h| h.suota_window != 0),
            )
            .to_string(),
        );
        for slot in 1..=2 {
            values.insert(format!("SuotaWindow.{slot}.Enabled"), "0".into());
            values.insert(format!("SuotaPackage.{slot}.Url"), String::new());
        }
    }
    for w in &p.update_windows {
        let prefix = format!("SuotaWindow.{}", w.slot);
        for (k, v) in [
            ("Enabled", u8::from(w.enabled).to_string()),
            ("Name", w.name.clone()),
            ("StartTime", w.start.clone()),
            ("DaysOfWeek", w.days.join(",")),
            ("Duration", w.duration.to_string()),
        ] {
            values.insert(format!("{prefix}.{k}"), v);
        }
        if let Some(id) = &w.asset_id {
            values.insert(
                format!("SuotaPackage.{}.Url", w.slot),
                format!("{root}/assets/{id}"),
            );
        }
    }
    if values
        .values()
        .any(|v| v.starts_with(&root) && v.len() > 254)
    {
        return Err(ApiError::BadRequest(
            "Gigaset resource URL exceeds 254 bytes; shorten the provisioning endpoint".into(),
        ));
    }
    let mut operations = String::new();
    let mut custom = String::new();
    if p.maintenance_armed {
        if let Some(n) = &p.network {
            let mut network = BTreeMap::from([
                ("network.lan.proto".into(), n.mode.clone()),
                (
                    "network.lan.ifname".into(),
                    if n.vlan.is_some() { "vlan" } else { "eth0" }.into(),
                ),
                ("network.lan.dns".into(), n.dns.join(";")),
            ]);
            if n.mode == "static" {
                network.extend([
                    ("network.lan.ipaddr".into(), n.address.clone()),
                    ("network.lan.netmask".into(), n.netmask.clone()),
                    ("network.lan.gateway".into(), n.gateway.clone()),
                ]);
            }
            if let Some(vlan) = n.vlan {
                network.extend([
                    ("network.vlan.vid".into(), vlan.to_string()),
                    ("network.vlan.prio".into(), n.priority.to_string()),
                ]);
            }
            operations = format!(
                "<oper name=\"set_uci\">\n{}</oper>\n",
                policy::params(&network)
            );
        }
        for id in &p.ca_certificates {
            custom.push_str(&format!(
                "<step type=\"certificate\" url=\"{}\" flags=\"FORCE_ACCEPT\"/>\n",
                policy::escape(&format!("{root}/assets/{id}"))
            ));
        }
        if let Some(c) = &p.client_certificate {
            custom.push_str(&format!(
                "<step type=\"certificate\" url=\"{}\" key=\"{}\" flags=\"CLIENT_CERT\"/>\n",
                policy::escape(&format!("{root}/assets/{}", c.certificate)),
                policy::escape(&format!("{root}/assets/{}", c.key))
            ));
        }
        for s in &p.security_profiles {
            if !s.certificate_path.is_empty() {
                custom.push_str(&format!("<step type=\"add_security_profile\" certificate=\"{}\" key=\"{}\" key_password=\"{}\" profile_name=\"{}\"/>\n",policy::escape(&s.certificate_path),policy::escape(&s.key_path),policy::escape(&s.key_password),policy::escape(&s.name)));
            }
            custom.push_str(&format!("<step type=\"assign_security_profile\" profile_name=\"{}\" service_name=\"{}\"/>\n",policy::escape(&s.name),policy::escape(&s.services.join(","))));
        }
    }
    policy::overlay(xml, &values, &operations, &custom).map_err(ApiError::BadRequest)
}

/// Private delivery uses the complete existing 128-bit per-system token.
pub async fn native(
    state: &AppState,
    rest: &str,
    headers: &HeaderMap,
    method: &Method,
    limiter: &str,
) -> ApiResult<Response> {
    let mut parts = rest.split('/');
    let mac = parts.next().ok_or(ApiError::NotFound)?;
    let token = parts.next().ok_or(ApiError::NotFound)?;
    let kind = parts.next().ok_or(ApiError::NotFound)?;
    let resource = parts.next().ok_or(ApiError::NotFound)?;
    if parts.next().is_some() {
        return Err(ApiError::NotFound);
    }
    let mac = talkops_provisioning::normalize_mac(mac).ok_or(ApiError::NotFound)?;
    let tenant = TenantId::DEFAULT;
    let secrets = phones::provisioning_secrets(&state.db, tenant, &state.secrets, false).await?;
    let found = phones::find_by_mac(&state.db, &mac)
        .await?
        .filter(|(t, p)| {
            *t == tenant
                && constant_time_eq(
                    token.as_bytes(),
                    super::provisioning::cisco_directory_token(&secrets.password, p.id).as_bytes(),
                )
        });
    let Some((_, phone)) = found else {
        if !state.limiter.allow(limiter) {
            return Err(ApiError::TooManyRequests);
        }
        return Err(ApiError::NotFound);
    };
    if state
        .phone_catalog
        .get(&phone.model)
        .is_none_or(|m| m.vendor != "gigaset")
    {
        return Err(ApiError::NotFound);
    }
    let (p, revision, defaults_revision, _) = load(state, tenant, phone.id).await?;
    let (bytes, content_type, artifact) = match kind {
        "handsets" => {
            let ipui = resource
                .strip_suffix(".xml")
                .ok_or(ApiError::NotFound)?
                .to_ascii_lowercase();
            if !active_handsets(state, tenant, phone.id)
                .await?
                .contains(&ipui)
            {
                return Err(ApiError::NotFound);
            }
            let h = p
                .handsets
                .get(&ipui)
                .filter(|h| h.provisioning_window > 0)
                .ok_or(ApiError::NotFound)?;
            (
                policy::handset_xml(&p.handset_values(h)).into_bytes(),
                "application/xml",
                format!("handset:{ipui}"),
            )
        }
        "assets" => {
            if !asset_refs(&p).iter().any(|(id, _)| *id == resource) {
                return Err(ApiError::NotFound);
            }
            let id = Uuid::parse_str(resource).map_err(|_| ApiError::NotFound)?;
            (
                store::asset_bytes(&state.db, &state.secrets, tenant, phone.id, id).await?,
                "application/octet-stream",
                format!("asset:{id}"),
            )
        }
        _ => return Err(ApiError::NotFound),
    };
    let response = byte_response(bytes, content_type, headers, method);
    if response.status() == StatusCode::OK && method == Method::GET {
        store::record_download(
            &state.db,
            tenant,
            phone.id,
            &artifact,
            revision,
            defaults_revision,
        )
        .await?;
    }
    Ok(response)
}
/// One RFC 9110 byte range, including open-ended and suffix requests. Never cache private data.
pub fn byte_response(
    bytes: Vec<u8>,
    content_type: &str,
    headers: &HeaderMap,
    method: &Method,
) -> Response {
    let size = bytes.len();
    let mut range = None;
    if let Some(raw) = headers.get(header::RANGE) {
        range = raw
            .to_str()
            .ok()
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split_once('-'))
            .and_then(|(start, end)| {
                if start.is_empty() {
                    let n = end.parse::<usize>().ok()?;
                    (n > 0 && size > 0).then(|| (size.saturating_sub(n), size - 1))
                } else {
                    let start = start.parse::<usize>().ok()?;
                    let end = if end.is_empty() {
                        size.checked_sub(1)?
                    } else {
                        end.parse::<usize>().ok()?.min(size.saturating_sub(1))
                    };
                    (start < size && end >= start).then_some((start, end))
                }
            });
        if range.is_none() {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [
                    (header::CONTENT_RANGE, format!("bytes */{size}")),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            )
                .into_response();
        }
    }
    let (status, length, content_range) = if let Some((start, end)) = range {
        (
            StatusCode::PARTIAL_CONTENT,
            end - start + 1,
            Some(format!("bytes {start}-{end}/{size}")),
        )
    } else {
        (StatusCode::OK, size, None)
    };
    let body = if method == Method::HEAD {
        Vec::new()
    } else if let Some((start, end)) = range {
        bytes[start..=end].to_vec()
    } else {
        bytes
    };
    let mut response = (status, body).into_response();
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        content_type.parse().expect("static content type"),
    );
    h.insert(header::CONTENT_LENGTH, length.into());
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    if let Some(value) = content_range {
        h.insert(header::CONTENT_RANGE, value.parse().unwrap());
    }
    response
}
