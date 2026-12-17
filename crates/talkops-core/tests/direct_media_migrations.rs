//! Upgrade paths from the deployed dm2 image and from regular 1.8.24.

use std::borrow::Cow;

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use talkops_core::db::{MIGRATOR, migrate};
use uuid::Uuid;

const DIRECT_MEDIA: i64 = 20261205000001;
const DECT: i64 = 20261216000001;
const DEPLOYED_CHECKSUM: &str = "9f9dadb9736ded2fd325d8979b28584070d25b9acba3b4faaa211b7fd7a6f9cba0af694eb4bfbb3ee7c238fe44fcd555";

fn history(keep: impl Fn(i64) -> bool) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MIGRATOR
                .iter()
                .filter(|m| keep(m.version))
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

async fn station(pool: &PgPool) -> Uuid {
    let tenant = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
    let extension: Uuid = sqlx::query_scalar(
        "INSERT INTO extensions (tenant_id, number, display_name) VALUES ($1, '8000', 'Door') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO door_stations (tenant_id, name, extension_id) VALUES ($1, 'Door', $2) RETURNING id",
    )
    .bind(tenant)
    .bind(extension)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[test]
fn migration_matches_the_deployed_dm2_checksum() {
    let migration = MIGRATOR.iter().find(|m| m.version == DIRECT_MEDIA).unwrap();
    assert_eq!(hex::encode(&migration.checksum), DEPLOYED_CHECKSUM);
    assert_eq!(migration.description, "door direct media");
}

#[sqlx::test(migrations = false)]
async fn upgrade_from_dm2_preserves_direct_media(pool: PgPool) {
    history(|v| v < DECT).run(&pool).await.unwrap();
    let door = station(&pool).await;
    sqlx::query("UPDATE door_stations SET direct_media = true WHERE id = $1")
        .bind(door)
        .execute(&pool)
        .await
        .unwrap();
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    let enabled: bool = sqlx::query_scalar("SELECT direct_media FROM door_stations WHERE id = $1")
        .bind(door)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(enabled);
    let dect: Option<String> = sqlx::query_scalar("SELECT to_regclass('dect_cells')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(dect.as_deref(), Some("dect_cells"));
}

#[sqlx::test(migrations = false)]
async fn upgrade_from_regular_24_applies_the_older_missing_migration(pool: PgPool) {
    history(|v| v != DIRECT_MEDIA).run(&pool).await.unwrap();
    let door = station(&pool).await;
    migrate(&pool).await.unwrap();
    let enabled: bool = sqlx::query_scalar("SELECT direct_media FROM door_stations WHERE id = $1")
        .bind(door)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!enabled, "regular installations keep server-mediated media");
}
