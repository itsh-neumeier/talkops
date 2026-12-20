//! Tests of the FreeSWITCH-facing endpoints (`/fs/xml`, `/fs/cdr`) against a
//! real database: directory, sofia.conf, dialplan routing and CDR ingestion.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const TENANT: &str = "00000000-0000-4000-8000-000000000001";

struct Fixture {
    admin: Client,
    ext20: Value,
    ext21: Value,
    number: Value,
}

/// Admin, extensions 20 (with CLIR off) and 21 (no devices), a LEONET line
/// +49891234567 routed to 20, area code 89 and default number set.
async fn fixture(router: &axum::Router) -> Fixture {
    let admin = setup_admin(router).await;
    let (_, ext20) = admin
        .post(
            "/api/v1/extensions",
            json!({"number": "200", "display_name": "Office ${x}"}),
        )
        .await;
    let (_, ext21) = admin
        .post(
            "/api/v1/extensions",
            json!({"number": "210", "display_name": "Lab"}),
        )
        .await;
    for (name, user) in [("Desk", "200-1"), ("DECT", "200-2")] {
        admin
            .post(
                &format!(
                    "/api/v1/extensions/{}/devices",
                    ext20["id"].as_str().unwrap()
                ),
                json!({"name": name, "kind": "desk", "sip_username": user}),
            )
            .await;
    }
    let (_, trunk) = admin
        .post(
            "/api/v1/trunks",
            json!({"name": "LEONET", "preset": "leonet"}),
        )
        .await;
    let (_, line) = admin.post(&format!("/api/v1/trunks/{}/lines", trunk["id"].as_str().unwrap()), json!({
        "e164": "+49891234567", "password": "leo-secret", "destination_extension_id": ext20["id"]
    })).await;
    let (_, mut s) = admin.get("/api/v1/settings").await;
    s["area_code"] = json!("89");
    s["default_number_id"] = line["number"]["id"].clone();
    admin.put("/api/v1/settings", s).await;
    Fixture {
        admin,
        ext20,
        ext21,
        number: line["number"].clone(),
    }
}

/// Dialplan actions; the blind-transfer marks of device legs (ADR 0045)
/// are left out, see [`raw_actions`] and `dialing_profiles_mark_transfers`.
fn actions(xml: &str) -> Vec<(String, String)> {
    raw_actions(xml)
        .into_iter()
        .map(|(app, data)| (app, without_xfer_marks(&data)))
        .collect()
}

