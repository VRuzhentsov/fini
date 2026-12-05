//! Tests that are about one migration in particular.
//!
//! Kept out of `db.service.rs`, which is the service for opening and using
//! the database and should not accumulate knowledge of which migrations
//! exist. This file is a test submodule of `db` in its folder.
//! A migration's test belongs beside the other migrations' tests, not
//! inside the code that happens to run them.
//!
//! Worth testing here: a migration that carries *logic* -- a backfill, a
//! transform, defaults derived from what was there before. Getting one of
//! those wrong is invisible until a real person upgrades, and their data
//! is not recoverable afterwards. A migration that only adds a column has
//! nothing of ours to check.

use diesel::migration::MigrationSource;
use diesel::prelude::*;
use diesel::sqlite::Sqlite;
use diesel_migrations::MigrationHarness;
use std::path::Path;

use crate::schema::channels;
use crate::services::db::{temp_db_path, MIGRATIONS};

/// Open a real prior-version SQL database (docs/db.md, Migration tests).
/// The SQL subset ends before the separate version 32 space-doc import.
/// Each test selects its old schema directly, without a startup rollback.
pub(super) fn open_prior_db(path: &Path, version: &str) -> SqliteConnection {
    let mut conn = SqliteConnection::establish(path.to_str().expect("UTF-8 test path"))
        .expect("open the prior-version database");
    let mut migrations =
        <_ as MigrationSource<Sqlite>>::migrations(&MIGRATIONS).expect("read the SQL migrations");
    migrations.retain(|migration| migration.name().version().to_string().as_str() <= version);
    migrations.sort_by(|a, b| a.name().version().cmp(&b.name().version()));
    assert_eq!(
        migrations
            .last()
            .expect("a prior migration")
            .name()
            .version()
            .to_string(),
        version,
        "the requested prior schema exists"
    );
    assert!(
        conn.applied_migrations()
            .expect("initialize the migration table")
            .is_empty(),
        "the prior-version database starts empty"
    );
    conn.run_migrations(&migrations)
        .expect("create the prior-version schema");
    super::set_pragmas(&mut conn).expect("set test connection pragmas");
    conn
}

/// Migration 25 (ADR-0008 D14) turns every unlinked channel back into an
/// absent one and keeps every other channel exactly as it was.
///
/// The damage to guard against is the reverse: deleting a working channel
/// takes it away from a pair in the field on first launch.
#[test]
fn hard_unlink_migration_drops_only_unlinked_channels() {
    let db_path = temp_db_path("hard-unlink-drops-only-unlinked");
    let mut conn = open_prior_db(&db_path, "00000000000024");

    diesel::sql_query(
        "INSERT INTO paired_devices (peer_device_id, display_name, paired_at, pair_state)
         VALUES ('upgraded-pair', 'Phone', '2026-01-01T00:00:00Z', 'paired')",
    )
    .execute(&mut conn)
    .expect("seed a pair");
    diesel::sql_query(
        "INSERT INTO channels (device_id, channel_kind, enabled, is_primary, address, configured_at, unlinked_at)
         VALUES ('upgraded-pair', 'network', 1, 1, NULL, '2026-01-01T00:00:00Z', NULL),
                ('upgraded-pair', 'bluetooth', 0, 0, NULL, '2026-01-01T00:00:00Z', '2026-02-01T00:00:00Z')",
    )
    .execute(&mut conn)
    .expect("seed a linked and an unlinked channel");

    conn.run_pending_migrations(MIGRATIONS)
        .expect("upgrade a database that had a tombstoned channel");

    let rows: Vec<(String, bool, bool)> = channels::table
        .select((
            channels::channel_kind,
            channels::enabled,
            channels::is_primary,
        ))
        .load(&mut conn)
        .expect("load the upgraded channels");
    assert_eq!(
        rows,
        vec![("network".to_string(), true, true)],
        "the linked channel survives untouched, its primary choice included; the unlinked one is gone"
    );

    let _ = std::fs::remove_file(db_path);
}

