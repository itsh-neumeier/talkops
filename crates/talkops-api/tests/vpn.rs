//! VPN connections (ADR 0056): roles, import, audit without keys, and the
//! exchange with a fake network service on a real socket.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use talkops_api::app;
use talkops_api::vpn::VpnService;
use talkops_net::proto::{Request, Response, State, Status};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use uuid::Uuid;

// Test values only: 32 equal bytes.
const KEY_A: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
const KEY_B: &str = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";
const URL: &str = "/api/v1/vpn-connections";

fn input(name: &str, address: &str) -> Value {
    json!({"name": name, "endpoint": "vpn.example.com:51820", "peer_public_key": KEY_B,
        "private_key": KEY_A, "local_address": address})
}

/// Records the requests and reports each applied connection as ready.
fn fake_service(path: &Path) -> Arc<Mutex<Vec<Request>>> {
    let listener = tokio::net::UnixListener::bind(path).unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let requests = log.clone();
    tokio::spawn(async move {
        let mut ids: Vec<Uuid> = Vec::new();
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut line = String::new();
            BufReader::new(&mut stream)
                .read_line(&mut line)
                .await
                .unwrap();
            let request: Request = serde_json::from_str(&line).unwrap();
            if let Request::Apply { connections } = &request {
                ids = connections.iter().map(|c| c.id).collect();
            }
            requests.lock().unwrap().push(request);
            let response = Response {
                error: None,
                configured: true,
                connections: ids
                    .iter()
                    .map(|id| Status {
                        id: *id,
                        state: State::Ready,
                        endpoint: Some("203.0.113.1:51820".into()),
                        handshake_age_secs: Some(5),
                        rx_bytes: 1,
                        tx_bytes: 2,
                        public_address: Some([203, 0, 113, 20].into()),
                        check_age_secs: Some(1),
                        error: None,
                    })
                    .collect(),
            };
            let text = serde_json::to_vec(&response).unwrap();
            stream.write_all(&text).await.unwrap();
        }
    });
    log
}

