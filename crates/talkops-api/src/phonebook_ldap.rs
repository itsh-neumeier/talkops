//! Read-only LDAP listener with the phone book of each DECT handset
//! (ADR 0062). A Gigaset base cannot name the handset in an XML directory
//! request, but it can log in to LDAP with a separate user for each handset.
//!
//! The directory is flat: `dc=talkops` with one entry for each contact. It has
//! the global contacts and the phone book sections of the handset, no users
//! and no secrets. A search always uses the current contacts.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use ldap3_proto::LdapCodec;
use ldap3_proto::control::LdapControl;
use ldap3_proto::proto::{
    LdapBindCred, LdapBindResponse, LdapExtendedResponse, LdapFilter, LdapMsg, LdapOp,
    LdapPartialAttribute, LdapResult, LdapResultCode, LdapSearchRequest, LdapSearchResultEntry,
    LdapSearchScope, LdapSubstringFilter,
};
use sqlx::PgPool;
use talkops_core::dialing::DialPlanSettings as DialPlan;
use talkops_core::error::CoreResult;
use talkops_core::tenant::TenantId;
use talkops_core::{dect, phones, settings};
use talkops_provisioning::gigaset::LDAP_BASE_DN;
use talkops_provisioning::gigaset_directory::fold;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio_util::codec::Framed;

use crate::AppState;
use crate::util::constant_time_eq;

const MAX_CONNECTIONS: usize = 128;
/// Requests are small; responses do not count.
const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Entries in one result, also if the client sets no limit.
const MAX_ENTRIES: usize = 2000;
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15);
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// Slows down password guessing.
const FAILED_LOGIN_DELAY: Duration = Duration::from_secs(1);

/// LDAP user of a handset.
pub fn username(ipui: &str) -> String {
    format!("hs-{ipui}")
}

/// LDAP password of a handset. It is derived from the provisioning password,
/// so there is no additional secret to store.
pub fn password(secret: &str, ipui: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(format!("gigaset-ldap:{ipui}:{secret}"));
    hex::encode(digest)[..32].to_owned()
}

/// Accepts connections in the background.
pub fn spawn(listener: TcpListener, state: AppState) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    tokio::spawn(async move {
        loop {
            let (stream, peer) = match listener.accept().await {
                Ok(connection) => connection,
                Err(err) => {
                    tracing::warn!(error = %err, "LDAP phone book: accept failed");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                tracing::warn!(%peer, "LDAP phone book: too many connections");
                continue;
            };
            let state = state.clone();
            tokio::spawn(async move {
                if let Err(err) = serve(stream, &state).await {
                    tracing::debug!(%peer, error = %err, "LDAP phone book: connection ended");
                }
                drop(slot);
            });
        }
    });
}

fn result(code: LdapResultCode, message: &str) -> LdapResult {
    LdapResult {
        code,
        matcheddn: String::new(),
        message: message.to_owned(),
        referral: Vec::new(),
    }
}