fn raw_actions(xml: &str) -> Vec<(String, String)> {
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name("action"))
        .map(|n| {
            (
                n.attribute("application").unwrap().to_owned(),
                n.attribute("data").unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

const XFER_MARK: &str = "[api_on_answer_talkops_xfer=";

fn without_xfer_marks(data: &str) -> String {
    let mut out = data.to_owned();
    while let Some(start) = out.find(XFER_MARK) {
        let end = start + out[start..].find(']').unwrap() + 1;
        out.replace_range(start..end, "");
    }
    out
}

/// Bridge string ringing both devices of extension 20 plus its pickup group.
fn ring20(f: &Fixture) -> String {
    format!(
        "user/200-1@talkops.local,user/200-2@talkops.local,pickup/ext-{}",
        f.ext20["id"].as_str().unwrap().replace('-', "")
    )
}

fn has(actions: &[(String, String)], app: &str, data: &str) -> bool {
    actions.iter().any(|(a, d)| a == app && d == data)
}

/// The caller's SDP offer with audio and video.
const VIDEO_SDP: &str = "v=0\r\nm=audio 4000 RTP/AVP 0 8\r\nm=video 4002 RTP/AVP 96\r\n\
                         a=rtpmap:96 H264/90000\r\n";
/// The caller's SDP offer with audio only.
const AUDIO_SDP: &str = "v=0\r\nm=audio 4000 RTP/AVP 0 8\r\n";
const VIDEO_OFFER: [(&str, &str); 1] = [("variable_switch_r_sdp", VIDEO_SDP)];

async fn internal_call(router: &axum::Router, ext: &Value, dest: &str) -> Vec<(String, String)> {
    internal_call_with(router, ext, dest, &[]).await
}

/// An internal call with additional channel variables of the caller.
async fn internal_call_with(
    router: &axum::Router,
    ext: &Value,
    dest: &str,
    vars: &[(&str, &str)],
) -> Vec<(String, String)> {
    let ext_id = ext["id"].as_str().unwrap();
    let mut params = vec![
        ("section", "dialplan"),
        ("Caller-Context", "internal"),
        ("Caller-Destination-Number", dest),
        ("Caller-Caller-ID-Number", "200"),
        ("variable_talkops_tenant_id", TENANT),
        ("variable_talkops_extension_id", ext_id),
    ];
    params.extend_from_slice(vars);
    let (status, xml) = fs_post(router, "/fs/xml", &params).await;
    assert_eq!(status, StatusCode::OK);
    assert!(xml.contains("<context name=\"internal\">"), "{xml}");
    actions(&xml)
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn directory_and_sofia_conf(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let (_, creds) = f
        .admin
        .get(&format!(
            "/api/v1/extensions/{}/devices",
            f.ext20["id"].as_str().unwrap()
        ))
        .await;
    let device_id = creds[0]["id"].as_str().unwrap();
    let (_, creds) = f
        .admin
        .get(&format!("/api/v1/devices/{device_id}/credentials"))
        .await;

    let user = creds["sip_username"].as_str().unwrap();
    let (status, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "directory"),
            ("action", "sip_auth"),
            ("user", user),
            ("domain", "192.168.1.10"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let pw = doc
        .descendants()
        .find(|n| n.attribute("name") == Some("password"))
        .unwrap();
    assert_eq!(pw.attribute("value"), creds["sip_password"].as_str());
    assert!(
        xml.contains("value=\"Office x\""),
        "display name sanitized: {xml}"
    );

    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[("section", "directory"), ("user", "unknown")],
    )
    .await;
    assert!(xml.contains("not found"));
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "directory"),
            ("purpose", "gateways"),
            ("user", "200-1"),
        ],
    )
    .await;
    assert!(xml.contains("not found"));

    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[("section", "configuration"), ("key_value", "sofia.conf")],
    )
    .await;
    assert!(
        xml.contains("<profile name=\"internal\">") && xml.contains("<profile name=\"external\">")
    );
    assert!(xml.contains("value=\"leo49891234567\""));
    assert!(xml.contains("value=\"leo-secret\""));
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[("section", "configuration"), ("key_value", "acl.conf")],
    )
    .await;
    assert!(xml.contains("not found"));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn requires_basic_auth(db: PgPool) {
    let router = router(db);
    let res = raw(
        &router,
        axum::http::Request::post("/fs/xml")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(axum::body::Body::from("section=directory&user=200-1"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = raw(
        &router,
        axum::http::Request::post("/fs/cdr")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(axum::body::Body::from("cdr=x"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn internal_routing(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;

    // Extension to extension rings all devices.
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(has(&a, "set", "talkops_direction=internal"));
    // Extension without devices.
    let a = internal_call(&router, &f.ext20, "210").await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"));

    let gw = format!(
        "sofia/gateway/gw-{}",
        f.number["account_id"].as_str().unwrap().replace('-', "")
    );
    // National number via LEONET: national format, caller id without '+'.
    let a = internal_call(&router, &f.ext20, "030 123456").await;
    assert!(
        has(
            &a,
            "export",
            "nolocal:origination_callee_id_name=Ausgehender Anruf"
        ),
        "{a:?}"
    );
    assert!(has(&a, "bridge", &format!("{gw}/030123456")), "{a:?}");
    assert!(has(&a, "set", "effective_caller_id_number=49891234567"));
    assert!(has(&a, "set", "talkops_destination=+4930123456"));
    let (_, mut settings) = f.admin.get("/api/v1/settings").await;
    settings["default_language"] = json!("en");
    assert_eq!(
        f.admin.put("/api/v1/settings", settings.clone()).await.0,
        StatusCode::OK
    );
    let english = internal_call(&router, &f.ext20, "030123456").await;
    assert!(
        has(
            &english,
            "export",
            "nolocal:origination_callee_id_name=Outbound Call"
        ),
        "{english:?}"
    );
    settings["default_language"] = json!("de");
    assert_eq!(
        f.admin.put("/api/v1/settings", settings).await.0,
        StatusCode::OK
    );
    // Local number gets the area code.
    let a = internal_call(&router, &f.ext20, "555123").await;
    assert!(has(&a, "bridge", &format!("{gw}/089555123")), "{a:?}");
    // Emergency goes out unchanged via the default trunk.
    let a = internal_call(&router, &f.ext20, "112").await;
    assert!(has(&a, "bridge", &format!("{gw}/112")), "{a:?}");
    // Invalid input.
    let a = internal_call(&router, &f.ext20, "0").await;
    assert!(has(&a, "respond", "404 Not Found"));
    // Injection attempt in the dialed number is stripped to digits.
    let a = internal_call(&router, &f.ext20, "030${system(id)}123").await;
    assert!(a.iter().all(|(_, d)| !d.contains("system")), "{a:?}");

    // Feature codes: DND on/off. Toggles write no CDR.
    let a = internal_call(&router, &f.ext20, "*78").await;
    assert!(has(&a, "answer", ""), "{a:?}");
    assert!(
        !a.iter().any(|(_, d)| d.starts_with("talkops_direction")),
        "{a:?}"
    );
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "respond", "486 Busy Here"), "{a:?}");
    internal_call(&router, &f.ext20, "*79").await;
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");

    // Call forwarding to another extension (21 has no devices) and outside.
    internal_call(&router, &f.ext20, "*72210").await;
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    internal_call(&router, &f.ext20, "*72030123456").await;
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "bridge", &format!("{gw}/030123456")), "{a:?}");
    assert!(has(&a, "set", "talkops_forwarded_from=200"), "{a:?}");
    // Forwarding to itself is refused, *73 clears it.
    let a = internal_call(&router, &f.ext20, "*72200").await;
    assert!(has(&a, "respond", "484 Address Incomplete"), "{a:?}");
    internal_call(&router, &f.ext20, "*73").await;
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");

    // Directed pickup.
    let a = internal_call(&router, &f.ext21, "*8*200").await;
    let group = format!("ext-{}", f.ext20["id"].as_str().unwrap().replace('-', ""));
    assert!(has(&a, "pickup", &group), "{a:?}");
    let a = internal_call(&router, &f.ext21, "*8*99").await;
    assert!(has(&a, "respond", "404 Not Found"), "{a:?}");

    // CLIR is applied for normal calls but never for emergency calls.
    let mut e = f.ext20.clone();
    e["hide_caller_id"] = json!(true);
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/extensions/{}", e["id"].as_str().unwrap()),
            e.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let a = internal_call(&router, &f.ext20, "030123456").await;
    assert!(
        has(&a, "set", "effective_caller_id_number=anonymous"),
        "{a:?}"
    );
    assert!(has(&a, "set", "sip_h_Privacy=id"));
    assert!(has(
        &a,
        "set",
        "sip_h_P-Asserted-Identity=<sip:49891234567@sip.leovoice.online>"
    ));
    assert!(!has(&a, "set", "effective_caller_id_number=49891234567"));
    let a = internal_call(&router, &f.ext20, "112").await;
    assert!(!has(&a, "set", "sip_h_Privacy=id"));
    assert!(has(&a, "set", "effective_caller_id_number=49891234567"));
    // Per call: *31 / #31# before the number.
    let a = internal_call(&router, &f.ext21, "*31030123456").await;
    assert!(has(&a, "set", "sip_h_Privacy=id"), "{a:?}");
    assert!(has(&a, "set", "talkops_destination=+4930123456"));
    let a = internal_call(&router, &f.ext21, "#31#030123456").await;
    assert!(has(&a, "set", "effective_caller_id_number=anonymous"));
    let a = internal_call(&router, &f.ext21, "030123456").await;
    assert!(!has(&a, "set", "sip_h_Privacy=id"));

    // Unauthenticated internal call is refused.
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "dialplan"),
            ("Caller-Context", "internal"),
            ("Caller-Destination-Number", "200"),
        ],
    )
    .await;
    assert!(has(&actions(&xml), "respond", "403 Forbidden"));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn outbound_without_default_number_is_rejected(db: PgPool) {
    let router = router(db);
    let admin = setup_admin(&router).await;
    let (_, ext) = admin
        .post(
            "/api/v1/extensions",
            json!({"number": "200", "display_name": "A"}),
        )
        .await;
    let a = internal_call(&router, &ext, "030123456").await;
    assert!(has(&a, "respond", "503 Service Unavailable"), "{a:?}");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn inbound_routing(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let inbound = |dest: &'static str, extra: Vec<(&'static str, String)>| {
        let router = router.clone();
        async move {
            let mut form: Vec<(&str, String)> = vec![
                ("section", "dialplan".into()),
                ("Caller-Context", "public".into()),
                ("Caller-Destination-Number", dest.into()),
                ("Caller-Caller-ID-Number", "+4930999888".into()),
                ("Caller-Caller-ID-Name", "Müller ${x}".into()),
            ];
            form.extend(extra);
            let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (_, xml) = fs_post(&router, "/fs/xml", &form).await;
            actions(&xml)
        }
    };
    for dest in ["+49891234567", "0891234567", "49891234567"] {
        let a = inbound(dest, vec![]).await;
        assert!(has(&a, "bridge", &ring20(&f)), "{dest}: {a:?}");
        assert!(
            has(&a, "set", "effective_caller_id_number=030999888"),
            "{a:?}"
        );
        assert!(
            has(&a, "set", "effective_caller_id_name=Müller x (030999888)"),
            "{a:?}"
        );
        assert!(has(&a, "set", "talkops_direction=inbound"));
        assert!(has(&a, "set", "talkops_caller_name=Müller x"));
        // Phones get a codec choice, not just the trunk codec (AX86R: 488).
        assert!(
            has(
                &a,
                "export",
                "nolocal:absolute_codec_string=G722,PCMA,PCMU,OPUS"
            ),
            "{a:?}"
        );
    }
    // Per-number registration: RURI carries the username; the account identifies the number.
    let a = inbound(
        "leo49891234567",
        vec![(
            "variable_talkops_account_id",
            f.number["account_id"].as_str().unwrap().to_owned(),
        )],
    )
    .await;
    assert!(has(&a, "set", "talkops_direction=inbound"), "{a:?}");
    // Unknown number.
    let a = inbound("+4940111", vec![]).await;
    assert!(has(&a, "respond", "404 Not Found"));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn cdr_ingestion(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let ext_id = f.ext20["id"].as_str().unwrap();
    let xml = format!(
        r#"<?xml version="1.0"?><cdr><variables>
        <uuid>call-1</uuid><talkops_direction>outbound</talkops_direction>
        <talkops_tenant_id>{TENANT}</talkops_tenant_id><talkops_extension_id>{ext_id}</talkops_extension_id>
        <talkops_caller_number>200</talkops_caller_number><talkops_destination>%2B4930123456</talkops_destination>
        <start_epoch>1791150000</start_epoch><answer_epoch>1791150003</answer_epoch><end_epoch>1791150033</end_epoch>
        <duration>33</duration><billsec>30</billsec><hangup_cause>NORMAL_CLEARING</hangup_cause>
        </variables></cdr>"#
    );
    for _ in 0..2 {
        let (status, _) = fs_post(&router, "/fs/cdr", &[("cdr", &xml)]).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, calls) = f.admin.get("/api/v1/calls").await;
    assert_eq!(status, StatusCode::OK);
    let calls = calls.as_array().unwrap();
    assert_eq!(calls.len(), 1, "duplicate posts are ignored");
    assert_eq!(calls[0]["destination"], "+4930123456");
    assert_eq!(calls[0]["extension_id"], ext_id);

    // The called extension's owner sees internal calls too.
    let (_, bob) = f.admin.post("/api/v1/users", json!({"username": "bob", "display_name": "Bob", "role": "user", "password": "bob-password-1"})).await;
    let mut e21 = f.ext21.clone();
    e21["user_id"] = bob["id"].clone();
    f.admin
        .put(
            &format!("/api/v1/extensions/{}", e21["id"].as_str().unwrap()),
            e21.clone(),
        )
        .await;
    let internal = xml
        .replace("call-1", "call-2")
        .replace("<talkops_direction>outbound", "<talkops_direction>internal")
        .replace(
            "</talkops_extension_id>",
            &format!(
                "</talkops_extension_id><talkops_dest_extension_id>{}</talkops_dest_extension_id>",
                e21["id"].as_str().unwrap()
            ),
        );
    fs_post(&router, "/fs/cdr", &[("cdr", &internal)]).await;
    let bob_client = login(&router, "bob", "bob-password-1").await.unwrap();
    let (_, calls) = bob_client.get("/api/v1/calls").await;
    let calls = calls.as_array().unwrap();
    assert_eq!(
        calls.len(),
        1,
        "bob sees only the internal call to his extension"
    );
    assert_eq!(calls[0]["call_uuid"], "call-2");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn cdr_spool_import(db: PgPool) {
    let state = state(db);
    let router = talkops_api::app(state.clone(), None);
    let f = fixture(&router).await;

    // A malformed post is refused, so FreeSWITCH spools it instead of losing it.
    let (status, _) = fs_post(&router, "/fs/cdr", &[("cdr", "<cdr>")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let record = |uuid: &str| {
        format!(
            r#"<?xml version="1.0"?><cdr><variables>
            <uuid>{uuid}</uuid><talkops_direction>outbound</talkops_direction>
            <talkops_tenant_id>{TENANT}</talkops_tenant_id>
            <talkops_caller_number>200</talkops_caller_number><talkops_destination>%2B4930123456</talkops_destination>
            <start_epoch>1791150000</start_epoch><answer_epoch>1791150003</answer_epoch><end_epoch>1791152433</end_epoch>
            <duration>2433</duration><billsec>2430</billsec><hangup_cause>NORMAL_CLEARING</hangup_cause>
            </variables></cdr>"#
        )
    };
    // Already delivered by POST: the spooled copy is a duplicate.
    fs_post(&router, "/fs/cdr", &[("cdr", &record("spool-2"))]).await;

    let dir = std::env::temp_dir().join(format!("talkops-spool-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a_spool-1.cdr.xml"), record("spool-1")).unwrap();
    std::fs::write(dir.join("a_spool-2.cdr.xml"), record("spool-2")).unwrap();
    std::fs::write(
        dir.join("a_scanner.cdr.xml"),
        "<cdr><variables><uuid>x</uuid></variables></cdr>",
    )
    .unwrap();
    std::fs::write(dir.join("a_broken.cdr.xml"), "<cdr>").unwrap();
    std::fs::write(dir.join("notes.txt"), "not a record").unwrap();

    // Files that can still be in the middle of a write are left alone.
    let n = talkops_api::cdr_spool::import_dir(&state, &dir, std::time::Duration::from_secs(3600))
        .await
        .unwrap();
    assert_eq!(n, talkops_api::cdr_spool::Imported::default());

    let n = talkops_api::cdr_spool::import_dir(&state, &dir, std::time::Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(n.done, 3, "stored, duplicate and unrouted records are done");
    assert_eq!(n.rejected, 1);
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["notes.txt", "rejected"]);
    assert!(dir.join("rejected/a_broken.cdr.xml").exists());

    let (_, calls) = f.admin.get("/api/v1/calls").await;
    let mut uuids: Vec<&str> = calls
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["call_uuid"].as_str().unwrap())
        .collect();
    uuids.sort();
    assert_eq!(uuids, ["spool-1", "spool-2"]);
    let spooled = calls
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["call_uuid"] == "spool-1")
        .unwrap();
    assert_eq!(spooled["billsec"], 2430);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn voicemail_routing(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let socket = "127.0.0.1:8084 async full";
    let enable = |ext: String| {
        let admin = &f.admin;
        async move {
            let (status, b) = admin
                .put(
                    &format!("/api/v1/extensions/{ext}/voicemail"),
                    json!({"enabled": true, "pin": "1234"}),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{b}");
        }
    };

    // Without a box: unreachable and *97 are rejected as before.
    let a = internal_call(&router, &f.ext20, "210").await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"));
    let a = internal_call(&router, &f.ext20, "*97").await;
    assert!(has(&a, "respond", "404 Not Found"));

    // 21 has no devices: straight to voicemail.
    enable(id(&f.ext21)).await;
    let a = internal_call(&router, &f.ext20, "210").await;
    assert!(has(&a, "set", "talkops_app=vm_deposit"), "{a:?}");
    assert!(has(
        &a,
        "set",
        &format!("talkops_vm_extension_id={}", id(&f.ext21))
    ));
    assert!(has(&a, "socket", socket));

    // 20 rings first; unanswered calls continue to voicemail.
    enable(id(&f.ext20)).await;
    let a = internal_call(&router, &f.ext21, "200").await;
    let bridge = a.iter().position(|(app, _)| app == "bridge").unwrap();
    let sock = a.iter().position(|(app, _)| app == "socket").unwrap();
    assert!(bridge < sock, "{a:?}");
    assert!(!has(&a, "hangup", ""));

    // DND sends callers to voicemail instead of busy.
    internal_call(&router, &f.ext20, "*78").await;
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(!a.iter().any(|(app, _)| app == "bridge"), "{a:?}");
    assert!(has(&a, "set", "talkops_app=vm_deposit"));
    internal_call(&router, &f.ext20, "*79").await;

    // Mailbox access.
    let a = internal_call(&router, &f.ext20, "*97").await;
    assert!(has(&a, "set", "talkops_app=vm_check"), "{a:?}");
    assert!(has(
        &a,
        "set",
        &format!("talkops_vm_extension_id={}", id(&f.ext20))
    ));
    let a = internal_call(&router, &f.ext21, "*98").await;
    assert!(has(&a, "set", "talkops_app=vm_login"), "{a:?}");
    assert!(has(&a, "socket", socket));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn ring_group_routing(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let pickup20 = format!("pickup/ext-{}", id(&f.ext20).replace('-', ""));

    // Number space is shared with extensions.
    let (status, _) = f
        .admin
        .post(
            "/api/v1/ring-groups",
            json!({"number": "200", "name": "Clash", "members": [id(&f.ext20)]}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, g) = f
        .admin
        .post(
            "/api/v1/ring-groups",
            json!({"number": "500", "name": "Support", "caller_id_prefix": "Support: ",
                   "members": [id(&f.ext21), id(&f.ext20)]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{g}");
    let group_id = id(&g);
    let (status, _) = f
        .admin
        .post(
            "/api/v1/extensions",
            json!({"number": "500", "display_name": "Clash"}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Simultaneous: 21 has no devices and is skipped.
    let a = internal_call(&router, &f.ext21, "500").await;
    assert!(
        has(
            &a,
            "bridge",
            &format!("user/200-1@talkops.local,user/200-2@talkops.local,{pickup20}")
        ),
        "{a:?}"
    );
    assert!(has(&a, "set", "call_timeout=25"));
    assert!(
        has(&a, "set", "effective_caller_id_name=Support: Lab"),
        "{a:?}"
    );
    assert!(has(&a, "set", "talkops_destination=500"));
    assert!(has(&a, "hangup", ""));

    // Sequential with a fallback to the voicemail of 21.
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/extensions/{}/voicemail", id(&f.ext21)),
            json!({"enabled": true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, g) = f
        .admin
        .put(
            &format!("/api/v1/ring-groups/{group_id}"),
            json!({"number": "500", "name": "Support", "strategy": "sequential", "ring_timeout_secs": 15,
                   "caller_id_prefix": "Support: ",
                   "members": [id(&f.ext20), id(&f.ext21)],
                   "fallback_type": "voicemail", "fallback_id": id(&f.ext21)}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{g}");
    let a = internal_call(&router, &f.ext21, "500").await;
    assert!(
        has(
            &a,
            "bridge",
            &format!(
                "[leg_timeout=15]user/200-1@talkops.local,[leg_timeout=15]user/200-2@talkops.local,\
                 [leg_timeout=15]{pickup20}"
            )
        ),
        "{a:?}"
    );
    assert!(has(&a, "set", "talkops_app=vm_deposit"), "{a:?}");
    assert!(!has(&a, "hangup", ""));

    // Nobody available (20 on DND): straight to the fallback.
    internal_call(&router, &f.ext20, "*78").await;
    let a = internal_call(&router, &f.ext21, "500").await;
    assert!(!a.iter().any(|(app, _)| app == "bridge"), "{a:?}");
    assert!(has(&a, "set", "talkops_app=vm_deposit"));
    internal_call(&router, &f.ext20, "*79").await;

    // A phone number can point to the group.
    let mut n = f.number.clone();
    n["destination_type"] = json!("ring_group");
    n["destination_id"] = json!(group_id);
    let (status, body) = f
        .admin
        .put(&format!("/api/v1/numbers/{}", id(&f.number)), n)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "dialplan"),
            ("Caller-Context", "public"),
            ("Caller-Destination-Number", "+49891234567"),
            ("Caller-Caller-ID-Number", "+4930999888"),
            ("Caller-Caller-ID-Name", "Anna"),
        ],
    )
    .await;
    let a = actions(&xml);
    assert!(
        has(
            &a,
            "set",
            "effective_caller_id_name=Support: Anna (030999888)"
        ),
        "{a:?}"
    );
    assert!(has(&a, "set", "talkops_direction=inbound"));
    assert!(a.iter().any(|(app, _)| app == "bridge"));

    // Members of a deleted extension disappear; deleting the group works.
    let (status, _) = f
        .admin
        .call("DELETE", &format!("/api/v1/ring-groups/{group_id}"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn time_condition_routing(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let all_day: Value = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "24:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let (status, _) = f
        .admin
        .post(
            "/api/v1/time-conditions",
            json!({"name": "Bad", "schedule": {"mon": [["17:00", "08:00"]]},
                   "open_type": "none", "closed_type": "none"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, tc) = f
        .admin
        .post(
            "/api/v1/time-conditions",
            json!({"number": "600", "name": "Office hours", "schedule": all_day,
                   "open_type": "extension", "open_id": id(&f.ext20),
                   "closed_type": "none"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tc}");
    assert_eq!(tc["state"]["open"], true);
    let tc_id = id(&tc);

    // Open: rings extension 20.
    let a = internal_call(&router, &f.ext21, "600").await;
    assert!(has(&a, "set", "talkops_time_condition=open"), "{a:?}");
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");

    // *30<number> forces it closed (no closed destination: rejected) and back.
    let a = internal_call(&router, &f.ext21, "*30600").await;
    assert!(has(&a, "answer", ""), "{a:?}");
    let (_, tc) = f
        .admin
        .get(&format!("/api/v1/time-conditions/{tc_id}"))
        .await;
    assert_eq!(tc["override"], "closed");
    assert_eq!(tc["state"]["reason"], "override");
    let a = internal_call(&router, &f.ext21, "600").await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    internal_call(&router, &f.ext21, "*30600").await;
    let (_, tc) = f
        .admin
        .get(&format!("/api/v1/time-conditions/{tc_id}"))
        .await;
    assert_eq!(tc["override"], "auto");
    let a = internal_call(&router, &f.ext21, "*3099").await;
    assert!(has(&a, "respond", "404 Not Found"));

    // Operators may switch the override in the UI.
    let (status, tc) = f
        .admin
        .put(
            &format!("/api/v1/time-conditions/{tc_id}/override"),
            json!({"override": "closed"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tc["state"]["open"], false);

    // Holiday calendar.
    let (status, cal) = f.admin.get("/api/v1/holidays?region=DE-BY&year=2026").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cal["holidays"].as_array().unwrap().len(), 12);
    assert_eq!(cal["regions"].as_array().unwrap().len(), 17);
    let (status, _) = f.admin.get("/api/v1/holidays?region=XX").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn ivr_routing_and_transfers(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();

    let ext = |e: &Value| {
        json!({"type": "transfer", "id": "one",
        "destination_type": "extension", "destination_id": id(e)})
    };
    let (status, _) = f
        .admin
        .post(
            "/api/v1/attendants",
            json!({"name": "Bad", "flow": {"type": "menu", "id": "start", "clip_id": null,
                   "options": [{"digit": "12", "next": ext(&f.ext20)}]}}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, menu) = f
        .admin
        .post(
            "/api/v1/attendants",
            json!({"number": "700", "name": "Main", "flow": {
            "type": "menu", "id": "start", "clip_id": null,
            "options": [
                {"digit": "1", "next": ext(&f.ext20)},
                {"digit": "2", "next": {"type": "ring", "id": "ring",
                    "extensions": [id(&f.ext20)], "ring_secs": 15,
                    "next": {"type": "goto", "id": "back", "target": "start"}}},
                {"digit": "3", "next": {"type": "ring", "id": "ring-last",
                    "extensions": [id(&f.ext20)], "strategy": "sequential"}}
            ]}}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{menu}");
    let (status, list) = f.admin.get("/api/v1/attendants").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list[0]["flow"]["options"][1]["next"]["ring_secs"], 15);

    // Calling the menu hands the call to TalkOps.
    let a = internal_call(&router, &f.ext21, "700").await;
    assert!(has(&a, "set", "talkops_app=ivr"), "{a:?}");
    assert!(has(&a, "set", &format!("talkops_ivr_id={}", id(&menu))));
    assert!(has(&a, "socket", "127.0.0.1:8084 async full"));

    // Choices come back through the transfer context.
    let transfer = |dest: String, tenant: bool| {
        let router = router.clone();
        async move {
            let mut form = vec![
                ("section", "dialplan".to_owned()),
                ("Caller-Context", "talkops".to_owned()),
                ("Caller-Destination-Number", dest),
                ("variable_talkops_caller_name", "Anna".to_owned()),
            ];
            if tenant {
                form.push((
                    "variable_talkops_tenant_id",
                    "00000000-0000-4000-8000-000000000001".to_owned(),
                ));
            }
            let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (_, xml) = fs_post(&router, "/fs/xml", &form).await;
            actions(&xml)
        }
    };
    let a = transfer(format!("dest:extension:{}", id(&f.ext20)), true).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    let a = transfer("dial:200".into(), true).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    let a = transfer("**200".into(), true).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    for dest in ["**999", "**", "**1", "**+200", "**123456789"] {
        let a = transfer(dest.into(), true).await;
        assert!(has(&a, "respond", "404 Not Found"), "{dest}: {a:?}");
        assert!(!a.iter().any(|(app, _)| app == "bridge"), "{a:?}");
    }
    let a = transfer("dest:bogus:x".into(), true).await;
    assert!(has(&a, "respond", "404 Not Found"));
    let a = transfer("dial:200".into(), false).await;
    assert!(has(&a, "respond", "403 Forbidden"));

    // "Ring phones" steps ring through the dialplan and come back to the
    // attendant at the following step, or hang up after the last one.
    let a = transfer(format!("attendant:{}:ring", id(&menu)), true).await;
    assert!(has(&a, "set", "call_timeout=15"), "{a:?}");
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(has(&a, "set", "talkops_attendant_step=back"), "{a:?}");
    assert!(has(&a, "socket", "127.0.0.1:8084 async full"));
    let a = transfer(format!("attendant:{}:ring-last", id(&menu)), true).await;
    assert!(
        a.iter()
            .any(|(app, d)| app == "bridge" && d.contains("leg_timeout=30")),
        "{a:?}"
    );
    assert_eq!(a.last().unwrap().0, "hangup");
    let a = transfer(format!("attendant:{}:start", id(&menu)), true).await;
    assert!(has(&a, "respond", "404 Not Found"), "not a ring step");
    // Entering an attendant clears a step left from another one.
    let a = internal_call(&router, &f.ext21, "700").await;
    assert!(
        a.iter()
            .any(|(app, d)| app == "set" && d == "talkops_attendant_step="),
        "{a:?}"
    );
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn parking_and_blind_transfers(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let tenant = "00000000-0000-4000-8000-000000000001";

    // Calls carry the tenant to bridged legs and route transfers privately.
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(
        has(&a, "export", &format!("talkops_tenant_id={tenant}")),
        "{a:?}"
    );
    assert!(has(&a, "export", "force_transfer_context=talkops"));

    // Park slots *51 … *59 (also dialed by BLF keys as park+*5N).
    for dest in ["*51", "park+*59"] {
        let a = internal_call(&router, &f.ext21, dest).await;
        let slot = dest.trim_start_matches("park+");
        assert!(has(&a, "valet_park", &format!("talkops {slot}")), "{a:?}");
    }
    let a = internal_call(&router, &f.ext21, "*50").await;
    assert!(!a.iter().any(|(app, _)| app == "valet_park"), "{a:?}");

    // A phone blind-transfers a caller: internal number, park slot, external.
    let transfer = |dest: &'static str| {
        let router = router.clone();
        async move {
            let (_, xml) = fs_post(
                &router,
                "/fs/xml",
                &[
                    ("section", "dialplan"),
                    ("Caller-Context", "talkops"),
                    ("Caller-Destination-Number", dest),
                    ("variable_talkops_tenant_id", tenant),
                ],
            )
            .await;
            actions(&xml)
        }
    };
    assert!(has(&transfer("200").await, "bridge", &ring20(&f)));
    assert!(has(&transfer("*52").await, "valet_park", "talkops *52"));
    let gw = format!(
        "sofia/gateway/gw-{}",
        f.number["account_id"].as_str().unwrap().replace('-', "")
    );
    let a = transfer("030123456").await;
    assert!(has(&a, "bridge", &format!("{gw}/030123456")), "{a:?}");
    assert!(has(&transfer("0").await, "respond", "404 Not Found"));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn queue_routing_and_callcenter_conf(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let (status, _) = f
        .admin
        .post(
            "/api/v1/queues",
            json!({"name": "Bad", "strategy": "fastest", "members": [id(&f.ext20)]}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, q) = f
        .admin
        .post(
            "/api/v1/queues",
            json!({"number": "800", "name": "Support", "strategy": "ring-all",
                   "members": [id(&f.ext20), id(&f.ext21)],
                   "timeout_type": "extension", "timeout_id": id(&f.ext21)}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{q}");
    let cc_name = format!("q-{}", id(&q).replace('-', ""));

    let a = internal_call(&router, &f.ext21, "800").await;
    assert!(has(&a, "callcenter", &cc_name), "{a:?}");
    assert!(has(&a, "answer", ""));
    // Unanswered: overflow to extension 21 (no devices: rejected → hangup).
    assert!(has(&a, "hangup", ""), "{a:?}");

    // mod_callcenter fetches its configuration from TalkOps.
    let (status, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "configuration"),
            ("key_value", "callcenter.conf"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let queue = doc.descendants().find(|n| n.has_tag_name("queue")).unwrap();
    assert_eq!(queue.attribute("name"), Some(cc_name.as_str()));
    let agents: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("agent"))
        .collect();
    assert_eq!(agents.len(), 2);
    let agent20 = format!("a-{}", id(&f.ext20).replace('-', ""));
    let a20 = agents
        .iter()
        .find(|a| a.attribute("name") == Some(agent20.as_str()))
        .unwrap();
    assert_eq!(a20.attribute("status"), Some("Available"));
    assert_eq!(
        a20.attribute("contact"),
        Some("[leg_timeout=20]user/200-1@talkops.local,[leg_timeout=20]user/200-2@talkops.local")
    );
    // 21 has no devices and is on break.
    assert!(
        agents
            .iter()
            .any(|a| a.attribute("status") == Some("On Break"))
    );
    assert_eq!(
        doc.descendants().filter(|n| n.has_tag_name("tier")).count(),
        2
    );

    // Disabled queues send callers straight to the overflow.
    let mut input = q.clone();
    input["enabled"] = json!(false);
    let (status, _) = f
        .admin
        .put(&format!("/api/v1/queues/{}", id(&q)), input)
        .await;
    assert_eq!(status, StatusCode::OK);
    let a = internal_call(&router, &f.ext21, "800").await;
    assert!(!a.iter().any(|(app, _)| app == "callcenter"), "{a:?}");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn queue_hours_greeting_music_and_voicemail(db: PgPool) {
    let state = state(db.clone());
    let sounds = state.media.sounds.clone();
    let router = talkops_api::app(state, None);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let tenant = talkops_core::tenant::TenantId::DEFAULT;
    let clip = |n: u128| {
        let db = db.clone();
        let sounds = sounds.clone();
        async move {
            let id = uuid::Uuid::from_u128(n);
            write_wav(&sounds.join(talkops_core::audio::clip_file(tenant, id)), 1);
            talkops_core::audio::create_file(&db, tenant, None, id, "upload", 1000)
                .await
                .unwrap();
            id
        }
    };
    let (greeting, music) = (clip(1).await, clip(2).await);
    let (status, hours) = f
        .admin
        .post(
            "/api/v1/time-conditions",
            json!({"name": "Hours", "override": "closed",
                   "open_type": "none", "closed_type": "none"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hours}");
    let (status, q) = f
        .admin
        .post(
            "/api/v1/queues",
            json!({"number": "810", "name": "Sales", "members": [id(&f.ext20)],
                   "greeting_clip_id": greeting, "moh_clip_id": music, "max_callers": 3,
                   "time_condition_id": id(&hours),
                   "closed_type": "extension", "closed_id": id(&f.ext20),
                   "voicemail_recipients": [id(&f.ext20), id(&f.ext21)]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{q}");
    assert_eq!(q["max_callers"], 3);
    assert_eq!(q["voicemail_recipients"].as_array().unwrap().len(), 2);
    assert!(q.get("tenant_id").is_none());

    // Closed: straight to the after-hours destination.
    let a = internal_call(&router, &f.ext21, "810").await;
    assert!(has(&a, "set", "talkops_queue_closed=true"), "{a:?}");
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "callcenter"));

    // Open: greeting, queue, then a message for the recipients.
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/time-conditions/{}/override", id(&hours)),
            json!({"override": "open"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let a = internal_call(&router, &f.ext21, "810").await;
    let play = a
        .iter()
        .position(|(app, d)| app == "playback" && d.ends_with(&format!("{greeting}.wav")));
    let cc = a.iter().position(|(app, _)| app == "callcenter");
    assert!(play.is_some() && play < cc, "{a:?}");
    assert!(has(&a, "set", "talkops_app=queue_vm"), "{a:?}");
    assert!(a.last().is_some_and(|(app, _)| app == "socket"), "{a:?}");

    // Its own music on hold.
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "configuration"),
            ("key_value", "callcenter.conf"),
        ],
    )
    .await;
    assert!(xml.contains(&format!("{music}.wav")), "{xml}");

    // Validation: unknown clip, a queue overflowing into itself.
    let mut bad = q.clone();
    bad["moh_clip_id"] = json!(uuid::Uuid::new_v4());
    let (status, _) = f
        .admin
        .put(&format!("/api/v1/queues/{}", id(&q)), bad)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let mut bad = q.clone();
    bad["overflow_type"] = json!("queue");
    bad["overflow_id"] = q["id"].clone();
    let (status, _) = f
        .admin
        .put(&format!("/api/v1/queues/{}", id(&q)), bad)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

fn write_wav(path: &std::path::Path, secs: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for _ in 0..secs * 8000 * 2 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn call_recording(db: PgPool) {
    let state = state(db.clone());
    let dir = state.media.recordings.clone();
    let router = talkops_api::app(state, None);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();

    // Nothing is recorded by default.
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(
        !a.iter().any(|(_, d)| d.contains("record_session")),
        "{a:?}"
    );

    let (_, mut s) = f.admin.get("/api/v1/settings").await;
    s["record_internal"] = json!(true);
    s["transcription_enabled"] = json!(true);
    s["recording_retention_days"] = json!(30);
    let (status, s) = f.admin.put("/api/v1/settings", s).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let a = internal_call(&router, &f.ext21, "200").await;
    let rec = a
        .iter()
        .position(|(app, d)| app == "set" && d.starts_with("execute_on_answer=record_session "))
        .expect("recorded on answer");
    let bridge = a.iter().position(|(app, _)| app == "bridge").unwrap();
    assert!(rec < bridge, "{a:?}");
    assert!(has(&a, "set", "RECORD_STEREO=true"));
    let file = a
        .iter()
        .find_map(|(app, d)| {
            (app == "set")
                .then(|| d.strip_prefix("talkops_recording="))
                .flatten()
        })
        .unwrap()
        .to_owned();
    assert!(
        file.starts_with(TENANT) && file.ends_with("/${uuid}.wav"),
        "{file}"
    );
    assert_eq!(
        a[rec].1,
        format!(
            "execute_on_answer=record_session {}",
            dir.join(&file).display()
        )
    );
    // Unanswered calls go on to voicemail without recording it.
    assert_eq!(a[bridge + 1].0, "stop_record_session", "{a:?}");

    // An extension that is never recorded wins over the tenant setting.
    let mut e20 = f.ext20.clone();
    e20["record_calls"] = json!("never");
    let (status, _) = f
        .admin
        .put(&format!("/api/v1/extensions/{}", id(&e20)), e20.clone())
        .await;
    assert_eq!(status, StatusCode::OK);
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(
        !a.iter().any(|(_, d)| d.contains("record_session")),
        "{a:?}"
    );

    // FreeSWITCH wrote the file; the CDR registers it.
    let file = file.replace("${uuid}", "call-rec");
    write_wav(&dir.join(&file), 3);
    let xml = format!(
        r#"<?xml version="1.0"?><cdr><variables>
        <uuid>call-rec</uuid><talkops_direction>internal</talkops_direction>
        <talkops_tenant_id>{TENANT}</talkops_tenant_id><talkops_extension_id>{}</talkops_extension_id>
        <talkops_dest_extension_id>{}</talkops_dest_extension_id>
        <talkops_caller_number>210</talkops_caller_number><talkops_destination>200</talkops_destination>
        <talkops_recording>{}</talkops_recording>
        <start_epoch>1791150000</start_epoch><answer_epoch>1791150003</answer_epoch><end_epoch>1791150033</end_epoch>
        <duration>33</duration><billsec>30</billsec><hangup_cause>NORMAL_CLEARING</hangup_cause>
        </variables></cdr>"#,
        id(&f.ext21),
        id(&f.ext20),
        file.replace('/', "%2F")
    );
    let (status, _) = fs_post(&router, "/fs/cdr", &[("cdr", &xml)]).await;
    assert_eq!(status, StatusCode::OK);
    let (_, calls) = f.admin.get("/api/v1/calls").await;
    let rec_id = calls[0]["recording_id"]
        .as_str()
        .expect("linked")
        .to_owned();
    let (status, r) = f.admin.get(&format!("/api/v1/recordings/{rec_id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(r["duration_secs"], 3);
    assert_eq!(r["transcript_status"], "pending");
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'transcribe'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
    // A path outside the volume is ignored.
    let evil = xml
        .replace("call-rec", "call-evil")
        .replace(&file.replace('/', "%2F"), "..%2F..%2Fetc%2Fpasswd.wav");
    fs_post(&router, "/fs/cdr", &[("cdr", &evil)]).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM recordings")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 1);

    // Access: the owner of an involved extension, admins; nobody else.
    for (name, ext) in [("bob", Some(&f.ext21)), ("carol", None)] {
        let (_, u) = f.admin.post("/api/v1/users", json!({"username": name, "display_name": name, "role": "operator", "password": "a-long-password-1"})).await;
        if let Some(ext) = ext {
            let mut e = ext.clone();
            e["user_id"] = u["id"].clone();
            f.admin
                .put(&format!("/api/v1/extensions/{}", id(&e)), e)
                .await;
        }
    }
    let bob = login(&router, "bob", "a-long-password-1").await.unwrap();
    let carol = login(&router, "carol", "a-long-password-1").await.unwrap();
    let audio = format!("/api/v1/recordings/{rec_id}/audio");
    let res = raw(
        &router,
        axum::http::Request::get(&audio)
            .header(axum::http::header::COOKIE, &bob.cookie)
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[axum::http::header::CONTENT_TYPE], "audio/wav");
    assert_eq!(carol.get(&audio).await.0, StatusCode::NOT_FOUND);
    assert_eq!(f.admin.get(&audio).await.0, StatusCode::OK);
    let (_, log) = f.admin.get("/api/v1/audit").await;
    assert!(
        log.as_array()
            .unwrap()
            .iter()
            .any(|e| e["action"] == "listen" && e["entity_type"] == "recording"),
        "{log}"
    );

    // Transcript and search.
    let transcript = format!("/api/v1/recordings/{rec_id}/transcript");
    assert_eq!(bob.get(&transcript).await.0, StatusCode::NOT_FOUND);
    use talkops_core::recordings::{self, Segment, Source};
    let seg = |speaker: &str, text: &str| Segment {
        start: 0.0,
        end: 1.0,
        speaker: speaker.into(),
        text: text.into(),
        language: None,
    };
    recordings::save_transcript(
        &db,
        talkops_core::tenant::TenantId::DEFAULT,
        Source::Recording(rec_id.parse().unwrap()),
        "de",
        &[
            seg("caller", " Hallo, wegen der Rechnung 4711."),
            seg("called", " Die Rechnung ist bezahlt."),
        ],
        Default::default(),
    )
    .await
    .unwrap();
    let (status, t) = bob.get(&transcript).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        t["text"],
        "Hallo, wegen der Rechnung 4711. Die Rechnung ist bezahlt."
    );
    assert_eq!(t["segments"][1]["speaker"], "called");
    let (_, r) = bob.get(&format!("/api/v1/recordings/{rec_id}")).await;
    assert_eq!(r["transcript_status"], "done");
    let (_, hits) = bob.get("/api/v1/search?q=rechnung%204711").await;
    assert_eq!(hits.as_array().unwrap().len(), 1, "{hits}");
    assert_eq!(hits[0]["recording_id"], rec_id.as_str());
    assert!(hits[0]["snippet"].as_str().unwrap().contains("[Rechnung]"));
    let (_, hits) = carol.get("/api/v1/search?q=rechnung").await;
    assert!(hits.as_array().unwrap().is_empty());
    let (_, hits) = f.admin.get("/api/v1/search?q=bezahlt%20-rechnung").await;
    assert!(hits.as_array().unwrap().is_empty());

    // Retention removes old recordings with file and transcript.
    sqlx::query("UPDATE recordings SET created_at = now() - interval '31 days'")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(talkops_api::retention::purge(&db, &dir).await.unwrap(), 1);
    assert!(!dir.join(&file).exists());
    let (status, _) = f.admin.get(&format!("/api/v1/recordings/{rec_id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, calls) = f.admin.get("/api/v1/calls").await;
    assert!(calls[0]["recording_id"].is_null());

    // Only admins delete.
    assert_eq!(
        bob.call("DELETE", &format!("/api/v1/recordings/{rec_id}"), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn hold_music_selection(db: PgPool) {
    let state = state(db.clone());
    let sounds = state.media.sounds.clone();
    let router = talkops_api::app(state, None);
    let f = fixture(&router).await;
    let hold = |a: &[(String, String)]| {
        a.iter()
            .find_map(|(app, d)| {
                (app == "export")
                    .then(|| d.strip_prefix("hold_music="))
                    .flatten()
            })
            .map(str::to_owned)
    };
    // Default: all built-in pieces shuffled.
    let a = internal_call(&router, &f.ext21, "200").await;
    assert_eq!(hold(&a).as_deref(), Some("local_stream://default"));

    // The list of built-in pieces; a chosen piece once FreeSWITCH copied it.
    let (_, music) = f.admin.get("/api/v1/audio/music").await;
    assert_eq!(music.as_array().unwrap().len(), 4);
    assert_eq!(music[0]["available"], false);
    let track = "ponce-preludio-in-e-major";
    write_wav(&sounds.join(format!("music/{track}.wav")), 1);
    let (status, _) = f.admin.get(&format!("/api/v1/audio/music/{track}")).await;
    assert_eq!(status, StatusCode::OK);
    let (_, mut s) = f.admin.get("/api/v1/settings").await;
    s["hold_music"] = json!(track);
    let (status, _) = f.admin.put("/api/v1/settings", s.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let a = internal_call(&router, &f.ext21, "200").await;
    let path = sounds.join(format!("music/{track}.wav"));
    assert_eq!(hold(&a).as_deref(), path.to_str());

    // An own clip wins; unknown pieces and clips are rejected.
    let tenant = talkops_core::tenant::TenantId::DEFAULT;
    let clip = uuid::Uuid::from_u128(7);
    write_wav(
        &sounds.join(talkops_core::audio::clip_file(tenant, clip)),
        1,
    );
    talkops_core::audio::create_file(&db, tenant, None, clip, "upload", 1000)
        .await
        .unwrap();
    s["hold_music_clip_id"] = json!(clip);
    assert_eq!(
        f.admin.put("/api/v1/settings", s.clone()).await.0,
        StatusCode::OK
    );
    let a = internal_call(&router, &f.ext21, "200").await;
    let clip_path = sounds.join(talkops_core::audio::clip_file(tenant, clip));
    assert_eq!(hold(&a).as_deref(), clip_path.to_str());
    let mut bad = s.clone();
    bad["hold_music"] = json!("../../etc/passwd");
    assert_eq!(
        f.admin.put("/api/v1/settings", bad).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut bad = s;
    bad["hold_music_clip_id"] = json!(uuid::Uuid::from_u128(8));
    assert_ne!(f.admin.put("/api/v1/settings", bad).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn conference_legs_offer_real_codecs(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let ext_id = f.ext21["id"].as_str().unwrap();
    let (status, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "dialplan"),
            ("Caller-Context", "internal"),
            ("Caller-Destination-Number", "200"),
            ("Caller-Caller-ID-Number", "210"),
            ("variable_talkops_tenant_id", TENANT),
            ("variable_talkops_extension_id", ext_id),
            ("variable_talkops_conference", "talkops-abc"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let a = actions(&xml);
    assert!(
        has(
            &a,
            "export",
            "nolocal:absolute_codec_string=OPUS,G722,PCMA,PCMU"
        ),
        "{a:?}"
    );
    assert!(has(&a, "bridge", &ring20(&f)));
    // Normal calls do not export the list to the other leg.
    let a = internal_call(&router, &f.ext21, "200").await;
    assert!(
        !a.iter()
            .any(|(_, d)| d.starts_with("nolocal:absolute_codec_string"))
    );
}

/// A stand-in for PhoneBlock's `/num/{phone}` answering with fixed votes.
async fn fake_phoneblock() -> String {
    use axum::extract::Path;
    use axum::http::HeaderMap;
    async fn num(Path(phone): Path<String>, headers: HeaderMap) -> axum::response::Response {
        use axum::response::IntoResponse;
        if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer pbt_test") {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let votes = match phone.as_str() {
            "+4930555000" => 12,
            "+4930555001" => 2,
            _ => 0,
        };
        axum::Json(
            json!({"phone": phone, "votes": votes, "rating": "E_ADVERTISING",
                          "blackListed": false, "whiteListed": false}),
        )
        .into_response()
    }
    let app = axum::Router::new().route("/num/{phone}", axum::routing::get(num));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn call_blocking(db: PgPool) {
    let base = fake_phoneblock().await;
    let spam = talkops_api::spam::SpamCheck::with_base_url(
        talkops_core::crypto::SecretBox::from_hex(KEY).unwrap(),
        &base,
    );
    let router = talkops_api::app(state(db).with_spam(spam), None);
    let f = fixture(&router).await;
    let call = |caller: &'static str| {
        let router = router.clone();
        async move {
            let (_, xml) = fs_post(
                &router,
                "/fs/xml",
                &[
                    ("section", "dialplan"),
                    ("Caller-Context", "public"),
                    ("Caller-Destination-Number", "+49891234567"),
                    ("Caller-Caller-ID-Number", caller),
                ],
            )
            .await;
            actions(&xml)
        }
    };
    let blocked = |a: &[(String, String)]| has(a, "respond", "603 Decline");

    // Nothing configured: everyone rings.
    assert!(!blocked(&call("+4930555000").await));
    assert!(!blocked(&call("anonymous").await));

    // Own list: number and prefix.
    for (pattern, status) in [
        ("+49 30 999 888", StatusCode::CREATED),
        ("+49900*", StatusCode::CREATED),
        ("0900123", StatusCode::UNPROCESSABLE_ENTITY),
        ("+4930999888", StatusCode::CONFLICT),
    ] {
        let (s, body) = f
            .admin
            .post(
                "/api/v1/call-blocks",
                json!({"pattern": pattern, "label": "Werbung"}),
            )
            .await;
        assert_eq!(s, status, "{pattern}: {body}");
    }
    let a = call("+4930999888").await;
    assert!(blocked(&a), "{a:?}");
    assert!(has(&a, "set", "talkops_blocked=list:+4930999888"));
    assert!(has(&a, "set", "talkops_direction=inbound"));
    assert!(blocked(&call("+499001234567").await));
    assert!(!blocked(&call("+4930999889").await));

    // Anonymous callers.
    let (s, body) = f
        .admin
        .put(
            "/api/v1/call-blocks/settings",
            json!({"block_anonymous": true, "phoneblock_enabled": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(blocked(&call("anonymous").await));

    // PhoneBlock needs a token; the token is never returned.
    let (s, _) = f
        .admin
        .put(
            "/api/v1/call-blocks/settings",
            json!({"block_anonymous": true, "phoneblock_enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, body) = f
        .admin
        .put(
            "/api/v1/call-blocks/settings",
            json!({"block_anonymous": true, "phoneblock_enabled": true,
                   "phoneblock_token": "pbt_test", "phoneblock_min_votes": 4}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["phoneblock_token_set"], true);
    assert!(body.get("phoneblock_token").is_none());
    let a = call("+4930555000").await;
    assert!(has(&a, "set", "talkops_blocked=phoneblock:12"), "{a:?}");
    assert!(!blocked(&call("+4930555001").await)); // 2 < 4 votes
    assert!(!blocked(&call("+4930123123").await));

    let (_, r) = f
        .admin
        .post("/api/v1/call-blocks/test", json!({"number": "+4930555000"}))
        .await;
    assert_eq!(r, json!({"blocked": true, "reason": "phoneblock:12"}));

    // Local exceptions beat exact rules, prefix rules and cached PhoneBlock
    // results. They apply to the next lookup without a reload or cache expiry.
    for number in ["+4930999888", "+499001234567", "+4930555000"] {
        assert!(blocked(&call(number).await));
        let (status, entry) = f
            .admin
            .post("/api/v1/call-allowlist", json!({"number": number}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{entry}");
        let actions = call(number).await;
        assert!(!blocked(&actions), "{number}: {actions:?}");
        assert!(has(&actions, "set", "talkops_destination=+49891234567"));
        let (_, test) = f
            .admin
            .post("/api/v1/call-blocks/test", json!({"number": number}))
            .await;
        assert_eq!(test, json!({"blocked": false, "reason": null}));
        assert!(blocked(&call("anonymous").await));
        assert!(
            blocked(&call("+499001234568").await),
            "a neighboring number still matches the prefix"
        );
        let status = f
            .admin
            .call(
                "DELETE",
                &format!("/api/v1/call-allowlist/{}", entry["id"].as_str().unwrap()),
                None,
            )
            .await
            .0;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(blocked(&call(number).await));
    }

    // A wrong token or an unreachable PhoneBlock never blocks.
    f.admin
        .put(
            "/api/v1/call-blocks/settings",
            json!({"block_anonymous": false, "phoneblock_enabled": true,
                   "phoneblock_token": "pbt_wrong", "phoneblock_min_votes": 4}),
        )
        .await;
    assert!(!blocked(&call("+4930555001").await));

    let (_, list) = f.admin.get("/api/v1/call-blocks").await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let first = list[0]["id"].as_str().unwrap();
    let (s, _) = f
        .admin
        .call("DELETE", &format!("/api/v1/call-blocks/{first}"), None)
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn video_only_where_enabled(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let codecs = |a: &[(String, String)]| {
        a.iter()
            .filter(|(app, d)| {
                (app == "set" || app == "export")
                    && (d.starts_with("absolute_codec_string=")
                        || d.starts_with("nolocal:absolute_codec_string="))
            })
            .map(|(app, d)| format!("{app} {d}"))
            .collect::<Vec<_>>()
    };
    let bridge = |a: &[(String, String)]| {
        a.iter()
            .find(|(app, _)| app == "bridge")
            .map(|(_, d)| d.clone())
            .unwrap_or_default()
    };
    let audio = "export absolute_codec_string=OPUS,G722,PCMA,PCMU".to_owned();
    // The caller's leg accepts video; the called legs get audio by default.
    let video_call = [
        "set absolute_codec_string=OPUS,G722,PCMA,PCMU,H264,VP8".to_owned(),
        "export nolocal:absolute_codec_string=OPUS,G722,PCMA,PCMU".to_owned(),
    ];
    let video_leg = |list: &str, user: &str| {
        format!("[^^;absolute_codec_string={list}]user/{user}@talkops.local")
    };
    let internal_video = "OPUS,G722,PCMA,PCMU,H264,VP8";
    let set_video = |e: &Value, on: bool| {
        let mut e = e.clone();
        e["video_enabled"] = json!(on);
        let admin = &f.admin;
        async move {
            let (s, body) = admin
                .put(&format!("/api/v1/extensions/{}", id(&e)), e.clone())
                .await;
            assert_eq!(s, StatusCode::OK, "{body}");
            assert_eq!(body["video_enabled"], on);
            e
        }
    };

    // The SIP profile offers no video: calls without a codec list from the
    // dialplan (queues, ESL) are audio-only. Trunk calls are negotiated
    // late, so the dialplan decides about video.
    let (_, conf) = fs_post(
        &router,
        "/fs/xml",
        &[("section", "configuration"), ("key_value", "sofia.conf")],
    )
    .await;
    assert!(!conf.contains("H264"), "{conf}");
    assert_eq!(conf.matches("inbound-late-negotiation").count(), 2);

    // Default: internal calls are audio-only, trunk calls too.
    assert_eq!(
        codecs(&internal_call(&router, &f.ext21, "200").await),
        std::slice::from_ref(&audio)
    );
    assert_eq!(
        codecs(&internal_call(&router, &f.ext21, "030123456").await),
        ["set absolute_codec_string=G722,PCMA,PCMU"]
    );

    let ext20 = set_video(&f.ext20, true).await;
    let ext21 = set_video(&f.ext21, true).await;
    // Both sides allow video, but the caller offers none: audio only.
    assert_eq!(
        codecs(&internal_call(&router, &ext21, "200").await),
        std::slice::from_ref(&audio)
    );
    // The caller offers video: its leg accepts it, each device of the
    // called extension gets it.
    let a = internal_call_with(&router, &ext21, "200", &VIDEO_OFFER).await;
    assert_eq!(codecs(&a), video_call);
    assert!(
        bridge(&a).starts_with(&format!(
            "{{local_var_clobber=true}}{},{}",
            video_leg(internal_video, "200-1"),
            video_leg(internal_video, "200-2")
        )),
        "{a:?}"
    );
    // A Wi-Fi handset with a codec profile stays audio-only as a caller.
    let a = internal_call_with(
        &router,
        &ext21,
        "200",
        &[
            ("variable_talkops_codec_profile", "hd"),
            ("variable_switch_r_sdp", VIDEO_SDP),
        ],
    )
    .await;
    assert!(!bridge(&a).contains("H264"), "{a:?}");
    assert!(!has(
        &a,
        "set",
        &format!("absolute_codec_string={internal_video}")
    ));
    // Not an extension or a ring group (feature codes, voicemail): audio-only.
    assert_eq!(
        codecs(&internal_call(&router, &ext21, "*97").await).len(),
        0
    );
    // Trunk without video: still audio-only.
    assert_eq!(
        codecs(&internal_call(&router, &ext21, "030123456").await),
        ["set absolute_codec_string=G722,PCMA,PCMU"]
    );

    // Ring group: video only to the members that have it.
    let (_, ext22) = f
        .admin
        .post(
            "/api/v1/extensions",
            json!({"number": "220", "display_name": "Hall"}),
        )
        .await;
    f.admin
        .post(
            &format!("/api/v1/extensions/{}/devices", id(&ext22)),
            json!({"name": "Desk", "kind": "desk", "sip_username": "220-1"}),
        )
        .await;
    let (s, g) = f
        .admin
        .post(
            "/api/v1/ring-groups",
            json!({"number": "500", "name": "All", "members": [id(&ext20), id(&ext22)]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{g}");
    let a = internal_call_with(&router, &ext21, "500", &VIDEO_OFFER).await;
    assert_eq!(codecs(&a), video_call);
    let dial = bridge(&a);
    assert!(dial.contains(&video_leg(internal_video, "200-1")), "{dial}");
    assert!(dial.contains(",user/220-1@talkops.local"), "{dial}");
    assert!(!dial.contains("]user/220-1"), "{dial}");

    // Trunk with video enabled.
    let (_, trunks) = f.admin.get("/api/v1/trunks").await;
    let mut t = trunks[0].clone();
    t["video_enabled"] = json!(true);
    let (s, body) = f.admin.put(&format!("/api/v1/trunks/{}", id(&t)), t).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(
        codecs(&internal_call_with(&router, &ext21, "030123456", &VIDEO_OFFER).await),
        ["export absolute_codec_string=G722,PCMA,PCMU,H264,VP8"]
    );
    // ... but not for an extension without video.
    let ext20 = set_video(&ext20, false).await;
    assert_eq!(
        codecs(&internal_call_with(&router, &ext20, "030123456", &VIDEO_OFFER).await),
        ["set absolute_codec_string=G722,PCMA,PCMU"]
    );
    assert_eq!(
        codecs(&internal_call_with(&router, &ext21, "200", &VIDEO_OFFER).await),
        std::slice::from_ref(&audio)
    );
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn door_direct_media_preserves_the_deployed_mode(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |v: &Value| v["id"].as_str().unwrap().to_owned();
    let (_, door) = f
        .admin
        .post(
            "/api/v1/extensions",
            json!({
                "number": "8000", "display_name": "Door"
            }),
        )
        .await;
    let (status, station) = f
        .admin
        .post(
            "/api/v1/door-stations",
            json!({
                "name": "Door", "extension_id": id(&door), "host": "127.0.0.1",
                "events_enabled": false, "snapshots": false, "unlock_code_1": "*1",
                "destination_type": "extension", "destination_id": id(&f.ext20),
                "direct_media": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{station}");
    assert_eq!(station["direct_media"], true);
    let path = format!("/api/v1/door-stations/{}", id(&station));

    let (status, _) = f
        .admin
        .post(
            "/api/v1/me/webrtc",
            json!({
                "extension_id": id(&f.ext20)
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/extensions/{}/voicemail", id(&f.ext20)),
            json!({"enabled": true, "pin": "1234"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, mut settings) = f.admin.get("/api/v1/settings").await;
    settings["record_internal"] = json!(true);
    assert_eq!(
        f.admin.put("/api/v1/settings", settings).await.0,
        StatusCode::OK
    );

    let call = || internal_call_with(&router, &door, "9901", &VIDEO_OFFER);
    let a = call().await;
    assert!(has(&a, "set", "bypass_media=true"), "{a:?}");
    assert!(
        has(
            &a,
            "bridge",
            "user/200-1@talkops.local,user/200-2@talkops.local"
        ),
        "{a:?}"
    );
    for (app, data) in &a {
        assert_ne!(app, "socket", "no voicemail: {a:?}");
        for forbidden in [
            "absolute_codec_string=",
            "record_session",
            "talkops_door_dtmf",
            "web-",
            "pickup/",
        ] {
            assert!(!data.contains(forbidden), "{forbidden}: {a:?}");
        }
    }

    // Older clients omit the setting: a PUT must retain the deployed value.
    let mut legacy = station.clone();
    legacy.as_object_mut().unwrap().remove("direct_media");
    let (status, kept) = f.admin.put(&path, legacy).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["direct_media"], true);

    let ordinary = internal_call(&router, &f.ext21, "200").await;
    assert!(!has(&ordinary, "set", "bypass_media=true"));
    assert!(ordinary.iter().any(|(_, data)| data.contains("web-")));
    assert!(
        ordinary
            .iter()
            .any(|(_, data)| data.contains("record_session"))
    );

    // A browser-only extension cannot produce an empty direct bridge.
    assert_eq!(
        f.admin
            .post(
                "/api/v1/me/webrtc",
                json!({
                    "extension_id": id(&f.ext21)
                })
            )
            .await
            .0,
        StatusCode::OK
    );
    let mut browser_only = kept.clone();
    browser_only["destination_id"] = f.ext21["id"].clone();
    assert_eq!(f.admin.put(&path, browser_only).await.0, StatusCode::OK);
    let a = call().await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "bridge"));

    // A SIP phone cannot forward a direct door call to a trunk.
    assert_eq!(f.admin.put(&path, kept.clone()).await.0, StatusCode::OK);
    let mut forwarded = f.ext20.clone();
    forwarded["forward_all"] = json!("030123456");
    assert_eq!(
        f.admin
            .put(&format!("/api/v1/extensions/{}", id(&f.ext20)), forwarded)
            .await
            .0,
        StatusCode::OK
    );
    let a = call().await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "bridge"));
    assert_eq!(
        f.admin
            .put(
                &format!("/api/v1/extensions/{}", id(&f.ext20)),
                f.ext20.clone()
            )
            .await
            .0,
        StatusCode::OK
    );

    let (_, group) = f
        .admin
        .post(
            "/api/v1/ring-groups",
            json!({
                "name": "Indoor", "members": [id(&f.ext20)],
                "fallback_type": "voicemail", "fallback_id": id(&f.ext20)
            }),
        )
        .await;
    let mut input = kept;
    input["destination_type"] = json!("ring_group");
    input["destination_id"] = group["id"].clone();
    assert_eq!(f.admin.put(&path, input.clone()).await.0, StatusCode::OK);
    let a = call().await;
    assert!(has(&a, "set", "bypass_media=true"));
    assert!(a.iter().any(|(app, _)| app == "bridge"));
    assert!(
        !a.iter()
            .any(|(app, data)| app == "socket" || data.contains("web-")),
        "{a:?}"
    );

    // Media applications cannot answer a direct call, even as a ring fallback.
    input["destination_type"] = json!("voicemail");
    input["destination_id"] = f.ext20["id"].clone();
    assert_eq!(f.admin.put(&path, input.clone()).await.0, StatusCode::OK);
    let a = call().await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "socket"));

    // Switching off restores voicemail and normal media behavior.
    input["direct_media"] = json!(false);
    assert_eq!(f.admin.put(&path, input).await.0, StatusCode::OK);
    let a = call().await;
    assert!(!has(&a, "set", "bypass_media=true"));
    assert!(a.iter().any(|(app, _)| app == "socket"), "{a:?}");
}

/// The policy for calls from trunks and door stations (ADR 0025).
#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn video_from_trunks_and_door_stations(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    let inbound = |sdp: &'static str| {
        let router = router.clone();
        async move {
            let (_, xml) = fs_post(
                &router,
                "/fs/xml",
                &[
                    ("section", "dialplan"),
                    ("Caller-Context", "public"),
                    ("Caller-Destination-Number", "+49891234567"),
                    ("Caller-Caller-ID-Number", "+4930999888"),
                    ("variable_switch_r_sdp", sdp),
                ],
            )
            .await;
            actions(&xml)
        }
    };
    let video_leg = |list: &str, user: &str| {
        format!("[^^;absolute_codec_string={list}]user/{user}@talkops.local")
    };
    let trunk_video = "G722,PCMA,PCMU,OPUS,H264,VP8";
    let to_phones = "nolocal:absolute_codec_string=G722,PCMA,PCMU,OPUS";

    // The number rings extension 200. Its trunk has no video: the trunk leg
    // keeps the audio codecs of the profile, the phones get audio only,
    // also when the extension has video.
    let mut ext20 = f.ext20.clone();
    ext20["video_enabled"] = json!(true);
    let (s, _) = f
        .admin
        .put(&format!("/api/v1/extensions/{}", id(&ext20)), ext20.clone())
        .await;
    assert_eq!(s, StatusCode::OK);
    let a = inbound(VIDEO_SDP).await;
    assert!(has(&a, "export", to_phones), "{a:?}");
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(!a.iter().any(|(_, d)| d.contains("H264")), "{a:?}");

    // A trunk with video: the trunk leg accepts video, the phones of an
    // extension with video get it.
    let (_, trunks) = f.admin.get("/api/v1/trunks").await;
    let mut t = trunks[0].clone();
    t["video_enabled"] = json!(true);
    let (s, body) = f.admin.put(&format!("/api/v1/trunks/{}", id(&t)), t).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    // Most calls offer no video: the phones are not asked about video.
    let a = inbound(AUDIO_SDP).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(!a.iter().any(|(_, d)| d.contains("H264")), "{a:?}");
    let a = inbound(VIDEO_SDP).await;
    assert!(has(&a, "export", to_phones), "{a:?}");
    assert!(
        has(&a, "set", "absolute_codec_string=G722,PCMA,PCMU,H264,VP8"),
        "{a:?}"
    );
    let bridge = a.iter().find(|(app, _)| app == "bridge").unwrap().1.clone();
    assert!(
        bridge.starts_with(&format!(
            "{{local_var_clobber=true}}{},{}",
            video_leg(trunk_video, "200-1"),
            video_leg(trunk_video, "200-2")
        )),
        "{bridge}"
    );
    // ... but not if the called extension has no video.
    ext20["video_enabled"] = json!(false);
    f.admin
        .put(&format!("/api/v1/extensions/{}", id(&ext20)), ext20)
        .await;
    let a = inbound(VIDEO_SDP).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(!a.iter().any(|(_, d)| d.contains("H264")), "{a:?}");

    // A door station: its picture goes to the called phones, also to an
    // extension without video. It is a local call.
    let (_, door) = f
        .admin
        .post(
            "/api/v1/extensions",
            json!({"number": "8001", "display_name": "Door"}),
        )
        .await;
    let (s, station) = f
        .admin
        .post(
            "/api/v1/door-stations",
            json!({"name": "Door", "extension_id": id(&door),
                   "destination_type": "extension", "destination_id": id(&f.ext20)}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{station}");
    let a = internal_call(&router, &door, "9901").await;
    assert!(!a.iter().any(|(_, d)| d.contains("H264")), "{a:?}");
    // Only the station's codec: FreeSWITCH does not transcode video.
    let a = internal_call_with(&router, &door, "9901", &VIDEO_OFFER).await;
    assert!(
        has(&a, "set", "absolute_codec_string=OPUS,G722,PCMA,PCMU,H264"),
        "{a:?}"
    );
    assert!(!a.iter().any(|(_, d)| d.contains("VP8")), "{a:?}");
    assert!(
        has(
            &a,
            "export",
            "nolocal:absolute_codec_string=OPUS,G722,PCMA,PCMU"
        ),
        "{a:?}"
    );
    let bridge = a.iter().find(|(app, _)| app == "bridge").unwrap().1.clone();
    assert!(
        bridge.contains(&video_leg("OPUS,G722,PCMA,PCMU,H264", "200-1")),
        "{bridge}"
    );
    // All targets ring: early media of one target must not cancel the
    // others (ADR 0028). The caller's leg takes over the answering codec.
    assert!(has(&a, "set", "ignore_early_media=true"), "{a:?}");
    assert!(has(&a, "ring_ready", ""), "{a:?}");
    assert!(has(&a, "set", "inherit_codec=true"), "{a:?}");
    let ring_ready = a.iter().position(|(app, _)| app == "ring_ready").unwrap();
    let bridge_at = a.iter().position(|(app, _)| app == "bridge").unwrap();
    assert!(ring_ready < bridge_at, "{a:?}");

    // Video per device: 200-1 off (e.g. a Dahua indoor station), 200-2
    // keeps the station's codec.
    let (_, devices) = f
        .admin
        .get(&format!("/api/v1/extensions/{}/devices", id(&f.ext20)))
        .await;
    let desk = devices
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["sip_username"] == "200-1")
        .unwrap()
        .clone();
    let (s, updated) = f
        .admin
        .put(
            &format!("/api/v1/devices/{}", id(&desk)),
            json!({"name": "Desk", "kind": "desk", "video": "off"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{updated}");
    assert_eq!(updated["video"], "off");
    let a = internal_call_with(&router, &door, "9901", &VIDEO_OFFER).await;
    let bridge = a.iter().find(|(app, _)| app == "bridge").unwrap().1.clone();
    assert!(
        bridge.contains(&video_leg("OPUS,G722,PCMA,PCMU", "200-1")),
        "{bridge}"
    );
    assert!(
        bridge.contains(&video_leg("OPUS,G722,PCMA,PCMU,H264", "200-2")),
        "{bridge}"
    );
    assert_eq!(
        directory_value(&router, "200-1", "variable", "talkops_video")
            .await
            .as_deref(),
        Some("off")
    );
    // A VP8-only device gets no video from an H264 station.
    let (s, _) = f
        .admin
        .put(
            &format!("/api/v1/devices/{}", id(&desk)),
            json!({"name": "Desk", "kind": "desk", "video": "vp8"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let a = internal_call_with(&router, &door, "9901", &VIDEO_OFFER).await;
    let bridge = a.iter().find(|(app, _)| app == "bridge").unwrap().1.clone();
    assert!(
        bridge.contains(&video_leg("OPUS,G722,PCMA,PCMU", "200-1")),
        "{bridge}"
    );
    // G.711 profile with H264: the leg gets G.711 and H264.
    let (s, updated) = f
        .admin
        .put(
            &format!("/api/v1/devices/{}", id(&desk)),
            json!({"name": "Desk", "kind": "desk", "codec_profile": "g711", "video": "h264"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{updated}");
    let a = internal_call_with(&router, &door, "9901", &VIDEO_OFFER).await;
    let bridge = a.iter().find(|(app, _)| app == "bridge").unwrap().1.clone();
    assert!(
        bridge.contains(&video_leg("PCMA,PCMU,H264", "200-1")),
        "{bridge}"
    );
    let (s, _) = f
        .admin
        .put(
            &format!("/api/v1/devices/{}", id(&desk)),
            json!({"name": "Desk", "kind": "desk", "video": "sometimes"}),
        )
        .await;
    assert!(s.is_client_error(), "unknown video setting is rejected");
}

/// Directory `param` or `variable` value of a SIP user.
async fn directory_value(
    router: &axum::Router,
    user: &str,
    tag: &str,
    name: &str,
) -> Option<String> {
    let (status, xml) = fs_post(
        router,
        "/fs/xml",
        &[
            ("section", "directory"),
            ("action", "sip_auth"),
            ("user", user),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    // The user's own entry (the domain has a default dial-string too).
    let user = doc.descendants().find(|n| n.has_tag_name("user"))?;
    user.descendants()
        .find(|n| n.has_tag_name(tag) && n.attribute("name") == Some(name))
        .and_then(|n| n.attribute("value"))
        .map(str::to_owned)
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn codec_profiles_pin_the_device_leg(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let ext20 = f.ext20["id"].as_str().unwrap();
    let (s, creds) = f
        .admin
        .post(
            &format!("/api/v1/extensions/{ext20}/devices"),
            json!({"name": "Handset", "kind": "wifi"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{creds}");
    let user = creds["sip_username"].as_str().unwrap().to_owned();
    let device_id = creds["device_id"].as_str().unwrap().to_owned();
    let endpoint = |codecs: &str| {
        format!(
            "[^^;absolute_codec_string={codecs};jitterbuffer_msec=60:200;\
             rtp_jitter_buffer_during_bridge=true]user/{user}@talkops.local"
        )
    };
    // The bridge of a call from extension 210 to extension 200.
    let bridge = || async {
        internal_call(&router, &f.ext21, "200")
            .await
            .into_iter()
            .find(|(app, _)| app == "bridge")
            .map(|(_, data)| data)
            .unwrap()
    };

    // Wi-Fi handsets default to HD: the bridge sets G.722 for the handset
    // only, and the per-leg variables win over the exported codec list.
    let b = bridge().await;
    assert!(b.starts_with("{local_var_clobber=true}"), "{b}");
    assert!(b.contains(&endpoint("G722,PCMA,PCMU")), "{b}");
    assert!(
        b.contains("}user/200-1@talkops.local,user/200-2@talkops.local,"),
        "desk phone unchanged: {b}"
    );
    // Calls without a dialplan bridge (queues, ESL) use the directory.
    let dial = directory_value(&router, &user, "param", "dial-string")
        .await
        .unwrap();
    assert!(
        dial.contains(";absolute_codec_string=G722,PCMA,PCMU;"),
        "{dial}"
    );
    assert_eq!(
        directory_value(&router, &user, "variable", "talkops_codec_profile")
            .await
            .as_deref(),
        Some("hd")
    );

    // The admin selects the robust profile.
    let update =
        |profile: Value| json!({"name": "Handset", "kind": "wifi", "codec_profile": profile});
    let (s, device) = f
        .admin
        .put(
            &format!("/api/v1/devices/{device_id}"),
            update(json!("robust")),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{device}");
    assert_eq!(device["codec_profile"], "robust");
    let b = bridge().await;
    assert!(b.contains(&endpoint("iLBC@20i,iLBC@30i,PCMA,PCMU")), "{b}");
    let (s, _) = f
        .admin
        .put(
            &format!("/api/v1/devices/{device_id}"),
            update(json!("opus")),
        )
        .await;
    assert!(s.is_client_error(), "unknown profile is rejected");

    // Calls from the device: the caller's leg is pinned to the profile, the
    // plan's codec lists go to the called legs only.
    let robust = [("variable_talkops_codec_profile", "robust")];
    let a = internal_call_with(&router, &f.ext21, "210", &robust).await;
    assert_eq!(
        a[..3],
        [
            (
                "set".to_owned(),
                "absolute_codec_string=iLBC@20i,iLBC@30i,PCMA,PCMU".to_owned()
            ),
            ("set".to_owned(), "jitterbuffer_msec=60:200".to_owned()),
            (
                "set".to_owned(),
                "rtp_jitter_buffer_during_bridge=true".to_owned()
            ),
        ],
        "{a:?}"
    );
    assert!(
        has(
            &a,
            "export",
            "nolocal:absolute_codec_string=OPUS,G722,PCMA,PCMU"
        ),
        "{a:?}"
    );
    assert!(!has(
        &a,
        "export",
        "absolute_codec_string=OPUS,G722,PCMA,PCMU"
    ));
    let a = internal_call_with(&router, &f.ext21, "030123456", &robust).await;
    assert!(
        has(&a, "export", "nolocal:absolute_codec_string=G722,PCMA,PCMU"),
        "{a:?}"
    );
    assert!(
        !has(&a, "set", "absolute_codec_string=G722,PCMA,PCMU"),
        "{a:?}"
    );

    // Standard devices keep today's plan.
    let standard = [("variable_talkops_codec_profile", "standard")];
    assert_eq!(
        internal_call_with(&router, &f.ext21, "210", &standard).await,
        internal_call(&router, &f.ext21, "210").await
    );

    // Back to automatic (null), then standard: no per-leg variables.
    let (_, device) = f
        .admin
        .put(&format!("/api/v1/devices/{device_id}"), update(Value::Null))
        .await;
    assert!(device["codec_profile"].is_null());
    assert!(bridge().await.contains(&endpoint("G722,PCMA,PCMU")));
    f.admin
        .put(
            &format!("/api/v1/devices/{device_id}"),
            update(json!("standard")),
        )
        .await;
    let b = bridge().await;
    assert!(
        !b.contains("absolute_codec_string") && !b.contains("local_var_clobber"),
        "{b}"
    );
}

/// Dials `user` with the request URI host `host`, as a phone or the
/// softphone does for `user@host`.
async fn uri_call(
    router: &axum::Router,
    ext: &Value,
    user: &str,
    host: &str,
) -> Vec<(String, String)> {
    let (status, xml) = fs_post(
        router,
        "/fs/xml",
        &[
            ("section", "dialplan"),
            ("Caller-Context", "internal"),
            ("Caller-Destination-Number", user),
            ("Caller-Caller-ID-Number", "200"),
            ("variable_sip_req_host", host),
            // The phone offers video.
            ("variable_switch_r_sdp", VIDEO_SDP),
            ("variable_talkops_tenant_id", TENANT),
            ("variable_talkops_extension_id", ext["id"].as_str().unwrap()),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    actions(&xml)
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn sip_addresses(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;

    // Direct over the internet, with the extension as caller.
    let a = uri_call(&router, &f.ext21, "test.echo", "sip5060.net").await;
    assert!(
        has(&a, "bridge", "sofia/external/sip:test.echo@sip5060.net"),
        "{a:?}"
    );
    assert!(has(&a, "set", "talkops_direction=outbound"));
    assert!(has(&a, "set", "talkops_destination=test.echo@sip5060.net"));
    assert!(has(&a, "set", "effective_caller_id_number=210"));
    // `*31` in front: this one call without the own number.
    let a = uri_call(&router, &f.ext21, "*31test.echo", "sip5060.net").await;
    assert!(
        has(&a, "bridge", "sofia/external/sip:test.echo@sip5060.net"),
        "{a:?}"
    );
    assert!(
        has(&a, "set", "effective_caller_id_number=anonymous"),
        "{a:?}"
    );
    // Dialed as a whole (`user@host` in the user part) works too.
    let a = internal_call(&router, &f.ext21, "test.dtmf@SIP5060.net").await;
    assert!(
        has(&a, "bridge", "sofia/external/sip:test.dtmf@sip5060.net"),
        "{a:?}"
    );

    // Numbers stay numbers, whatever host the phone puts into the URI.
    let a = uri_call(&router, &f.ext21, "200", "pbx.example.com").await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    // Own domain, IPs and unsafe characters are no SIP addresses.
    for (user, host) in [
        ("alice", "talkops.local"),
        ("alice", "192.168.1.10"),
        ("a${x}", "example.com"),
        ("alice", "exa mple.com"),
    ] {
        let a = uri_call(&router, &f.ext21, user, host).await;
        assert!(
            !a.iter().any(|(app, _)| app == "bridge"),
            "{user}@{host}: {a:?}"
        );
    }

    // Switched off.
    let (_, mut s) = f.admin.get("/api/v1/settings").await;
    s["sip_uri_dialing"] = json!(false);
    f.admin.put("/api/v1/settings", s.clone()).await;
    let a = uri_call(&router, &f.ext21, "test.echo", "sip5060.net").await;
    assert!(has(&a, "respond", "403 Forbidden"), "{a:?}");
    s["sip_uri_dialing"] = json!(true);
    f.admin.put("/api/v1/settings", s).await;

    // An account without numbers on the same domain (e.g. sip2sip).
    let (status, trunk) = f
        .admin
        .post(
            "/api/v1/trunks",
            json!({"name": "sip2sip", "preset": "generic", "overrides": {"registrar": "sip2sip.info"}}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{trunk}");
    let (status, account) = f
        .admin
        .post(
            &format!("/api/v1/trunks/{}/accounts", trunk["id"].as_str().unwrap()),
            json!({"username": "timo", "password": "pw", "destination_type": "extension",
                   "destination_id": f.ext20["id"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["destination_type"], "extension");
    let gw = format!("gw-{}", account["id"].as_str().unwrap().replace('-', ""));
    let a = uri_call(&router, &f.ext21, "anna", "sip2sip.info").await;
    assert!(
        has(
            &a,
            "bridge",
            &format!("sofia/gateway/{gw}/anna@sip2sip.info")
        ),
        "{a:?}"
    );
    assert!(has(
        &a,
        "set",
        &format!("talkops_trunk_id={}", trunk["id"].as_str().unwrap())
    ));

    // Video (ADR 0025): a direct peer is external and gets audio only; a
    // gateway only with a trunk that has video.
    let mut ext21 = f.ext21.clone();
    ext21["video_enabled"] = json!(true);
    f.admin
        .put(
            &format!("/api/v1/extensions/{}", ext21["id"].as_str().unwrap()),
            ext21.clone(),
        )
        .await;
    let audio = "absolute_codec_string=OPUS,G722,PCMA,PCMU";
    let video = "absolute_codec_string=OPUS,G722,PCMA,PCMU,H264,VP8";
    let a = uri_call(&router, &ext21, "test.echo", "sip5060.net").await;
    assert!(has(&a, "export", audio), "{a:?}");
    let a = uri_call(&router, &ext21, "anna", "sip2sip.info").await;
    assert!(has(&a, "export", audio), "{a:?}");
    let mut t = trunk.clone();
    t["video_enabled"] = json!(true);
    f.admin
        .put(&format!("/api/v1/trunks/{}", t["id"].as_str().unwrap()), t)
        .await;
    let a = uri_call(&router, &ext21, "anna", "sip2sip.info").await;
    assert!(has(&a, "export", video), "{a:?}");
    let a = uri_call(&router, &f.ext20, "anna", "sip2sip.info").await;
    assert!(has(&a, "export", audio), "{a:?}");

    // Inbound to the account: its own destination.
    let inbound = |account: Option<&str>| {
        let router = router.clone();
        let account = account.map(str::to_owned);
        async move {
            let mut form = vec![
                ("section", "dialplan"),
                ("Caller-Context", "public"),
                ("Caller-Destination-Number", "timo"),
                ("Caller-Caller-ID-Number", "bob"),
            ];
            if let Some(acc) = &account {
                form.push(("variable_talkops_account_id", acc.as_str()));
            }
            let (_, xml) = fs_post(&router, "/fs/xml", &form).await;
            actions(&xml)
        }
    };
    let a = inbound(account["id"].as_str()).await;
    assert!(has(&a, "bridge", &ring20(&f)), "{a:?}");
    assert!(has(&a, "set", "talkops_direction=inbound"));
    // Unsolicited calls (no gateway) and accounts without destination: 404.
    assert!(has(&inbound(None).await, "respond", "404 Not Found"));
    let mut acc = account.clone();
    acc["destination_type"] = json!("none");
    acc["destination_id"] = Value::Null;
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/trunk-accounts/{}", account["id"].as_str().unwrap()),
            acc,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(has(
        &inbound(account["id"].as_str()).await,
        "respond",
        "404 Not Found"
    ));
    // Unknown destinations are refused.
    let (status, _) = f
        .admin
        .put(
            &format!("/api/v1/trunk-accounts/{}", account["id"].as_str().unwrap()),
            json!({"username": "timo", "destination_type": "extension",
                   "destination_id": uuid::Uuid::new_v4()}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn explicit_internal_calls_do_not_become_external_or_pickup(db: PgPool) {
    let router = router(db.clone());
    let f = fixture(&router).await;
    let (_, mut settings) = f.admin.get("/api/v1/settings").await;
    settings["area_code"] = json!("9543");
    let (status, _) = f.admin.put("/api/v1/settings", settings).await;
    assert_eq!(status, StatusCode::OK);

    // Without a matching target, bare 101 becomes the reported external number.
    let a = internal_call(&router, &f.ext21, "101").await;
    assert!(has(&a, "set", "talkops_destination=+499543101"), "{a:?}");
    let a = internal_call(&router, &f.ext21, "**101").await;
    assert!(has(&a, "respond", "404 Not Found"), "{a:?}");

    for number in ["101", "510", "310", "12345", "12345678"] {
        let (status, ext) = f
            .admin
            .post(
                "/api/v1/extensions",
                json!({"number": number, "display_name": number}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{ext}");
        let (status, _) = f
            .admin
            .post(
                &format!("/api/v1/extensions/{}/devices", ext["id"].as_str().unwrap()),
                json!({"name": "Desk", "kind": "desk"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let plain = internal_call(&router, &f.ext21, number).await;
        let explicit = internal_call(&router, &f.ext21, &format!("**{number}")).await;
        assert_eq!(plain, explicit, "{number}");
        for hide_prefix in ["*31", "#31#"] {
            let hidden =
                internal_call(&router, &f.ext21, &format!("{hide_prefix}**{number}")).await;
            assert_eq!(plain, hidden, "{hide_prefix}**{number}");
        }
        assert!(
            has(&explicit, "set", "talkops_direction=internal"),
            "{explicit:?}"
        );
        assert!(
            has(&explicit, "set", &format!("talkops_destination={number}")),
            "{explicit:?}"
        );
        assert!(
            explicit
                .iter()
                .any(|(app, data)| app == "bridge" && data.starts_with("user/")),
            "{explicit:?}"
        );
        assert!(
            !explicit
                .iter()
                .any(|(app, data)| app == "pickup" || data.contains("sofia/gateway/")),
            "{explicit:?}"
        );
    }
    // Keep the full dialable range, including existing two-digit extensions.
    sqlx::query("UPDATE extensions SET number = '21' WHERE id = $1")
        .bind(
            f.ext21["id"]
                .as_str()
                .unwrap()
                .parse::<uuid::Uuid>()
                .unwrap(),
        )
        .execute(&db)
        .await
        .unwrap();
    let plain = internal_call(&router, &f.ext20, "21").await;
    assert_eq!(plain, internal_call(&router, &f.ext20, "**21").await);

    // Explicit internal destinations must not use an external fallback.
    let foreign_tenant: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO tenants (name) VALUES ('Other') RETURNING id")
            .fetch_one(&db)
            .await
            .unwrap();
    sqlx::query("INSERT INTO extensions (tenant_id, number, display_name) VALUES ($1, '999', 'Other tenant')")
        .bind(foreign_tenant).execute(&db).await.unwrap();
    // A request URI host must not send an explicit internal target to a SIP peer.
    let (_, xml) = fs_post(
        &router,
        "/fs/xml",
        &[
            ("section", "dialplan"),
            ("Caller-Context", "internal"),
            ("Caller-Destination-Number", "**missing999"),
            ("variable_sip_req_host", "external.example"),
            ("variable_talkops_tenant_id", TENANT),
            (
                "variable_talkops_extension_id",
                f.ext20["id"].as_str().unwrap(),
            ),
        ],
    )
    .await;
    let a = actions(&xml);
    assert!(has(&a, "respond", "404 Not Found"), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "bridge"), "{a:?}");
    for dest in [
        "**999",
        "*31**999",
        "#31#**999",
        "**110",
        "**112",
        "**115",
        "**",
        "**1",
        "**0101",
        "***101",
        "**+101",
        "**123456789",
    ] {
        let a = internal_call(&router, &f.ext20, dest).await;
        assert!(has(&a, "respond", "404 Not Found"), "{dest}: {a:?}");
        assert!(
            !a.iter().any(|(app, _)| app == "bridge" || app == "pickup"),
            "{a:?}"
        );
    }
    // The shared internal number space includes ring groups.
    let (status, group) = f
        .admin
        .post(
            "/api/v1/ring-groups",
            json!({
                "number": "600", "name": "Reception", "members": [f.ext20["id"]]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{group}");
    assert_eq!(
        internal_call(&router, &f.ext21, "600").await,
        internal_call(&router, &f.ext21, "**600").await
    );
    // Disabled targets retain their normal unavailable response.
    sqlx::query("UPDATE extensions SET enabled = false WHERE id = $1")
        .bind(
            f.ext20["id"]
                .as_str()
                .unwrap()
                .parse::<uuid::Uuid>()
                .unwrap(),
        )
        .execute(&db)
        .await
        .unwrap();
    let a = internal_call(&router, &f.ext21, "**200").await;
    assert!(has(&a, "respond", "480 Temporarily Unavailable"), "{a:?}");
    assert!(!a.iter().any(|(app, _)| app == "bridge"), "{a:?}");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn star_dials_internal_numbers(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    // 100–9999 freely, also 11x apart from emergency numbers and 115.
    for (number, ok) in [
        ("610", true),
        ("119", true),
        ("1180", true),
        ("1120", false),
        ("115", false),
    ] {
        let (status, body) = f
            .admin
            .post(
                "/api/v1/extensions",
                json!({"number": number, "display_name": number}),
            )
            .await;
        assert_eq!(status == StatusCode::OK, ok, "{number}: {body}");
    }
    let ring = |a: &[(String, String)]| a.iter().any(|(app, _)| app == "bridge");
    let plain = internal_call(&router, &f.ext21, "610").await;
    let star = internal_call(&router, &f.ext21, "*610").await;
    // `*610` does exactly what `610` does (610 has no phone yet: unavailable).
    assert!(
        has(&plain, "set", "talkops_direction=internal"),
        "{plain:?}"
    );
    assert_eq!(plain, star);
    // An extension with phones rings.
    let (_, e) = f
        .admin
        .post(
            "/api/v1/extensions",
            json!({"number": "620", "display_name": "620"}),
        )
        .await;
    f.admin
        .post(
            &format!("/api/v1/extensions/{}/devices", e["id"].as_str().unwrap()),
            json!({"name": "Desk", "kind": "desk"}),
        )
        .await;
    assert!(ring(&internal_call(&router, &f.ext21, "*620").await));
    // Star codes stay: `*78` is do not disturb, `*31…` hides the number.
    let dnd = internal_call(&router, &f.ext21, "*78").await;
    assert!(!ring(&dnd), "{dnd:?}");
    let a = internal_call(&router, &f.ext21, "*31030123456").await;
    assert!(
        has(&a, "set", "effective_caller_id_number=anonymous")
            || a.iter().any(|(_, d)| d.contains("privacy")),
        "{a:?}"
    );
    // Unknown `*` numbers are no internal calls.
    let a = internal_call(&router, &f.ext21, "*777").await;
    assert!(!has(&a, "set", "talkops_direction=internal"), "{a:?}");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn number_rings_several_extensions(db: PgPool) {
    let router = router(db);
    let f = fixture(&router).await;
    let id = |e: &Value| e["id"].as_str().unwrap().to_owned();
    // 210 gets a device so both extensions can ring.
    let (status, dev) = f
        .admin
        .post(
            &format!("/api/v1/extensions/{}/devices", id(&f.ext21)),
            json!({"name": "Lab", "kind": "desk", "sip_username": "210-1"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dev}");

    // Unknown extensions are refused.
    let mut n = f.number.clone();
    n["extra_extensions"] = json!([uuid::Uuid::new_v4()]);
    let (status, _) = f
        .admin
        .put(&format!("/api/v1/numbers/{}", id(&f.number)), n.clone())
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // 200 stays the main extension, 210 rings as well (duplicates dropped).
    n["extra_extensions"] = json!([id(&f.ext21), id(&f.ext21), id(&f.ext20)]);
    let (status, saved) = f
        .admin
        .put(&format!("/api/v1/numbers/{}", id(&f.number)), n)
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["extra_extensions"], json!([id(&f.ext21)]));

    let inbound = || async {
        let (_, xml) = fs_post(
            &router,
            "/fs/xml",
            &[
                ("section", "dialplan"),
                ("Caller-Context", "public"),
                ("Caller-Destination-Number", "+49891234567"),
                ("Caller-Caller-ID-Number", "+4930999888"),
            ],
        )
        .await;
        actions(&xml)
    };
    let a = inbound().await;
    let bridge = a
        .iter()
        .find(|(app, _)| app == "bridge")
        .map(|(_, d)| d.clone())
        .unwrap_or_default();
    assert!(
        bridge.contains("user/200-1@") && bridge.contains("user/210-1@"),
        "{a:?}"
    );
    let main = format!("talkops_dest_extension_id={}", id(&f.ext20));
    assert!(has(&a, "set", &main), "{a:?}");
    // Unanswered: the main extension's voicemail (off in the fixture: hang up).
    assert_eq!(
        a.last().map(|(app, _)| app.as_str()),
        Some("hangup"),
        "{a:?}"
    );

    // Deleting 210 removes it from the number.
    let (status, _) = f
        .admin
        .call(
            "DELETE",
            &format!("/api/v1/extensions/{}", id(&f.ext21)),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, numbers) = f.admin.get("/api/v1/numbers").await;
    assert_eq!(numbers[0]["extra_extensions"], json!([]));
}