/// Migration 26 (ADR-0008 D14): frames kept for a peer go with the pairing.
/// Without the cascade, a pair unpaired and paired again would receive the
/// old pairing's unlinks and sync ends.
#[test]
fn kept_peer_frames_go_with_the_pairing() {
    let db_path = temp_db_path("control-outbox-cascade");
    let mut conn = open_prior_db(&db_path, "00000000000025");
    diesel::sql_query(
        "INSERT INTO paired_devices (peer_device_id, display_name, paired_at, pair_state)
         VALUES ('upgraded-pair', 'Phone', '2026-01-01T00:00:00Z', 'paired')",
    )
    .execute(&mut conn)
    .expect("seed a pair");
    conn.run_pending_migrations(MIGRATIONS)
        .expect("upgrade to the control outbox");

    diesel::sql_query(
        "INSERT INTO peer_control_outbox (peer_device_id, frame_type, subject, frame, created_at)
         VALUES ('upgraded-pair', 'channel_unlinked', 'bluetooth', '{}', '2026-01-01T00:00:00Z')",
    )
    .execute(&mut conn)
    .expect("keep a frame for the pair");
    diesel::sql_query("DELETE FROM paired_devices WHERE peer_device_id = 'upgraded-pair'")
        .execute(&mut conn)
        .expect("unpair");

    let left: i64 = crate::schema::peer_control_outbox::table
        .count()
        .get_result(&mut conn)
        .expect("count kept frames");
    assert_eq!(left, 0, "unpairing drops what was kept for the pair");

    let _ = std::fs::remove_file(db_path);
}

/// Migration 27 (ADR-0009 D8): a pair made before keys existed keeps its
/// row, with no key pinned, so it is recognised and paired again rather than
/// trusted with whatever key connects first.
#[test]
fn a_pair_from_before_keys_upgrades_with_no_key_pinned() {
    let db_path = temp_db_path("endpoint-id-upgrade");
    let mut conn = open_prior_db(&db_path, "00000000000026");
    diesel::sql_query(
        "INSERT INTO paired_devices (peer_device_id, display_name, paired_at, pair_state)
         VALUES ('upgraded-pair', 'Phone', '2026-01-01T00:00:00Z', 'paired')",
    )
    .execute(&mut conn)
    .expect("seed a pair");
    conn.run_pending_migrations(MIGRATIONS)
        .expect("upgrade to pinned keys");

    let pinned: Option<String> = crate::schema::paired_devices::table
        .find("upgraded-pair")
        .select(crate::schema::paired_devices::endpoint_id)
        .first(&mut conn)
        .expect("the pair survives the upgrade");
    assert_eq!(pinned, None);

    let _ = std::fs::remove_file(db_path);
}

/// Migration 29: only the reminder that a quest's date made (the first
/// reminder of a quest with a due date) becomes relative. An absolute
/// reminder made with its own time keeps it.
#[test]
fn reminder_moment_migration_keeps_reminders_made_with_their_own_time() {
    let db_path = temp_db_path("reminder-moment-keeps-own-time");
    let mut conn = open_prior_db(&db_path, "00000000000028");

    diesel::sql_query(
        "INSERT INTO quests (id, space_id, title, status, energy, priority, due, due_time, order_rank,
                             focus_enter_count, created_at, updated_at, is_checklist)
         VALUES ('dated', '1', 'Dated', 'active', 2, 2, '2026-03-01', '09:00', 1, 0, 't', 't', 0),
                ('undated', '1', 'Undated', 'active', 2, 2, NULL, NULL, 2, 0, 't', 't', 0)",
    )
    .execute(&mut conn)
    .expect("seed two quests");
    diesel::sql_query(
        "INSERT INTO reminders (id, quest_id, type, mm_offset, due_at_utc, created_at)
         VALUES ('from-date', 'dated', 'absolute', NULL, '2026-03-01T09:00:00Z', 't'),
                ('own-time', 'dated', 'absolute', NULL, '2026-03-05T18:00:00Z', 't'),
                ('undated-own', 'undated', 'absolute', NULL, '2026-04-01T08:00:00Z', 't')",
    )
    .execute(&mut conn)
    .expect("seed reminders");

    conn.run_pending_migrations(MIGRATIONS)
        .expect("upgrade through migration 29");

    use crate::schema::reminders;
    let mut rows: Vec<(String, String, Option<i64>, Option<String>)> = reminders::table
        .select((
            reminders::id,
            reminders::kind,
            reminders::mm_offset,
            reminders::due_at_utc,
        ))
        .load(&mut conn)
        .expect("load the upgraded reminders");
    rows.sort();
    assert_eq!(
        rows,
        vec![
            (
                "from-date".to_string(),
                "relative".to_string(),
                Some(0),
                None
            ),
            (
                "own-time".to_string(),
                "absolute".to_string(),
                None,
                Some("2026-03-05T18:00:00Z".to_string())
            ),
            (
                "undated-own".to_string(),
                "absolute".to_string(),
                None,
                Some("2026-04-01T08:00:00Z".to_string())
            ),
        ]
    );

    let _ = std::fs::remove_file(db_path);
}