async fn serve(stream: TcpStream, state: &AppState) -> std::io::Result<()> {
    let mut io = Framed::new(stream, LdapCodec::new(Some(MAX_REQUEST_BYTES), None));
    // IPUI of the handset after a successful login.
    let mut handset: Option<String> = None;
    loop {
        let wait = if handset.is_some() {
            IDLE_TIMEOUT
        } else {
            LOGIN_TIMEOUT
        };
        let Ok(Some(msg)) = tokio::time::timeout(wait, io.next()).await else {
            return Ok(());
        };
        let msg = msg?;
        let id = msg.msgid;
        let denied = || result(LdapResultCode::UnwillingToPerform, "read-only directory");
        let reply = match msg.op {
            LdapOp::BindRequest(req) => {
                handset = None;
                let res = match &req.cred {
                    _ if req.version != 3 => {
                        result(LdapResultCode::ProtocolError, "LDAP version 3 only")
                    }
                    // An anonymous client can read the root entry only.
                    LdapBindCred::Simple(password) if req.dn.is_empty() && password.is_empty() => {
                        result(LdapResultCode::Success, "")
                    }
                    LdapBindCred::Simple(password) => {
                        handset = login(state, &req.dn, password).await;
                        if handset.is_some() {
                            result(LdapResultCode::Success, "")
                        } else {
                            tracing::info!(
                                user = printable(&req.dn),
                                "LDAP phone book: failed login"
                            );
                            tokio::time::sleep(FAILED_LOGIN_DELAY).await;
                            result(LdapResultCode::InvalidCredentials, "")
                        }
                    }
                    _ => result(LdapResultCode::AuthMethodNotSupported, "simple bind only"),
                };
                LdapOp::BindResponse(LdapBindResponse {
                    res,
                    saslcreds: None,
                })
            }
            LdapOp::SearchRequest(req) => {
                let (entries, res, ctrl) = search(state, handset.as_deref(), &req, &msg.ctrl).await;
                tracing::debug!(
                    handset, base = printable(&req.base), scope = ?req.scope, filter = ?req.filter,
                    limit = req.sizelimit, entries = entries.len(), code = ?res.code,
                    "LDAP phone book: search"
                );
                for entry in entries {
                    io.feed(LdapMsg::new(id, LdapOp::SearchResultEntry(entry)))
                        .await?;
                }
                io.send(LdapMsg::new_with_ctrls(
                    id,
                    LdapOp::SearchResultDone(res),
                    ctrl,
                ))
                .await?;
                continue;
            }
            LdapOp::UnbindRequest => return Ok(()),
            // A result is complete before the next request is read.
            LdapOp::AbandonRequest(_) => continue,
            LdapOp::ExtendedRequest(_) => LdapOp::ExtendedResponse(LdapExtendedResponse {
                res: result(LdapResultCode::ProtocolError, "unsupported operation"),
                name: None,
                value: None,
            }),
            LdapOp::ModifyRequest(_) => LdapOp::ModifyResponse(denied()),
            LdapOp::AddRequest(_) => LdapOp::AddResponse(denied()),
            LdapOp::DelRequest(_) => LdapOp::DelResponse(denied()),
            LdapOp::ModifyDNRequest(_) => LdapOp::ModifyDNResponse(denied()),
            LdapOp::CompareRequest(_) => LdapOp::CompareResult(denied()),
            // Responses are not valid from a client.
            _ => return Ok(()),
        };
        io.send(LdapMsg::new(id, reply)).await?;
    }
}

/// Client input for the log.
fn printable(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(80).collect()
}

/// The user name of a bind: `hs-<ipui>` or a DN such as `uid=hs-<ipui>,…`.
fn bind_user(dn: &str) -> &str {
    let first = dn.split(',').next().unwrap_or_default().trim();
    first.split_once('=').map_or(first, |(_, value)| value)
}

/// IPUI of the handset if the login is correct.
async fn login(state: &AppState, dn: &str, given: &str) -> Option<String> {
    let ipui = dect::normalize_ipui(bind_user(dn).strip_prefix("hs-")?).ok()?;
    let tenant = TenantId::DEFAULT;
    let check = async {
        let secrets =
            phones::provisioning_secrets(&state.db, tenant, &state.secrets, false).await?;
        let expected = password(&secrets.password, &ipui);
        CoreResult::Ok(
            constant_time_eq(given.as_bytes(), expected.as_bytes())
                && dect::phonebook_of_ipui(&state.db, tenant, &ipui)
                    .await?
                    .is_some(),
        )
    };
    match check.await {
        Ok(true) => Some(ipui),
        Ok(false) => None,
        Err(err) => {
            tracing::error!(error = %err, "LDAP phone book: cannot check a login");
            None
        }
    }
}

