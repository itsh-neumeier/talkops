//! Gigaset N670 DECT systems (ADR 0054): cells, DECT manager, handsets and
//! the provisioning file.
mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use sqlx::PgPool;

use common::*;

async fn prov_get(router: &axum::Router, path: &str, creds: (&str, &str)) -> (StatusCode, String) {
    let auth = STANDARD.encode(format!("{}:{}", creds.0, creds.1));
    let req = Request::get(path)
        .header(header::AUTHORIZATION, format!("Basic {auth}"))
        .body(Body::empty())
        .unwrap();
    let res = raw(router, req).await;
    let status = res.status();
    (status, body_string(res).await)
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn cells_manager_switch_handsets_and_provisioning_file(db: PgPool) {
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap().to_owned(),
        info["password"].as_str().unwrap().to_owned(),
    );
    let creds = (creds.0.as_str(), creds.1.as_str());

    let (status, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7C:2F:80:00:00:01","name":"Office DECT","model":"gigaset-n670"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{phone}");
    let id = phone["id"].as_str().unwrap().to_owned();
    // The address to enter at the base is the directory, not the file.
    let (_, detail) = admin.get(&format!("/api/v1/phones/{id}")).await;
    let address = detail["provisioning_base"].as_str().unwrap();
    assert!(address.ends_with("/provisioning/"), "{address}");
    let (_, models) = admin.get("/api/v1/phone-models").await;
    let model = models
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "gigaset-n670")
        .unwrap();
    assert_eq!(model["provisioning_capabilities"]["dect_cells"], 3);

    let (status, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(status, StatusCode::OK, "{system}");
    assert_eq!(system["max_cells"], 3);
    assert_eq!(system["max_handsets"], 20);
    assert_eq!(system["cells"], json!([]));

    // A handset on an account of the base.
    let (_, ext) = admin
        .post(
            "/api/v1/extensions",
            json!({"number":"201","display_name":"Reception"}),
        )
        .await;
    let (status, device) = admin
        .post(
            &format!("/api/v1/extensions/{}/devices", ext["id"].as_str().unwrap()),
            json!({"name":"Handset","kind":"dect","phone_id":id}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{device}");
    let device_id = device["device_id"].as_str().unwrap();
    let handset_path = format!("/api/v1/phones/{id}/dect/handsets/{device_id}");
    let (status, _) = admin
        .put(&handset_path, json!({"ipui":"02-9E-74-A5-9"}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, handset) = admin
        .put(&handset_path, json!({"ipui":"02 9E 74 A5 99"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{handset}");
    assert_eq!(handset["ipui"], "029e74a599");
    let code = handset["access_code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 4);
    // An update without a code keeps the stored code.
    let (_, kept) = admin.put(&handset_path, json!({"ipui":"029e74a599"})).await;
    assert_eq!(kept["access_code"], code.as_str());
    let stored: String =
        sqlx::query_scalar("SELECT access_code_enc FROM dect_handsets WHERE device_id = $1::uuid")
            .bind(device_id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_ne!(stored, code, "access code is encrypted");

    // Single cell: the base asks for <MAC>.xml in the provisioning root.
    let (status, _) = prov_get(&router, "/provisioning/provisioning.xml", creds).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = prov_get(&router, "/provisioning/7C2F80000001.xml", creds).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(r#"<oper value="029e74a599" name="add_hs">"#));
    assert!(body.contains(&format!(
        r#"<param name="hs.029e74a599.DECT_AC" value="{code}"/>"#
    )));
    assert!(body.contains(device["sip_password"].as_str().unwrap()));
    assert!(!body.contains("ConfirmedBaseStations"));
    let (status, same) = prov_get(
        &router,
        "/provisioning/devices/7c2f80000001/7c2f80000001.xml",
        creds,
    )
    .await;
    assert_eq!((status, same.as_str()), (StatusCode::OK, body.as_str()));
    // A missing or an extra slash at the end of the configured URL.
    for path in ["/7C2F80000001.xml", "/provisioning//7C2F80000001.xml"] {
        let (status, same) = prov_get(&router, path, creds).await;
        assert_eq!((status, same.as_str()), (StatusCode::OK, body.as_str()));
        let (status, _) = prov_get(&router, path, ("provision", "wrong")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let (status, _) = prov_get(&router, "/provisioning.xml", creds).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // The preview hides the access code and the SIP password.
    let (_, preview) = admin
        .post(
            &format!("/api/v1/phones/{id}/preview"),
            json!({"mac":"7c2f80000001","name":"Office DECT","model":"gigaset-n670"}),
        )
        .await;
    let after = preview["after"].as_str().unwrap();
    assert!(after.contains("REDACTED"), "{after}");
    assert!(
        !after.contains(&format!(r#"DECT_AC" value="{code}""#)),
        "{after}"
    );
    assert!(
        after.contains("Security.global.HTTPAuthPassword"),
        "{after}"
    );
    assert!(!after.contains(creds.1), "{after}");
    // The request list shows the first request of the base and a wrong login.
    let (status, _) = prov_get(
        &router,
        "/provisioning/provisioning.xml",
        ("provision", "wrong"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, requests) = admin.get("/api/v1/provisioning/requests").await;
    let seen: Vec<_> = requests
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["filename"] == "provisioning.xml")
        .map(|r| r["status"].as_i64().unwrap())
        .collect();
    assert_eq!(seen, [401, 404, 404]);

    // The base has its own SIP account: TalkOps can reach it for a resync
    // before a handset registers. The account cannot call.
    let sync_user = "dect-7c2f80000001";
    assert!(body.contains(&format!(
        r#"<param name="SystemSettings.global.AuthName" value="{sync_user}"/>"#
    )));
    let sync_password = body
        .split(r#"SystemSettings.global.AuthPassword" value=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap();
    assert!(!after.contains(sync_password), "{after}");
    assert!(body.contains(r#"<oper name="update_dm" value="local">"#));
    let lookup = async |user: &str| {
        let form = [
            ("section", "directory"),
            ("user", user),
            ("domain", "talkops.local"),
            ("action", "sip_auth"),
        ];
        fs_post(&router, "/fs/xml", &form).await.1
    };
    let found = lookup(sync_user).await;
    assert!(found.contains(sync_password), "{found}");
    assert!(
        found.contains(r#"name="user_context" value="no-calls""#),
        "{found}"
    );
    for unknown in ["dect-7c2f80000099", "dect-7C2F80000001", "dect-"] {
        assert!(lookup(unknown).await.contains("not found"), "{unknown}");
    }
    assert_eq!(model["provisioning_capabilities"]["resync"], true);
    // Without FreeSWITCH no registration is found, but the request is valid.
    let (status, result) = admin
        .post(&format!("/api/v1/phones/{id}/resync"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(result["notified"], 0);

    // Mini-multicell with three bases.
    let cells_path = format!("/api/v1/phones/{id}/dect/cells");
    let cells = json!({"cells":[
        {"mac":"7c2f80000001","name":"Ground","role":"manager","sync_level":1,"sync_lan_master":true},
        {"mac":"7c2f80000002","name":"First","role":"base","sync_level":2},
        {"mac":"7c2f80000003","name":"Second","role":"base","sync_level":2}
    ]});
    let (status, system) = admin.put(&cells_path, cells.clone()).await;
    assert_eq!(status, StatusCode::OK, "{system}");
    assert_eq!(system["cells"][0]["role"], "manager");
    let (_, body) = prov_get(&router, "/provisioning/7C2F80000001.xml", creds).await;
    assert!(
        body.contains(
            r#"<param name="ConfirmedBaseStations.7C2F80000002.ucSyncLevel" value="2"/>"#
        )
    );
    assert!(body.contains(
        r#"<param name="ConfirmedBaseStations.7C2F80000001.bSyncLanMaster" value="1"/>"#
    ));

    // Limits: four cells, two managers.
    let mut four = cells.clone();
    four["cells"]
        .as_array_mut()
        .unwrap()
        .push(json!({"mac":"7c2f80000004","role":"base"}));
    assert_eq!(
        admin.put(&cells_path, four).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut two = cells.clone();
    two["cells"][1]["role"] = json!("manager");
    assert_eq!(
        admin.put(&cells_path, two).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // A base station MAC cannot become another phone.
    let (status, _) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000002","name":"Clash","model":"gigaset-n670"}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Move the DECT manager to the second base: the phone takes its MAC.
    let mut moved = cells.clone();
    moved["cells"][0]["role"] = json!("base");
    moved["cells"][1]["role"] = json!("manager");
    let (status, system) = admin.put(&cells_path, moved).await;
    assert_eq!(status, StatusCode::OK, "{system}");
    let (_, phone) = admin.get(&format!("/api/v1/phones/{id}")).await;
    assert_eq!(phone["mac"], "7c2f80000002");
    let (status, _) = prov_get(&router, "/provisioning/7C2F80000001.xml", creds).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = prov_get(&router, "/provisioning/7C2F80000002.xml", creds).await;
    assert_eq!(status, StatusCode::OK);
    let (_, audit) = admin.get("/api/v1/audit?entity_type=dect_cells").await;
    assert!(audit.to_string().contains("7c2f80000001"), "{audit}");

    // Editing the phone MAC moves the manager cell as well.
    let (status, _) = admin
        .put(
            &format!("/api/v1/phones/{id}"),
            json!({"mac":"7c2f80000009","name":"Office DECT","model":"gigaset-n670"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(system["cells"][0]["mac"], "7c2f80000009");
    assert_eq!(system["cells"][0]["role"], "manager");

    // Deregistration: the base removes the handset, no SIP account is sent.
    let (_, _) = admin
        .put(
            &handset_path,
            json!({"ipui":"029e74a599","registration":"deregister"}),
        )
        .await;
    let (_, body) = prov_get(&router, "/provisioning/7C2F80000009.xml", creds).await;
    assert!(body.contains(r#"<param name="hs.029e74a599.RegStatus" value="ToDeReg"/>"#));
    assert!(!body.contains("SipAccount.029e74a599"));
    let (status, _) = admin.call("DELETE", &handset_path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(system["handsets"], json!([]));

    // An empty list makes the phone a single cell again.
    let (status, system) = admin.put(&cells_path, json!({"cells":[]})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(system["cells"], json!([]));
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn directory_answers_searches_and_caller_lookups(db: PgPool) {
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let mut sections = Vec::new();
    for name in ["Office", "Private"] {
        let (status, section) = admin
            .post("/api/v1/phonebook-sections", json!({"name":name}))
            .await;
        assert_eq!(status, StatusCode::OK, "{section}");
        sections.push(section["id"].clone());
    }
    let (status, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000001","name":"DECT","model":"gigaset-n670",
                "phonebook_sections":[sections[0]]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{phone}");
    admin
        .post(
            "/api/v1/extensions",
            json!({"number":"201","display_name":"Reception"}),
        )
        .await;
    let (status, extension) = admin
        .post(
            "/api/v1/extensions",
            json!({"number":"197","display_name":"Erika Weber"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{extension}");
    for contact in [
        json!({"name":"Zoe Müller","phone_mobile":"+491711234567"}),
        json!({"name":"Supplier","phone_work":"+4989555123","section_id":sections[0]}),
        json!({"name":"Hidden","phone_work":"+4989555999","section_id":sections[1]}),
    ] {
        let (status, body) = admin.post("/api/v1/contacts", contact).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap(),
        info["password"].as_str().unwrap(),
    );
    let (_, file) = prov_get(&router, "/provisioning/7C2F80000001.xml", creds).await;
    let path = file
        .split(r#"CentralBook.0.ServerURL" value=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .map(|url| url.replace("&#x2f;", "/"))
        .and_then(|url| url.split_once("/provisioning/").map(|p| p.1.to_owned()))
        .unwrap();
    assert!(path.starts_with("pb/7c2f80000001/"), "{path}");
    let central_path = path.clone();
    let path = path.strip_suffix("/phonebook.xml").unwrap().to_owned();
    // The INT key asks the internal list. Bases with an older provisioning
    // file still ask the contact directory.
    let contacts_path = format!("{path}/c");
    let internal_path = format!("{path}/i");
    let ask = async |path: &str, query: &str| {
        // The base sends no credentials: the key in the URL admits it.
        let uri = format!("/provisioning/{path}?command=get%5flist&type=pb&{query}");
        let res = raw(&router, Request::get(uri).body(Body::empty()).unwrap()).await;
        (res.status(), body_string(res).await)
    };
    // The central phone book has the contacts only (ADR 0061).
    let res = raw(
        &router,
        Request::get(format!("/provisioning/{central_path}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let central = body_string(res).await;
    assert_eq!(central.matches("<entry ").count(), 2, "{central}");
    for entry in [
        r#"surname="Supplier" name="" office1="089555123""#,
        r#"surname="Müller" name="Zoe" office1="" office2="" mobile1="01711234567""#,
    ] {
        assert!(central.contains(entry), "{entry}: {central}");
    }
    for other in ["Hidden", "Reception", "Weber", "Voicemail"] {
        assert!(!central.contains(other), "{other}: {central}");
    }
    let wrong = "pb/7c2f80000001/0000000000000000/phonebook.xml";
    let res = raw(
        &router,
        Request::get(format!("/provisioning/{wrong}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let all = "fn=%2a&hm=%2a&mb=%2a&in=%2a&bp=%2a&first=1&count=16";
    let (_, contacts) = ask(&contacts_path, &format!("ln=*&{all}")).await;
    assert!(contacts.contains(r#"total="2""#), "{contacts}");
    assert!(
        contacts.contains("Supplier") && contacts.contains("Müller"),
        "{contacts}"
    );
    assert!(
        !contacts.contains("Reception")
            && !contacts.contains("Voicemail")
            && !contacts.contains("Hidden"),
        "{contacts}"
    );
    let (_, internal) = ask(&internal_path, &format!("ln=*&{all}")).await;
    assert!(internal.contains(r#"total="4""#), "{internal}");
    assert!(
        internal.contains("Reception") && internal.contains("Voicemail"),
        "{internal}"
    );
    assert!(
        !internal.contains("Müller") && !internal.contains("Supplier"),
        "{internal}"
    );
    // The automatic lookup selected on the handset must find both data sets.
    for endpoint in [&internal_path, &contacts_path] {
        let (_, lookup) = ask(endpoint, "ln=*&fn=*&hm=01711234567&reqsrc=auto").await;
        assert!(
            lookup.contains("<ln>Müller (01711234567)</ln><fn>Zoe</fn>"),
            "{lookup}"
        );
        let (_, lookup) = ask(endpoint, "ln=*&fn=*&hm=%2a%2a201&reqsrc=auto").await;
        assert!(lookup.contains("Reception"), "{lookup}");
        let (_, lookup) = ask(endpoint, "ln=*&fn=*&hm=%2a97&reqsrc=auto").await;
        assert!(
            lookup.contains("Voicemail") && !lookup.contains("Erika"),
            "{lookup}"
        );
        let (_, lookup) = ask(endpoint, "ln=*&fn=*&hm=089555999&reqsrc=auto").await;
        assert!(lookup.contains(r#"total="0""#), "{lookup}");
    }
    assert_eq!(
        ask(&format!("{path}/unknown"), "ln=*").await.0,
        StatusCode::NOT_FOUND
    );
    let (status, body) = ask(&path, &format!("ln=%2a&{all}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(r#"total="6""#), "{body}");
    assert!(
        body.contains("<ln>Reception</ln><fn></fn><in>**201</in>"),
        "{body}"
    );
    assert!(body.contains("<ln>Supplier</ln>"), "{body}");
    assert!(!body.contains("Hidden"), "{body}");
    // ISO-8859-1 request and caller lookup.
    let (_, body) = ask(&path, &format!("ln=M%FC%2a&{all}")).await;
    assert!(
        body.contains(r#"total="1""#) && body.contains("<ln>Müller</ln><fn>Zoe</fn>"),
        "{body}"
    );
    let (_, body) = ask(&path, "ln=*&fn=Zo%2a&first=1&count=16").await;
    assert!(body.contains(r#"total="1""#), "{body}");
    let (_, body) = ask(&path, "ln=Zo%2a&fn=*&first=1&count=16").await;
    assert!(body.contains(r#"total="0""#), "{body}");
    let (_, body) = ask(
        &path,
        "ln=%2a&fn=%2a&hm=01711234567&first=1&count=1&reqsrc=auto",
    )
    .await;
    assert!(
        body.contains("<ln>Müller (01711234567)</ln><fn>Zoe</fn>"),
        "{body}"
    );
    let (_, body) = ask(&path, "ln=*&fn=*&hm=%2a97&in=*&reqsrc=auto").await;
    assert!(
        body.contains(r#"total="1""#) && body.contains("<ln>Voicemail (*97)</ln>"),
        "{body}"
    );
    assert!(!body.contains("Erika"), "{body}");
    let (_, body) = ask(&path, "ln=*&fn=*&hm=%2a%2a197&in=*&reqsrc=auto").await;
    assert!(
        body.contains(r#"total="1""#) && body.contains("<ln>Weber (**197)</ln><fn>Erika</fn>"),
        "{body}"
    );
    // A wrong key and a key for another MAC give no data.
    let (status, _) = ask("pb/7c2f80000001/0000000000000000", "ln=%2a").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let other = path.replace("7c2f80000001", "7c2f80000002");
    assert_eq!(ask(&other, "ln=%2a").await.0, StatusCode::NOT_FOUND);
    // The preview does not show the key.
    let key = path.rsplit('/').next().unwrap();
    let (_, preview) = admin
        .post(
            &format!("/api/v1/phones/{}/preview", phone["id"].as_str().unwrap()),
            json!({"mac":"7c2f80000001","name":"DECT","model":"gigaset-n670"}),
        )
        .await;
    assert!(!preview.to_string().contains(key), "{preview}");
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn internal_telephony_role_moves_the_mailbox_to_the_sip_account(db: PgPool) {
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let (_, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000001","name":"DECT","model":"gigaset-n670"}),
        )
        .await;
    let id = phone["id"].as_str().unwrap();
    let (_, ext) = admin
        .post(
            "/api/v1/extensions",
            json!({"number":"201","display_name":"Reception"}),
        )
        .await;
    let (_, device) = admin
        .post(
            &format!("/api/v1/extensions/{}/devices", ext["id"].as_str().unwrap()),
            json!({"name":"DECT","kind":"dect","phone_id":id}),
        )
        .await;
    let device_id = device["device_id"].as_str().unwrap();
    let handset_path = format!("/api/v1/phones/{id}/dect/handsets/{device_id}");
    let (status, _) = admin.put(&handset_path, json!({"ipui":"029e74a599"})).await;
    assert_eq!(status, StatusCode::OK);
    let (_, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(system["internal_telephony"], false);

    let role_path = format!("/api/v1/phones/{id}/dect/role");
    let (status, system) = admin
        .put(&role_path, json!({"internal_telephony":true}))
        .await;
    assert_eq!(status, StatusCode::OK, "{system}");
    assert_eq!(system["internal_telephony"], true);
    assert_eq!(system["max_handsets"], 8);
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE entity_type = 'dect_role'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(audited, 1);

    // A mailbox policy of the handset goes to its SIP account.
    let policy = json!({"base_firmware":"2.71.1","handsets":{"029e74a599":{"model":"S700H",
        "account":{"SipAccount.{ipui}.VoiceMailMailbox":"*98",
            "SipAccount.{ipui}.CallWaiting":"1"}}}});
    let (status, view) = admin
        .put(
            &format!("/api/v1/phones/{id}/gigaset"),
            json!({"revision":0,"policy":policy}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap(),
        info["password"].as_str().unwrap(),
    );
    let (status, xml) = prov_get(&router, "/provisioning/7c2f80000001.xml", creds).await;
    assert_eq!(status, StatusCode::OK, "{xml}");
    assert!(!xml.contains("SipAccount.029e74a599"), "{xml}");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let mailbox: Vec<_> = doc
        .descendants()
        .filter(|n| n.attribute("name") == Some("SipAccount.trunk_0000.VoiceMailMailbox"))
        .map(|n| n.attribute("value").unwrap())
        .collect();
    assert_eq!(mailbox, ["*98"]);

    // This role has one base station and accounts 1 to 8.
    let cells = json!({"cells":[
        {"mac":"7c2f80000001","role":"manager"},{"mac":"7c2f80000002","role":"base"}]});
    let cells_path = format!("/api/v1/phones/{id}/dect/cells");
    let (status, _) = admin.put(&cells_path, cells.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    sqlx::query("UPDATE devices SET account_index = 9 WHERE id = $1::uuid")
        .bind(device_id)
        .execute(&db)
        .await
        .unwrap();
    let (status, _) = admin.put(&handset_path, json!({"ipui":"029e74a599"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let standard = json!({"internal_telephony":false});
    let (status, _) = admin.put(&role_path, standard).await;
    assert_eq!(status, StatusCode::OK);
    let internal = json!({"internal_telephony":true});
    let (status, _) = admin.put(&role_path, internal).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = admin.put(&cells_path, cells).await;
    assert_eq!(status, StatusCode::OK);
    let (_, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(system["internal_telephony"], false);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn other_models_have_no_dect_system(db: PgPool) {
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let (_, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"805ec0aabbcc","name":"Desk","model":"t54w"}),
        )
        .await;
    let id = phone["id"].as_str().unwrap();
    assert_eq!(
        admin.get(&format!("/api/v1/phones/{id}/dect")).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap(),
        info["password"].as_str().unwrap(),
    );
    // A Yealink phone gets no Gigaset file.
    let (status, _) = prov_get(&router, "/provisioning/805EC0AABBCC.xml", creds).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn full_policy_handset_delivery_assets_and_redaction(db: PgPool) {
    use axum::http::Method;
    use http_body_util::BodyExt;
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let (_, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000111","name":"DECT","model":"gigaset-n670"}),
        )
        .await;
    let id = phone["id"].as_str().unwrap();
    let path = format!("/api/v1/phones/{id}/gigaset");
    let (_, ext) = admin
        .post(
            "/api/v1/extensions",
            json!({"number":"245","display_name":"Handset"}),
        )
        .await;
    let (_, device) = admin
        .post(
            &format!("/api/v1/extensions/{}/devices", ext["id"].as_str().unwrap()),
            json!({"name":"DECT","kind":"dect","phone_id":id}),
        )
        .await;
    let (status, h) = admin
        .put(
            &format!(
                "/api/v1/phones/{id}/dect/handsets/{}",
                device["device_id"].as_str().unwrap()
            ),
            json!({"ipui":"029e74a599"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{h}");
    let (status,defaults)=admin.put("/api/v1/gigaset/defaults",json!({"revision":0,"policy":{"handset_defaults":{"languages_value":"1","large_font_active":"1"}}})).await;
    assert_eq!(status, StatusCode::OK, "{defaults}");
    let (status,asset)=admin.post(&format!("{path}/assets"),json!({"name":"S700H.tar","kind":"firmware","model":"S700H","version":"12.4","content_base64":STANDARD.encode(b"0123456789")})).await;
    assert_eq!(status, StatusCode::OK, "{asset}");
    let asset_id = asset["id"].as_str().unwrap();
    let (_, initial) = admin.get(&path).await;
    assert_eq!(initial["revision"], 0);
    let policy = json!({"base_firmware":"2.71.1","base":{"WebUIAccounts.1.Password":"local-admin-secret","SipProvider.0.RegServerRefreshTimer":"240"},"handset_defaults":{"languages_value":"0"},"handsets":{"029e74a599":{"model":"S700H","firmware":"12.4","values":{"handset_earpiece_vol_value":"60","large_font_active":null,"feature_key_pin":"1947"},"provisioning_window":1,"suota_window":1}},"windows":[{"slot":1,"enabled":true,"name":"Settings & display","start":"03:10","days":["mon","fri"]}],"update_windows":[{"slot":1,"enabled":true,"name":"SUOTA","start":"03:20","days":["sat"],"duration":120,"asset_id":asset_id}]});
    let (status, view) = admin
        .put(&path, json!({"revision":0,"policy":policy}))
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["revision"], 1);
    assert!(!view.to_string().contains("local-admin-secret"));
    assert_eq!(
        view["policy"]["handsets"]["029e74a599"]["values"]["feature_key_pin"],
        "REDACTED"
    );
    let (status, unchanged) = admin
        .put(&path, json!({"revision":1,"policy":view["policy"]}))
        .await;
    assert_eq!(status, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["revision"], 1);
    let (status, _) = admin
        .put(&path, json!({"revision":0,"policy":view["policy"]}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, preview) = admin.post(&format!("{path}/preview"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert!(!preview.to_string().contains("local-admin-secret"));
    assert!(
        !preview
            .to_string()
            .contains(&talkops_core::gigaset::admin_password("local-admin-secret"))
    );
    assert!(
        preview["handsets"]["029e74a599"]
            .as_str()
            .unwrap()
            .contains("REDACTED")
    );
    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap(),
        info["password"].as_str().unwrap(),
    );
    let (status, xml) = prov_get(&router, "/provisioning/7c2f80000111.xml", creds).await;
    assert_eq!(status, StatusCode::OK, "{xml}");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let value = |name: &str| {
        doc.descendants()
            .find(|n| n.attribute("name") == Some(name))
            .and_then(|n| n.attribute("value"))
            .unwrap()
            .to_owned()
    };
    assert_eq!(value("SipProvider.0.RegServerRefreshTimer"), "240");
    assert_eq!(
        doc.descendants()
            .filter(|n| n.attribute("name") == Some("SipProvider.0.RegServerRefreshTimer"))
            .count(),
        1
    );
    assert_eq!(
        value("WebUIAccounts.1.Password"),
        talkops_core::gigaset::admin_password("local-admin-secret")
    );
    assert_eq!(value("hs.029e74a599.HsProvisioningId"), "1");
    assert_eq!(value("SipAccount.029e74a599.VoiceMailMailbox"), "*97");
    assert_eq!(value("SipAccount.029e74a599.VoiceMailActive"), "1");
    assert_eq!(value("hs.029e74a599.ShowMissedNetAM"), "1");
    assert_eq!(value("SipProvider.0.MWISubscription"), "1");
    let handset = value("HsProvisioning.1.Url").replace("%IPUI", "029e74a599");
    let handset = url::Url::parse(&handset).unwrap().path().to_owned();
    let res = raw(&router, Request::get(&handset).body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::OK);
    let body = body_string(res).await;
    assert!(body.contains("Gsdecthx"));
    assert!(body.contains(r#"name="languages_value" value="0""#));
    assert!(body.contains(r#"name="feature_key_pin" value="1947""#));
    assert!(!body.contains("large_font_active"));
    let package = url::Url::parse(&value("SuotaPackage.1.Url"))
        .unwrap()
        .path()
        .to_owned();
    for (range, expected) in [
        ("bytes=2-5", b"2345".as_slice()),
        ("bytes=-3", b"789".as_slice()),
        ("bytes=7-", b"789".as_slice()),
    ] {
        let res = raw(
            &router,
            Request::get(&package)
                .header(header::RANGE, range)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            res.into_body().collect().await.unwrap().to_bytes().as_ref(),
            expected
        );
    }
    let res = raw(
        &router,
        Request::builder()
            .method(Method::HEAD)
            .uri(&package)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_LENGTH], "10");
    assert!(
        res.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .is_empty()
    );
    for range in ["bytes=100-", "bytes=0-1,4-5", "bytes=-0", "garbage"] {
        let res = raw(
            &router,
            Request::get(&package)
                .header(header::RANGE, range)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }
    let bad = handset.replace("029e74a599.xml", "029e74a598.xml");
    assert_eq!(
        raw(&router, Request::get(bad).body(Body::empty()).unwrap())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let bad = handset.replace("/gs/7c2f80000111/", "/gs/7c2f80000112/");
    assert_eq!(
        raw(&router, Request::get(bad).body(Body::empty()).unwrap())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let mut parts: Vec<_> = handset.split('/').collect();
    parts[4] = "wrong-key";
    let bad = parts.join("/");
    assert_eq!(
        raw(&router, Request::get(bad).body(Body::empty()).unwrap())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let (status, _) = admin
        .call("DELETE", &format!("{path}/assets/{asset_id}"), None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, seen) = admin.get(&path).await;
    assert_eq!(seen["downloaded"]["handset:029e74a599"]["revision"], 1);
    assert!(
        seen["downloaded"]
            .get(format!("asset:{asset_id}"))
            .is_none()
    );
    // Manual SUOTA stays enabled without an automatic update window.
    let mut manual = seen["policy"].clone();
    manual["update_windows"] = json!([]);
    manual["handsets"]["029e74a599"]["suota_window"] = json!(255);
    let (status, manual) = admin
        .put(&path, json!({"revision":1,"policy":manual}))
        .await;
    assert_eq!(status, StatusCode::OK, "{manual}");
    let (_, xml) = prov_get(&router, "/provisioning/7c2f80000111.xml", creds).await;
    assert!(xml.contains(r#"name="DmGlobal.0.SuotaEnable" value="1""#));
    let mut next = manual["policy"].clone();
    next["windows"] = json!([]);
    next["update_windows"] = json!([]);
    next["handsets"] = json!({});
    let (status, v) = admin.put(&path, json!({"revision":2,"policy":next})).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (_, xml) = prov_get(&router, "/provisioning/7c2f80000111.xml", creds).await;
    assert!(xml.contains(r#"name="HsProvisioning.1.Enabled" value="0""#));
    assert!(xml.contains(r#"name="hs.029e74a599.HsProvisioningId" value="0""#));
    let (status, _) = admin
        .call("DELETE", &format!("{path}/assets/{asset_id}"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn maintenance_is_explicit_and_policy_boundaries_are_checked(db: PgPool) {
    let router = router(db.clone());
    let admin = setup_admin(&router).await;
    let (_, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000121","name":"Maintenance","model":"gigaset-n670"}),
        )
        .await;
    let id = phone["id"].as_str().unwrap();
    let path = format!("/api/v1/phones/{id}/gigaset");
    let network = json!({"mode":"static","address":"192.0.2.10","netmask":"255.255.255.0","gateway":"192.0.2.1","dns":["192.0.2.1"],"vlan":40,"priority":5});
    let policy = json!({"base_firmware":"2.71.1","network":network,"security_profiles":[{"name":"Factory certificate","certificate_path":"","key_path":"","key_password":"","services":["Sip"]}]});
    let (status, v) = admin
        .put(&path, json!({"revision":0,"policy":policy}))
        .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (_, preview) = admin.post(&format!("{path}/preview"), json!({})).await;
    assert!(!preview["base"].as_str().unwrap().contains("set_uci"));
    assert!(
        !preview["base"]
            .as_str()
            .unwrap()
            .contains("assign_security_profile")
    );
    let mut armed = v["policy"].clone();
    armed["maintenance_armed"] = json!(true);
    let (status, v) = admin.put(&path, json!({"revision":1,"policy":armed})).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (_, preview) = admin.post(&format!("{path}/preview"), json!({})).await;
    let xml = preview["base"].as_str().unwrap();
    assert!(xml.contains("set_uci"));
    assert!(xml.contains(r#"name="network.vlan.vid" value="40""#));
    assert!(xml.contains("assign_security_profile"));
    let mut done = v["policy"].clone();
    done["maintenance_armed"] = json!(false);
    let (status, v) = admin.put(&path, json!({"revision":2,"policy":done})).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    for input in [
        json!({"base":{"SipAccount.{ipui}.AuthPassword":"injected"}}),
        json!({"handsets":{"029e74a599":{"model":"S700H"}}}),
        json!({"base_firmware":"2.67","windows":[{"slot":1,"enabled":true,"name":"too old","start":"03:00","days":["mon"]}]}),
        json!({"base_firmware":"2.68","security_profiles":[{"name":"too old","certificate_path":"","key_path":"","services":["Sip"]}]}),
        json!({"ca_certificates":[uuid::Uuid::new_v4()]}),
    ] {
        let (status, error) = admin.put(&path, json!({"revision":3,"policy":input})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    }
    let (status, error) = admin
        .put(
            "/api/v1/gigaset/defaults",
            json!({"revision":0,"policy":{"network":network}}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    let (status,error)=admin.post(&format!("{path}/assets"),json!({"name":"bad.pem","kind":"certificate","model":"","version":"","content_base64":STANDARD.encode(b"-----BEGIN CERTIFICATE-----\nZHVtbXk=\n-----END CERTIFICATE-----")})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    let res = raw(&router, Request::get(&path).body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let log:String=sqlx::query_scalar("SELECT COALESCE(string_agg(details::text, ' '),'') FROM audit_log WHERE entity_type='gigaset_policy'").fetch_one(&db).await.unwrap();
    assert!(!log.contains("192.0.2.10"));
}

/// ADR 0062: two handsets of one base see different contacts.
#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn each_handset_has_its_own_ldap_phone_book(db: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = state(db.clone()).with_ldap_port(Some(port));
    talkops_api::phonebook_ldap::spawn(listener, state.clone());
    let router = talkops_api::app(state, None);
    let admin = setup_admin(&router).await;

    let mut sections = Vec::new();
    for name in ["Familie Zweig", "Werkstatt"] {
        let (status, s) = admin
            .post("/api/v1/phonebook-sections", json!({"name": name}))
            .await;
        assert!(status.is_success(), "{s}");
        sections.push(s["id"].clone());
    }
    for contact in [
        json!({"first_name":"Oma","last_name":"Zweig","phone_mobile":"+491711234567",
            "section_id":sections[0]}),
        json!({"name":"Hebebühne Service","phone_work":"+4989555123","section_id":sections[1]}),
        json!({"name":"Arzt","phone_work":"+4989555999"}),
    ] {
        let (status, c) = admin.post("/api/v1/contacts", contact).await;
        assert!(status.is_success(), "{c}");
    }
    let (_, phone) = admin
        .post(
            "/api/v1/phones",
            json!({"mac":"7c2f80000001","name":"DECT","model":"gigaset-n670",
                "phonebook_sections":[sections[1]]}),
        )
        .await;
    let id = phone["id"].as_str().unwrap();
    let mut handsets = Vec::new();
    for (number, ipui) in [("201", "029e74a599"), ("202", "02b6ec8aa5")] {
        let (_, ext) = admin
            .post(
                "/api/v1/extensions",
                json!({"number":number,"display_name":number}),
            )
            .await;
        let (_, device) = admin
            .post(
                &format!("/api/v1/extensions/{}/devices", ext["id"].as_str().unwrap()),
                json!({"name":"DECT","kind":"dect","phone_id":id}),
            )
            .await;
        let path = format!(
            "/api/v1/phones/{id}/dect/handsets/{}",
            device["device_id"].as_str().unwrap()
        );
        let (status, h) = admin.put(&path, json!({"ipui":ipui})).await;
        assert_eq!(status, StatusCode::OK, "{h}");
        handsets.push(path);
    }
    let changed = "SELECT updated_at::text FROM dect_handsets WHERE ipui = '029e74a599'";
    let before: String = sqlx::query_scalar(changed).fetch_one(&db).await.unwrap();
    let book = format!("{}/phonebook", handsets[0]);
    let (status, saved) = admin
        .put(
            &book,
            json!({"sections":[sections[0]],"name":" Familie Zweig "}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["name"], "Familie Zweig");
    // The registration window of the base must not open.
    let after: String = sqlx::query_scalar(changed).fetch_one(&db).await.unwrap();
    assert_eq!(before, after);
    for invalid in [
        json!({"sections":[uuid::Uuid::new_v4()]}),
        json!({"name":"x".repeat(21)}),
    ] {
        let (status, _) = admin.put(&book, invalid).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    let (_, info) = admin.get("/api/v1/provisioning").await;
    let creds = (
        info["username"].as_str().unwrap(),
        info["password"].as_str().unwrap(),
    );
    let file = async || {
        let (status, xml) = prov_get(&router, "/provisioning/7c2f80000001.xml", creds).await;
        assert_eq!(status, StatusCode::OK, "{xml}");
        xml
    };
    let value = |xml: &str, name: &str| {
        roxmltree::Document::parse(xml)
            .unwrap()
            .descendants()
            .find(|n| n.attribute("name") == Some(name))
            .map(|n| n.attribute("value").unwrap().to_owned())
    };
    assert!(!file().await.contains("LDAP"));
    let url = format!("ldap://127.0.0.1:{port}");
    let secret = |ipui: &str| talkops_api::phonebook_ldap::password(creds.1, ipui);
    let bind = async |user: &str, password: &str| {
        let (conn, mut ldap) = ldap3::LdapConnAsync::new(&url).await.unwrap();
        ldap3::drive!(conn);
        let code = ldap.simple_bind(user, password).await.unwrap().rc;
        (ldap, code)
    };
    // Off: a valid password gives no access.
    let (_, code) = bind("hs-029e74a599", &secret("029e74a599")).await;
    assert_eq!(code, 49);

    let (status, system) = admin
        .put(
            &format!("/api/v1/phones/{id}/dect/phonebooks"),
            json!({"per_handset":true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{system}");
    assert_eq!(system["handset_phonebooks"], true);
    let xml = file().await;
    assert_eq!(value(&xml, "LDAPDir.1.DirName").unwrap(), "Familie Zweig");
    assert_eq!(
        value(&xml, "LDAPDir.0.ServerPort").unwrap(),
        port.to_string()
    );
    assert_eq!(value(&xml, "Netdir.21.Activated").unwrap(), "0");

    let names = async |ldap: &mut ldap3::Ldap, filter: &str| {
        let result = ldap
            .search(
                "dc=talkops",
                ldap3::Scope::Subtree,
                filter,
                vec!["displayName", "mobile"],
            )
            .await
            .unwrap();
        result
            .0
            .into_iter()
            .map(|e| ldap3::SearchEntry::construct(e).attrs["displayName"][0].clone())
            .collect::<Vec<_>>()
    };
    // The credentials of the file work; the contacts depend on the handset.
    let login = |ipui: &str| {
        (
            value(&xml, &format!("hs.{ipui}.LDAPUsername")).unwrap(),
            value(&xml, &format!("hs.{ipui}.LDAPPassword")).unwrap(),
        )
    };
    let (user, password) = login("029e74a599");
    let (mut family, code) = bind(&user, &password).await;
    assert_eq!(code, 0);
    assert_eq!(
        names(&mut family, "(objectClass=*)").await,
        ["Arzt", "Zweig, Oma"]
    );
    let lookup = "(|(telephoneNumber=01711234567)(mobile=01711234567)(homePhone=01711234567))";
    assert_eq!(names(&mut family, lookup).await, ["Zweig, Oma"]);
    assert!(names(&mut family, "(cn=hebe*)").await.is_empty());
    // Without its own sections the handset uses those of the base.
    let (user, password) = login("02b6ec8aa5");
    let (mut workshop, code) = bind(&user, &password).await;
    assert_eq!(code, 0);
    assert_eq!(
        names(&mut workshop, "(|(cn=*)(sn=*))").await,
        ["Arzt", "Service, Hebebühne"]
    );
    assert!(names(&mut workshop, lookup).await.is_empty());

    // Size limit and paged results.
    let (found, res) = {
        let ldap3::SearchResult(found, res) = family
            .with_search_options(ldap3::SearchOptions::new().sizelimit(1))
            .search("dc=talkops", ldap3::Scope::Subtree, "(cn=*)", vec!["cn"])
            .await
            .unwrap();
        (found.len(), res.rc)
    };
    assert_eq!((found, res), (1, 4));
    let mut pages = family
        .streaming_search_with(
            ldap3::adapters::PagedResults::new(1),
            "dc=talkops",
            ldap3::Scope::Subtree,
            "(cn=*)",
            vec!["cn"],
        )
        .await
        .unwrap();
    let mut count = 0;
    while pages.next().await.unwrap().is_some() {
        count += 1;
    }
    assert_eq!(count, 2);

    // Changed sections apply without a new login; nobody can write.
    let (status, _) = admin.put(&book, json!({"sections":[]})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&mut family, "(cn=*)").await, ["Arzt"]);
    assert_eq!(family.delete("dc=talkops").await.unwrap().rc, 53);

    // Password of another handset, unknown handset, anonymous access.
    for user in ["hs-029e74a599", "hs-0200000000", "admin"] {
        let (_, code) = bind(user, &secret("02b6ec8aa5")).await;
        assert_eq!(code, 49, "{user}");
    }
    let (mut anonymous, code) = bind("", "").await;
    assert_eq!(code, 0);
    let ldap3::SearchResult(found, res) = anonymous
        .search("dc=talkops", ldap3::Scope::Subtree, "(cn=*)", vec!["cn"])
        .await
        .unwrap();
    assert_eq!((found.len(), res.rc), (0, 50));

    // A deleted section disappears from the handset data.
    admin.put(&book, json!({"sections":[sections[0]]})).await;
    let (status, _) = admin
        .call(
            "DELETE",
            &format!(
                "/api/v1/phonebook-sections/{}",
                sections[0].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert!(status.is_success());
    let (_, system) = admin.get(&format!("/api/v1/phones/{id}/dect")).await;
    assert_eq!(system["handsets"][0]["phonebook"]["sections"], json!([]));

    // Off again: open connections lose the access, the base gets a reset.
    let (status, _) = admin
        .put(
            &format!("/api/v1/phones/{id}/dect/phonebooks"),
            json!({"per_handset":false}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(names(&mut family, "(cn=*)").await.is_empty());
    let xml = file().await;
    assert_eq!(value(&xml, "Netdir.0.Activated").unwrap(), "0");
    assert_eq!(value(&xml, "Netdir.21.Activated").unwrap(), "1");
}