/// Migration 30: each decimal `order_rank` becomes the rank key that
/// `Rank::from_legacy` gives, so the order stays and two devices give the
/// same key to the same value. The quest events in the outbox get the same
/// key. The down migration gives decimals in the same order.
#[test]
fn rank_key_migration_keeps_the_order_and_converts_the_outbox() {
    use crate::models::Rank;
    use crate::schema::{quests, sync_outbox};

    let db_path = temp_db_path("rank-key-keeps-order");
    let mut conn = open_prior_db(&db_path, "00000000000029");

    let values = [
        ("low", -150.0),
        ("first", -100.0),
        ("third", -33.333_333),
        ("tie-a", 0.0),
        ("tie-b", 0.0),
        ("half", 12.5),
        ("high", 150.0),
    ];
    for (id, value) in values {
        diesel::sql_query(format!(
            "INSERT INTO quests (id, space_id, title, status, energy, priority, order_rank,
                                 focus_enter_count, created_at, updated_at, is_checklist)
             VALUES ('{id}', '1', '{id}', 'active', 2, 2, {value:?}, 0, 't', 't', 0)"
        ))
        .execute(&mut conn)
        .expect("seed a quest with a decimal rank");
    }
    diesel::sql_query(
        r#"INSERT INTO sync_outbox (event_id, correlation_id, origin_device_id, entity_type,
                                    entity_id, space_id, op_type, payload, updated_at, created_at)
           VALUES ('quest-event', 'c', 'd', 'quest', 'half', '1', 'upsert',
                   '{"id":"half","order_rank":12.5}', 't', 't'),
                  ('delete-event', 'c', 'd', 'quest', 'gone', '1', 'delete', NULL, 't', 't'),
                  ('space-event', 'c', 'd', 'space', '1', '1', 'upsert',
                   '{"id":"1","order_rank":3}', 't', 't')"#,
    )
    .execute(&mut conn)
    .expect("seed outbox events");

    let rank_migration = <_ as MigrationSource<Sqlite>>::migrations(&MIGRATIONS)
        .expect("read the SQL migrations")
        .into_iter()
        .find(|migration| migration.name().version().to_string() == "00000000000030")
        .expect("migration 30 exists");
    conn.run_migration(rank_migration.as_ref())
        .expect("upgrade through migration 30");

    for (id, value) in values {
        let key: String = quests::table
            .find(id)
            .select(quests::order_rank)
            .first(&mut conn)
            .expect("load the rank key");
        assert_eq!(key, Rank::from_legacy(value), "the key of {id}");
    }
    let mut ordered: Vec<(String, String)> = quests::table
        .select((quests::order_rank, quests::id))
        .load(&mut conn)
        .expect("load the keys");
    ordered.sort();
    let ids: Vec<&str> = ordered.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(
        ids,
        ["first", "low", "third", "tie-a", "tie-b", "half", "high"]
    );

    let payload = |conn: &mut SqliteConnection, event_id: &str| -> Option<String> {
        sync_outbox::table
            .find(event_id)
            .select(sync_outbox::payload)
            .first(conn)
            .expect("load an outbox payload")
    };
    let quest_payload: serde_json::Value =
        serde_json::from_str(&payload(&mut conn, "quest-event").expect("a payload"))
            .expect("the payload is JSON");
    assert_eq!(quest_payload["order_rank"], Rank::from_legacy(12.5));
    assert_eq!(payload(&mut conn, "delete-event"), None);
    assert_eq!(
        payload(&mut conn, "space-event").as_deref(),
        Some(r#"{"id":"1","order_rank":3}"#),
        "only quest events change"
    );

    conn.revert_last_migration(MIGRATIONS)
        .expect("revert migration 30");
    let mut numbers: Vec<(f64, String)> = diesel::sql_query(
        "SELECT order_rank AS value, id FROM quests WHERE typeof(order_rank) = 'real'",
    )
    .load::<RankNumberRow>(&mut conn)
    .expect("load the decimal ranks")
    .into_iter()
    .map(|row| (row.value, row.id))
    .collect();
    numbers.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let ids: Vec<&str> = numbers.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(
        ids,
        ["first", "low", "third", "tie-a", "tie-b", "half", "high"]
    );
    assert_eq!(numbers[3].0, numbers[4].0, "equal keys give equal numbers");

    let _ = std::fs::remove_file(db_path);
}

/// A quest of migration 30's down migration, with its decimal rank.
#[derive(QueryableByName)]
struct RankNumberRow {
    #[diesel(sql_type = diesel::sql_types::Double)]
    value: f64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    id: String,
}