/// A contact with its LDAP attributes.
struct Entry {
    dn: String,
    sort: (String, String),
    attrs: Vec<(&'static str, String)>,
}

/// Attributes of the work, mobile and other number of a contact.
const PHONE_ATTRS: [&str; 3] = ["telephoneNumber", "mobile", "homePhone"];

/// Contacts of a handset sorted by surname; `None` if the handset has no
/// phone book any more.
async fn entries(db: &PgPool, ipui: &str) -> CoreResult<Option<(Vec<Entry>, DialPlan)>> {
    let tenant = TenantId::DEFAULT;
    let Some(sections) = dect::phonebook_of_ipui(db, tenant, ipui).await? else {
        return Ok(None);
    };
    let plan = settings::get(db, tenant).await?.dial_plan();
    let mut out: Vec<Entry> = phones::list_contacts(db, tenant)
        .await?
        .into_iter()
        .filter(|c| c.section_id.is_none_or(|id| sections.contains(&id)))
        .filter_map(|c| {
            let numbers: Vec<_> = PHONE_ATTRS
                .into_iter()
                .zip([&c.phone_work, &c.phone_mobile, &c.phone_other])
                .filter(|(_, n)| !n.is_empty())
                .map(|(attr, n)| (attr, plan.for_display(n)))
                .collect();
            if numbers.is_empty() {
                return None;
            }
            let cn = c.display_name();
            // `sn` is mandatory for a person: use the other name without one.
            let (sn, given) = match (c.last_name.as_str(), c.first_name.as_str()) {
                ("", "") => (cn.clone(), ""),
                ("", first) => (first.to_owned(), ""),
                (last, first) => (last.to_owned(), first),
            };
            let display = if given.is_empty() {
                sn.clone()
            } else {
                format!("{sn}, {given}")
            };
            let sort = (fold(&sn), fold(given));
            let mut attrs = vec![
                ("objectClass", "inetOrgPerson".to_owned()),
                ("uid", c.id.to_string()),
                ("cn", cn),
                ("sn", sn),
                ("displayName", display),
                ("givenName", given.to_owned()),
                ("o", c.company),
            ];
            attrs.retain(|(_, value)| !value.is_empty());
            attrs.extend(numbers);
            Some(Entry {
                dn: format!("uid={},{LDAP_BASE_DN}", c.id),
                sort,
                attrs,
            })
        })
        .collect();
    out.sort_by(|a, b| a.sort.cmp(&b.sort));
    Ok(Some((out, plan)))
}

type Found = (Vec<LdapSearchResultEntry>, LdapResult, Vec<LdapControl>);

async fn search(
    state: &AppState,
    handset: Option<&str>,
    req: &LdapSearchRequest,
    controls: &[LdapControl],
) -> Found {
    let done = |code| (Vec::new(), result(code, ""), Vec::new());
    let single = |entry| (vec![entry], result(LdapResultCode::Success, ""), Vec::new());
    let base = normalize_dn(&req.base);
    if base.is_empty() && req.scope == LdapSearchScope::Base {
        let root = [
            ("objectClass", "top".to_owned()),
            ("namingContexts", LDAP_BASE_DN.to_owned()),
            ("supportedLDAPVersion", "3".to_owned()),
        ];
        return single(attributes("", &root, req));
    }
    let Some(handset) = handset else {
        return done(LdapResultCode::InsufficentAccessRights);
    };
    let (entries, plan) = match entries(&state.db, handset).await {
        Ok(Some(found)) => found,
        Ok(None) => return done(LdapResultCode::InsufficentAccessRights),
        Err(err) => {
            tracing::error!(error = %err, "LDAP phone book: cannot load contacts");
            return done(LdapResultCode::Unavailable);
        }
    };
    let whole = base.is_empty() || base == LDAP_BASE_DN;
    if whole && req.scope == LdapSearchScope::Base {
        let domain = [
            ("objectClass", "domain".to_owned()),
            ("dc", "talkops".to_owned()),
        ];
        return single(attributes(LDAP_BASE_DN, &domain, req));
    }
    if !whole && !entries.iter().any(|e| e.dn == base) {
        return done(LdapResultCode::NoSuchObject);
    }
    // A contact has no entries below it.
    let itself = matches!(req.scope, LdapSearchScope::Base | LdapSearchScope::Subtree);
    let mut hits: Vec<&Entry> = entries
        .iter()
        .filter(|e| (whole || itself && e.dn == base) && matches(&req.filter, e, &plan))
        .collect();

    // Paged results (RFC 2696); the cookie is the position of the next page.
    let page = controls.iter().find_map(|c| match c {
        LdapControl::SimplePagedResults { size, cookie } => Some((*size, cookie)),
        _ => None,
    });
    let mut controls = Vec::new();
    if let Some((size, cookie)) = page {
        let from = std::str::from_utf8(cookie)
            .ok()
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(0)
            .min(hits.len());
        let size = usize::try_from(size).unwrap_or(0).min(MAX_ENTRIES);
        let to = (from + size).min(hits.len());
        controls.push(LdapControl::SimplePagedResults {
            size: i64::try_from(hits.len()).unwrap_or(0),
            cookie: if size > 0 && to < hits.len() {
                to.to_string().into_bytes()
            } else {
                Vec::new()
            },
        });
        hits = hits[from..to].to_vec();
    }
    let limit = match usize::try_from(req.sizelimit) {
        Ok(n) if n > 0 => n.min(MAX_ENTRIES),
        _ => MAX_ENTRIES,
    };
    let code = if hits.len() > limit {
        LdapResultCode::SizeLimitExceeded
    } else {
        LdapResultCode::Success
    };
    let found = hits
        .into_iter()
        .take(limit)
        .map(|e| attributes(&e.dn, &e.attrs, req))
        .collect();
    (found, result(code, ""), controls)
}

fn normalize_dn(dn: &str) -> String {
    let parts: Vec<_> = dn.split(',').map(str::trim).collect();
    let dn = parts.join(",").to_lowercase();
    // "0" is the default search base of a Gigaset base: the whole tree.
    if dn == "0" { String::new() } else { dn }
}

/// The requested attributes of an entry.
fn attributes(
    dn: &str,
    attrs: &[(&'static str, String)],
    req: &LdapSearchRequest,
) -> LdapSearchResultEntry {
    let all = req.attrs.is_empty() || req.attrs.iter().any(|a| a == "*");
    LdapSearchResultEntry {
        dn: dn.to_owned(),
        attributes: attrs
            .iter()
            .filter(|(name, _)| all || req.attrs.iter().any(|a| a.eq_ignore_ascii_case(name)))
            .map(|(name, value)| LdapPartialAttribute {
                atype: (*name).to_owned(),
                vals: if req.typesonly {
                    Vec::new()
                } else {
                    vec![value.clone().into_bytes()]
                },
            })
            .collect(),
    }
}

fn matches(filter: &LdapFilter, entry: &Entry, plan: &DialPlan) -> bool {
    let any = |attr: &str, test: &dyn Fn(&'static str, &str) -> bool| {
        entry
            .attrs
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case(attr) && test(name, value))
    };
    match filter {
        LdapFilter::And(parts) => parts.iter().all(|f| matches(f, entry, plan)),
        LdapFilter::Or(parts) => parts.iter().any(|f| matches(f, entry, plan)),
        LdapFilter::Not(part) => !matches(part, entry, plan),
        LdapFilter::Present(attr) => any(attr, &|_, _| true),
        LdapFilter::Equality(attr, wanted) | LdapFilter::Approx(attr, wanted) => {
            any(attr, &|name, value| {
                if PHONE_ATTRS.contains(&name) {
                    same_number(value, wanted, plan)
                } else if name == "objectClass" {
                    // Parents of inetOrgPerson.
                    ["top", "person", "organizationalPerson", value]
                        .iter()
                        .any(|class| class.eq_ignore_ascii_case(wanted))
                } else {
                    fold(value.trim()) == fold(wanted.trim())
                }
            })
        }
        LdapFilter::Substring(attr, pattern) => any(attr, &|name, value| {
            if PHONE_ATTRS.contains(&name) {
                number_like(value, pattern, plan)
            } else {
                like(&fold(value), pattern, &fold)
            }
        }),
        LdapFilter::GreaterOrEqual(attr, wanted) => {
            any(attr, &|_, value| fold(value) >= fold(wanted))
        }
        LdapFilter::LessOrEqual(attr, wanted) => any(attr, &|_, value| fold(value) <= fold(wanted)),
        LdapFilter::Extensible(_) => false,
    }
}

/// The number without spaces and separators.
fn dialable(number: &str) -> String {
    number
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '*' | '#'))
        .collect()
}