#[sqlx::test(migrations = "../../migrations")]
async fn manages_connections_without_the_service(db: PgPool) {
    let mut state = state(db.clone());
    state.vpn = VpnService::new(Path::new("/nonexistent/net.sock"));
    let admin = setup_admin(&app(state, None)).await;

    let (status, a) = admin.post(URL, input("A", "10.77.0.2")).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    let url = format!("{URL}/{}", a["id"].as_str().unwrap());
    let (status, _) = admin.post(URL, input("B", "10.77.0.2")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = admin.post(URL, input("B", "8.8.8.8")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, list) = admin.get(URL).await;
    assert_eq!(list["service_available"], false);
    assert_eq!(list["connections"][0]["status"]["state"], "unknown");
    let (status, _) = admin.post(&format!("{url}/check"), json!({})).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    let mut change = input("A", "10.77.0.2");
    change["private_key"] = Value::Null;
    change["enabled"] = json!(false);
    let (status, _) = admin.put(&url, change).await;
    assert_eq!(status, StatusCode::OK);
    let (_, one) = admin.get(&url).await;
    assert_eq!(one["status"]["state"], "disabled");

    let (status, _) = admin.call("DELETE", &url, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(admin.get(&url).await.0, StatusCode::NOT_FOUND);

    let audit: Vec<(String, Value)> = sqlx::query_as(
        "SELECT action, details FROM audit_log WHERE entity_type = 'vpn_connection' ORDER BY id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    let actions: Vec<_> = audit.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(actions, ["create", "update", "delete"]);
    assert_eq!(audit[1].1["keys_changed"], false);
    let text = format!("{audit:?}{list}{one}{a}");
    assert!(!text.contains(KEY_A) && !text.contains("private_key"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn imports_a_client_configuration(db: PgPool) {
    let admin = setup_admin(&router(db)).await;
    let url = format!("{URL}/import");
    let config = format!(
        "[Interface]\nPrivateKey = {KEY_A}\nAddress = 10.77.0.2/32\nDNS = 10.77.0.1\n\
         [Peer]\nPublicKey = {KEY_B}\nAllowedIPs = 0.0.0.0/0\nEndpoint = 203.0.113.1:51820\n"
    );
    let hook = format!("{config}PostUp = reboot\n");
    let (status, err) = admin.post(&url, json!({"name": "A", "config": hook})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!err.to_string().contains("reboot"));
    let (status, a) = admin
        .post(&url, json!({"name": "A", "config": config}))
        .await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert_eq!(a["notes"], json!(["dns_ignored"]));
    assert_eq!(a["local_address"], "10.77.0.2");
    assert!(!a.to_string().contains(KEY_A));
}

#[sqlx::test(migrations = "../../migrations")]
async fn checks_the_roles(db: PgPool) {
    let router = router(db);
    let admin = setup_admin(&router).await;
    let (_, a) = admin.post(URL, input("A", "10.77.0.2")).await;
    let url = format!("{URL}/{}", a["id"].as_str().unwrap());
    for (role, view) in [
        ("operator", StatusCode::OK),
        ("user", StatusCode::FORBIDDEN),
    ] {
        let (status, body) = admin
            .post(
                "/api/v1/users",
                json!({"username": role, "display_name": role, "password": "correct-horse", "role": role}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let client = login(&router, role, "correct-horse").await.unwrap();
        assert_eq!(client.get(URL).await.0, view);
        assert_eq!(client.get(&url).await.0, view);
        let body = input("B", "10.77.0.3");
        let import = json!({"name": "B", "config": ""});
        let results = [
            client.post(URL, body.clone()).await.0,
            client.put(&url, body).await.0,
            client.post(&format!("{URL}/import"), import).await.0,
            client.post(&format!("{url}/check"), json!({})).await.0,
            client.call("DELETE", &url, None).await.0,
        ];
        assert_eq!(results, [StatusCode::FORBIDDEN; 5]);
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn sends_the_list_to_the_service(db: PgPool) {
    let dir = std::env::temp_dir().join(format!("talkops-vpn-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let log = fake_service(&dir.join("net.sock"));
    let mut state = state(db.clone());
    state.vpn = VpnService::new(&dir.join("net.sock"));
    let admin = setup_admin(&app(state.clone(), None)).await;
    let (_, a) = admin.post(URL, input("A", "10.77.0.2")).await;
    let mut off = input("B", "10.77.0.3");
    off["enabled"] = json!(false);
    admin.post(URL, off).await;

    let id = a["id"].as_str().unwrap();
    let (status, check) = admin.post(&format!("{URL}/{id}/check"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{check}");
    assert_eq!(check["state"], "ready");
    assert_eq!(check["public_address"], "203.0.113.20");
    {
        let log = log.lock().unwrap();
        let Request::Apply { connections } = &log[0] else {
            panic!("{log:?}");
        };
        // Only the enabled connection, with the decrypted key.
        assert_eq!(connections.len(), 1);
        assert_eq!(connections[0].private_key.as_str(), KEY_A);
        assert!(matches!(log[1], Request::Check { .. }));
    }
    let (_, list) = admin.get(URL).await;
    assert_eq!(list["service_available"], true);
    assert_eq!(list["connections"][0]["status"]["state"], "ready");
    assert_eq!(list["connections"][1]["status"]["state"], "disabled");

    // A key error must not send a shorter list: that would remove tunnels.
    let before = log.lock().unwrap().len();
    let wrong = talkops_core::crypto::SecretBox::from_hex(&"ff".repeat(32)).unwrap();
    assert!(state.vpn.sync(&db, &wrong).await.is_err());
    assert_eq!(log.lock().unwrap().len(), before);
    std::fs::remove_dir_all(dir).unwrap();
}
