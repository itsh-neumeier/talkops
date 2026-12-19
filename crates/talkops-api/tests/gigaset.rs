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
        .split(r#"XMLDir.1.ServerURL" value=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .map(|url| url.replace("&#x2f;", "/"))
        .and_then(|url| url.split_once("/provisioning/").map(|p| p.1.to_owned()))
        .unwrap();
    assert!(path.starts_with("pb/7c2f80000001/"), "{path}");
    let contacts_path = path.clone();
    let path = path.strip_suffix("/c").unwrap().to_owned();
    let internal_path = format!("{path}/i");
    assert!(file.contains("XMLDir.0.ServerURL"));
    let ask = async |path: &str, query: &str| {
        // The base sends no credentials: the key in the URL admits it.
        let uri = format!("/provisioning/{path}?command=get%5flist&type=pb&{query}");
        let res = raw(&router, Request::get(uri).body(Body::empty()).unwrap()).await;
        (res.status(), body_string(res).await)
    };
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
        assert!(lookup.contains("<ln>Müller</ln><fn>Zoe</fn>"), "{lookup}");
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
    assert!(body.contains("<ln>Müller</ln><fn>Zoe</fn>"), "{body}");
    let (_, body) = ask(&path, "ln=*&fn=*&hm=%2a97&in=*&reqsrc=auto").await;
    assert!(
        body.contains(r#"total="1""#) && body.contains("<ln>Voicemail</ln>"),
        "{body}"
    );
    assert!(!body.contains("Erika"), "{body}");
    let (_, body) = ask(&path, "ln=*&fn=*&hm=%2a%2a197&in=*&reqsrc=auto").await;
    assert!(
        body.contains(r#"total="1""#) && body.contains("<ln>Weber</ln><fn>Erika</fn>"),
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
