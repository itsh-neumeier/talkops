//! Storage of WireGuard connections (ADR 0056).

use sqlx::PgPool;
use talkops_core::crypto::SecretBox;
use talkops_core::error::CoreError;
use talkops_core::tenant::TenantId;
use talkops_core::vpn::{self, VpnInput};
use uuid::Uuid;

const T: TenantId = TenantId::DEFAULT;
const SECRET: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const KEY_A: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
const KEY_B: &str = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";

fn input(name: &str, address: &str) -> VpnInput {
    VpnInput {
        name: name.into(),
        enabled: true,
        endpoint: "vpn.example.com:51820".into(),
        peer_public_key: KEY_B.into(),
        private_key: Some(KEY_A.into()),
        preshared_key: Some(KEY_B.into()),
        local_address: address.into(),
        mtu: 1432,
        keepalive: 25,
        provider_networks: vec!["217.0.1.2/16".into(), "217.0.0.0/16".into()],
        stun_server: "stun.example.com:3478".into(),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn stores_changes_and_lists(pool: PgPool) {
    let secrets = SecretBox::from_hex(SECRET).unwrap();
    let a = vpn::create(&pool, T, &secrets, input("A", "10.77.0.2"))
        .await
        .unwrap();
    assert!(a.has_preshared_key);
    assert_eq!(a.provider_networks, ["217.0.0.0/16"]);
    let stored: String =
        sqlx::query_scalar("SELECT private_key_enc || preshared_key_enc FROM vpn_connections")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!stored.contains(KEY_A) && !stored.contains(KEY_B));

    // Name and address are unique.
    for other in [input("a", "10.77.0.3"), input("B", "10.77.0.2")] {
        let err = vpn::create(&pool, T, &secrets, other).await.unwrap_err();
        assert!(matches!(err, CoreError::Conflict(_)));
    }
    let mut no_key = input("B", "10.77.0.3");
    no_key.private_key = None;
    assert!(vpn::create(&pool, T, &secrets, no_key).await.is_err());

    // Without new keys the stored keys stay.
    let mut change = input("A2", "10.77.0.9");
    change.private_key = Some(String::new());
    change.preshared_key = None;
    let a = vpn::update(&pool, T, &secrets, a.id, change.clone())
        .await
        .unwrap();
    assert_eq!(
        (a.name.as_str(), a.local_address.as_str()),
        ("A2", "10.77.0.9")
    );
    let active = vpn::active(&pool, &secrets).await.unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].private_key.as_str(), KEY_A);
    assert!(active[0].preshared_key.is_some() && active[0].validate().is_ok());

    // An empty text removes the preshared key.
    change.preshared_key = Some(String::new());
    change.enabled = false;
    let a = vpn::update(&pool, T, &secrets, a.id, change).await.unwrap();
    assert!(!a.has_preshared_key);
    assert!(vpn::active(&pool, &secrets).await.unwrap().is_empty());
    assert_eq!(vpn::list(&pool, T).await.unwrap().len(), 1);

    vpn::delete(&pool, T, a.id).await.unwrap();
    assert!(matches!(
        vpn::get(&pool, T, a.id).await,
        Err(CoreError::NotFound)
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn other_tenants_have_no_access(pool: PgPool) {
    let secrets = SecretBox::from_hex(SECRET).unwrap();
    let a = vpn::create(&pool, T, &secrets, input("A", "10.77.0.2"))
        .await
        .unwrap();
    let other = TenantId(Uuid::new_v4());
    assert!(vpn::list(&pool, other).await.unwrap().is_empty());
    assert!(vpn::get(&pool, other, a.id).await.is_err());
    assert!(
        vpn::update(&pool, other, &secrets, a.id, input("X", "10.77.0.4"))
            .await
            .is_err()
    );
    assert!(vpn::delete(&pool, other, a.id).await.is_err());
    assert_eq!(vpn::get(&pool, T, a.id).await.unwrap().name, "A");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_key_error_stops_the_full_list(pool: PgPool) {
    let secrets = SecretBox::from_hex(SECRET).unwrap();
    vpn::create(&pool, T, &secrets, input("A", "10.77.0.2"))
        .await
        .unwrap();
    let wrong = SecretBox::from_hex(&SECRET.replace("00", "ff")).unwrap();
    assert!(vpn::active(&pool, &wrong).await.is_err());
}