/// Compares two numbers in different formats, such as 0171… and +49171….
fn same_number(a: &str, b: &str, plan: &DialPlan) -> bool {
    let (a, b) = (dialable(a), dialable(b));
    !b.is_empty()
        && (a == b
            || plan
                .normalize_incoming(&a)
                .is_some_and(|a| plan.normalize_incoming(&b) == Some(a)))
}

/// Compares a part of a number with its national and international format.
fn number_like(number: &str, pattern: &LdapSubstringFilter, plan: &DialPlan) -> bool {
    let number = dialable(number);
    if like(&number, pattern, &dialable) {
        return true;
    }
    let Some(e164) = plan.normalize_incoming(&number) else {
        return false;
    };
    // The start of a number can have a country code: 0049171… or +49171….
    let mut pattern = pattern.clone();
    if let Some(start) = &pattern.initial {
        let start = dialable(start);
        pattern.initial = Some(match start.strip_prefix("00") {
            Some(rest) => format!("+{rest}"),
            None => start,
        });
    }
    like(&e164, &pattern, &dialable)
}

/// LDAP substring match. `prepare` brings the parts of the pattern into the
/// form of `text`.
fn like(text: &str, pattern: &LdapSubstringFilter, prepare: &dyn Fn(&str) -> String) -> bool {
    let mut rest = text;
    if let Some(start) = &pattern.initial {
        match rest.strip_prefix(prepare(start).as_str()) {
            Some(after) => rest = after,
            None => return false,
        }
    }
    for part in &pattern.any {
        let part = prepare(part);
        match rest.find(&part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    pattern
        .final_
        .as_ref()
        .is_none_or(|end| rest.ends_with(prepare(end).as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> DialPlan {
        DialPlan {
            country_code: "49".into(),
            area_code: "89".into(),
            national_prefix: "0".into(),
            international_prefix: "00".into(),
            ..Default::default()
        }
    }

    fn found(filter: &str) -> bool {
        let entry = Entry {
            dn: format!("uid=1,{LDAP_BASE_DN}"),
            sort: Default::default(),
            attrs: vec![
                ("objectClass", "inetOrgPerson".into()),
                ("cn", "Jörg Müller".into()),
                ("sn", "Müller".into()),
                ("displayName", "Müller, Jörg".into()),
                ("mobile", "01711234567".into()),
            ],
        };
        let filter = ldap3_proto::parse_ldap_filter_str(filter).unwrap();
        matches(&filter, &entry, &plan())
    }

    #[test]
    fn filters_of_a_base() {
        // List, name search, caller lookup and the detail request.
        for hit in [
            "(objectClass=*)",
            "(objectclass=person)",
            "(|(cn=mull*)(sn=mull*))",
            "(|(cn=*)(sn=*))",
            "(sn=MÜLLER)",
            "(cn=*örg*ller)",
            "(|(telephoneNumber=01711234567)(mobile=01711234567)(homePhone=01711234567))",
            "(mobile=+491711234567)",
            "(mobile=00491711234567)",
            "(mobile=0171*)",
            "(mobile=0049171*)",
            "(mobile=*234567)",
            "(&(sn=Müller)(!(o=*)))",
        ] {
            assert!(found(hit), "{hit}");
        }
        for miss in [
            "(|(cn=me*)(sn=me*))",
            "(mobile=01711234568)",
            "(telephoneNumber=*)",
            "(cn=*ller*örg)",
            "(mobile=0172*)",
        ] {
            assert!(!found(miss), "{miss}");
        }
    }

    #[test]
    fn user_names_and_search_bases() {
        assert_eq!(bind_user("hs-029e74a599"), "hs-029e74a599");
        assert_eq!(bind_user("uid=hs-029e74a599,dc=talkops"), "hs-029e74a599");
        assert_eq!(normalize_dn("DC=TalkOps"), LDAP_BASE_DN);
        assert_eq!(normalize_dn("0"), "");
        assert_eq!(password("a", "029e74a599").len(), 32);
        assert_ne!(password("a", "029e74a599"), password("a", "029e74a598"));
        assert_ne!(password("a", "029e74a599"), password("b", "029e74a599"));
    }
}
