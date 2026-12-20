use serde_json::json;
use sqlx::PgPool;
use talkops_core::{
    crypto::SecretBox,
    error::CoreError,
    gigaset::*,
    phones::{self, PhoneInput},
    tenant::TenantId,
};
use uuid::Uuid;
const T: TenantId = TenantId::DEFAULT;
const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
async fn phone(db: &PgPool, mac: &str) -> Uuid {
    phones::create(
        db,
        T,
        &PhoneInput {
            mac: mac.into(),
            model: "gigaset-n670".into(),
            name: "DECT".into(),
            line_keys: json!([]),
            ringtone_id: None,
            wallpaper_id: None,
            phonebook_sections: vec![],
            settings: json!({}),
            provisioning: None,
        },
    )
    .await
    .unwrap()
    .id
}
#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn sealed_policy_revisions_and_scoped_delivery(db: PgPool) {
    let secrets = SecretBox::from_hex(KEY).unwrap();
    let id = phone(&db, "7c2f80000101").await;
    assert_eq!(get(&db, &secrets, T, Some(id)).await.unwrap().revision, 0);
    let value = json!({"base":{"WebUIAccounts.1.Password":"not-in-database"}});
    let row = save(&db, &secrets, T, Some(id), 0, &value).await.unwrap();
    assert_eq!(row.revision, 1);
    assert_eq!(
        save(&db, &secrets, T, Some(id), 1, &value)
            .await
            .unwrap()
            .revision,
        1
    );
    assert!(matches!(
        save(&db, &secrets, T, Some(id), 0, &value).await,
        Err(CoreError::Conflict(_))
    ));
    let enc: String =
        sqlx::query_scalar("SELECT policy_enc FROM gigaset_policies WHERE phone_id=$1")
            .bind(id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(!enc.contains("not-in-database"));
    record_download(&db, T, id, "base", 1, 2).await.unwrap();
    assert_eq!(
        get(&db, &secrets, T, Some(id)).await.unwrap().downloaded["base"]["defaults_revision"],
        2
    );
    let updated = json!({"base":{"WebUIAccounts.1.Password":"changed-secret"}});
    save(&db, &secrets, T, Some(id), 1, &updated).await.unwrap();
    record_download(&db, T, id, "base", 1, 99).await.unwrap();
    let row = get(&db, &secrets, T, Some(id)).await.unwrap();
    assert_eq!(row.revision, 2);
    assert_eq!(row.downloaded["base"]["defaults_revision"], 2);
    save(
        &db,
        &secrets,
        T,
        None,
        0,
        &json!({"handset_defaults":{"languages_value":"0"}}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, &secrets, T, None).await.unwrap().revision, 1);
    let other = TenantId(Uuid::new_v4());
    assert_eq!(
        get(&db, &secrets, other, Some(id)).await.unwrap().revision,
        0
    );
    assert!(
        save(&db, &secrets, other, Some(id), 0, &value)
            .await
            .is_err()
    );
}
#[sqlx::test(migrator = "talkops_core::db::MIGRATOR")]
async fn assets_encryption_ownership_and_lifecycle(db: PgPool) {
    let secrets = SecretBox::from_hex(KEY).unwrap();
    let a = phone(&db, "7c2f80000102").await;
    let b = phone(&db, "7c2f80000103").await;
    let row = add_asset(
        &db,
        &secrets,
        T,
        a,
        NewAsset {
            name: "firmware.tar",
            kind: "firmware",
            model: "S700H",
            version: "12",
            bytes: b"firmware-example",
        },
    )
    .await
    .unwrap();
    assert_eq!(assets(&db, T, a).await.unwrap().len(), 1);
    assert!(assets(&db, T, b).await.unwrap().is_empty());
    assert_eq!(
        asset_bytes(&db, &secrets, T, a, row.id).await.unwrap(),
        b"firmware-example"
    );
    assert!(matches!(
        asset_bytes(&db, &secrets, T, b, row.id).await,
        Err(CoreError::NotFound)
    ));
    assert!(delete_asset(&db, &secrets, T, b, row.id).await.is_err());
    let enc: String = sqlx::query_scalar("SELECT content_enc FROM gigaset_assets WHERE id=$1")
        .bind(row.id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(enc.starts_with("v1:"));
    assert!(
        add_asset(
            &db,
            &secrets,
            T,
            a,
            NewAsset {
                name: "key",
                kind: "private_key",
                model: "",
                version: "",
                bytes: b"plaintext"
            }
        )
        .await
        .is_err()
    );
    assert!(
        add_asset(
            &db,
            &secrets,
            T,
            a,
            NewAsset {
                name: "empty",
                kind: "firmware",
                model: "",
                version: "",
                bytes: b""
            }
        )
        .await
        .is_err()
    );
    save(
        &db,
        &secrets,
        T,
        Some(a),
        0,
        &json!({"update_windows":[{"asset_id":row.id}]}),
    )
    .await
    .unwrap();
    assert!(delete_asset(&db, &secrets, T, a, row.id).await.is_err());
    assert!(
        save(
            &db,
            &secrets,
            T,
            Some(b),
            0,
            &json!({"update_windows":[{"asset_id":row.id}]})
        )
        .await
        .is_err()
    );
    save(&db, &secrets, T, Some(a), 1, &json!({}))
        .await
        .unwrap();
    delete_asset(&db, &secrets, T, a, row.id).await.unwrap();
    assert!(assets(&db, T, a).await.unwrap().is_empty());
    assert!(delete_asset(&db, &secrets, T, a, row.id).await.is_err());
    assert_eq!(
        admin_password("password"),
        "5baa61e4c9b93f3f0682250b6cf8331b7ee68fd8"
    );
}
