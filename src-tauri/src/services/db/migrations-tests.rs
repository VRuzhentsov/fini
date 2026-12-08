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

mod fresh_install {
    use super::*;
    use crate::repositories::{LoroSpaceDocDataSource, SpaceDocDataSource};
    use crate::services::db::{
        space_docs_import::REJECT_HISTORICAL_MIGRATIONS, try_open_db_at_path,
    };
    use crate::services::db::{FreshSchema, SpaceDocsImport, WriteTransaction};
    use diesel::connection::SimpleConnection;

    #[derive(Debug, PartialEq, Eq, QueryableByName)]
    struct SchemaObject {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        sql: Option<String>,
    }

    impl SchemaObject {
        fn list(conn: &mut SqliteConnection) -> Vec<Self> {
            diesel::sql_query("SELECT name, type AS kind, sql FROM sqlite_master WHERE tbl_name != '__diesel_schema_migrations' ORDER BY name")
                .load(conn).unwrap()
        }
    }

    struct InterruptedStart {
        dir: tempfile::TempDir,
        record: serde_json::Value,
    }

    impl InterruptedStart {
        fn new(publish: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("fini.db");
            let stage = tempfile::tempdir_in(dir.path()).unwrap();
            let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
            conn.applied_migrations().unwrap();
            let seed =
                FreshSchema::from_seed(&serde_json::json!({"created_at":"2025-01-02T03:04:05Z"}))
                    .unwrap();
            let mut record = None;
            let result: Result<(), String> = conn.write_transaction(|conn| {
                seed.create_sql(conn)?;
                seed.create_docs(stage.path())?;
                let mut next = SpaceDocsImport::create_record(
                    &path,
                    &stage.path().join("spaces"),
                    &seed.source_hash()?,
                )?;
                next["fresh_seed"] = serde_json::to_value(&seed).unwrap();
                SpaceDocsImport::write_record(&path, &next, None)?;
                record = Some(next);
                if publish {
                    std::fs::rename(stage.path().join("spaces"), dir.path().join("spaces"))
                        .unwrap();
                    SpaceDocsImport::sync_directory(dir.path())?;
                }
                Err("test interruption before SQL commit".into())
            });
            assert_eq!(result.unwrap_err(), "test interruption before SQL commit");
            assert!(conn.applied_migrations().unwrap().is_empty());
            Self {
                dir,
                record: record.unwrap(),
            }
        }

        fn path(&self) -> std::path::PathBuf {
            self.dir.path().join("fini.db")
        }
    }

    struct HistoricalMigrations;

    impl HistoricalMigrations {
        fn reject() -> Self {
            REJECT_HISTORICAL_MIGRATIONS.set(true);
            Self
        }
    }

    impl Drop for HistoricalMigrations {
        fn drop(&mut self) {
            REJECT_HISTORICAL_MIGRATIONS.set(false);
        }
    }

    #[test]
    fn fresh_database_skips_historical_sql_and_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let _guard = HistoricalMigrations::reject();
        let mut conn = try_open_db_at_path(&path).expect("open without historical migrations");
        let applied: std::collections::BTreeSet<_> = conn
            .applied_migrations()
            .unwrap()
            .into_iter()
            .map(|version| version.to_string())
            .collect();
        assert_eq!(
            applied,
            crate::services::db::embedded_migration_versions().unwrap()
        );
    }

    #[test]
    fn unversioned_database_with_a_table_is_rejected_before_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        conn.batch_execute(
            "CREATE TABLE private_data (value TEXT); INSERT INTO private_data VALUES ('keep');",
        )
        .unwrap();
        drop(conn);
        let error = try_open_db_at_path(&path)
            .err()
            .expect("reject an unversioned database with data");
        assert!(error.contains("unversioned"), "{error}");
        assert!(!dir.path().join("spaces").exists());
        let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        assert_eq!(
            SchemaObject::list(&mut conn)
                .iter()
                .filter(|row| row.kind == "table")
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["private_data"]
        );
        let value: String = diesel::select(diesel::dsl::sql::<diesel::sql_types::Text>(
            "(SELECT value FROM private_data)",
        ))
        .get_result(&mut conn)
        .unwrap();
        assert_eq!(value, "keep");
    }

    #[test]
    fn unversioned_application_objects_cannot_use_an_internal_name_prefix() {
        for sql in [
            "CREATE TABLE sqliteXprivate (value TEXT)",
            "CREATE VIEW private_view AS SELECT 'keep' AS value",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("fini.db");
            let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
            conn.batch_execute(sql).unwrap();
            drop(conn);
            let error = try_open_db_at_path(&path)
                .err()
                .expect("reject application objects in an unversioned database");
            assert!(error.contains("unversioned"), "{error}");
            assert!(!dir.path().join("spaces").exists());
        }
    }

    #[test]
    fn fresh_schema_matches_the_real_upgrade_with_constraints_and_indexes() {
        let upgrade = tempfile::tempdir().unwrap();
        let path = upgrade.path().join("fini.db");
        drop(open_prior_db(&path, "00000000000031"));
        let mut upgraded = try_open_db_at_path(&path).unwrap();
        let fresh = tempfile::tempdir().unwrap();
        let mut fresh = try_open_db_at_path(&fresh.path().join("fini.db")).unwrap();
        assert_eq!(
            SchemaObject::list(&mut fresh),
            SchemaObject::list(&mut upgraded)
        );
    }

    #[test]
    fn fresh_defaults_are_complete_and_documents_match_sql_membership() {
        use crate::schema::{channel_kinds, quests, settings, spaces};
        let dir = tempfile::tempdir().unwrap();
        let mut conn = try_open_db_at_path(&dir.path().join("fini.db")).unwrap();
        let docs = LoroSpaceDocDataSource::new(dir.path()).unwrap();
        let mut rows = docs.list_spaces().unwrap();
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        let membership: Vec<(String, String, i64, String)> = spaces::table
            .order(spaces::id)
            .select((
                spaces::id,
                spaces::name,
                spaces::item_order,
                spaces::created_at,
            ))
            .load(&mut conn)
            .unwrap();
        assert_eq!(
            rows.iter()
                .map(|space| (
                    space.id.clone(),
                    space.name.clone(),
                    space.created_at.clone()
                ))
                .collect::<Vec<_>>(),
            membership
                .iter()
                .map(|row| (row.0.clone(), row.1.clone(), row.3.clone()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            rows.iter()
                .map(|space| (space.id.as_str(), space.name.as_str()))
                .collect::<Vec<_>>(),
            [("1", "Personal"), ("2", "Family"), ("3", "Work")]
        );
        assert_eq!(
            membership.iter().map(|row| row.2).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(
            quests::table.count().get_result::<i64>(&mut conn).unwrap(),
            0
        );
        for space in rows {
            assert!(docs.list_quests(&space.id).unwrap().is_empty());
            assert!(docs.list_occurrences(&space.id).unwrap().is_empty());
            assert_eq!(space.created_at, membership[0].3);
        }
        let values: Vec<(String, String)> = settings::table.load(&mut conn).unwrap();
        assert_eq!(values, [("theme".into(), "system".into())]);
        let kinds: Vec<String> = channel_kinds::table
            .select(channel_kinds::code)
            .order(channel_kinds::code)
            .load(&mut conn)
            .unwrap();
        assert_eq!(kinds, ["bluetooth", "network"]);
        for object in SchemaObject::list(&mut conn).into_iter().filter(|row| {
            row.kind == "table"
                && !["spaces", "settings", "channel_kinds", "sqlite_sequence"]
                    .contains(&row.name.as_str())
        }) {
            let count: i64 = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
                &format!("(SELECT COUNT(*) FROM \"{}\")", object.name),
            ))
            .get_result(&mut conn)
            .unwrap();
            assert_eq!(count, 0, "{} starts empty", object.name);
        }
    }

    #[test]
    fn versioned_database_with_no_rows_still_uses_the_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let mut conn = open_prior_db(&path, "00000000000031");
        conn.batch_execute("DELETE FROM spaces").unwrap();
        drop(conn);
        let _guard = HistoricalMigrations::reject();
        let error = try_open_db_at_path(&path).err().unwrap();
        assert!(error.contains("historical SQL import 32"), "{error}");
    }

    #[test]
    fn record_before_publication_preserves_the_original_seed() {
        let fixture = InterruptedStart::new(false);
        let _guard = HistoricalMigrations::reject();
        let mut conn = try_open_db_at_path(&fixture.path()).unwrap();
        let timestamps: Vec<String> = crate::schema::spaces::table
            .select(crate::schema::spaces::created_at)
            .load(&mut conn)
            .unwrap();
        assert_eq!(timestamps, ["2025-01-02T03:04:05Z"; 3]);
        let docs = LoroSpaceDocDataSource::new(fixture.dir.path()).unwrap();
        assert!(docs
            .list_spaces()
            .unwrap()
            .iter()
            .all(|space| space.created_at == timestamps[0]));
        assert!(SpaceDocsImport::ownership_record(&fixture.path())
            .unwrap()
            .is_none());
    }

    #[test]
    fn published_documents_before_sql_commit_keep_their_bytes() {
        let fixture = InterruptedStart::new(true);
        let _guard = HistoricalMigrations::reject();
        drop(try_open_db_at_path(&fixture.path()).unwrap());
        SpaceDocsImport::compare_files(&fixture.dir.path().join("spaces"), &fixture.record)
            .unwrap();
        assert!(SpaceDocsImport::ownership_record(&fixture.path())
            .unwrap()
            .is_none());
        let docs = LoroSpaceDocDataSource::new(fixture.dir.path()).unwrap();
        assert!(docs
            .list_spaces()
            .unwrap()
            .iter()
            .all(|space| space.created_at == "2025-01-02T03:04:05Z"));
    }

    #[test]
    fn ordinary_reopen_preserves_document_edits_and_local_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let mut conn = try_open_db_at_path(&path).unwrap();
        let docs = LoroSpaceDocDataSource::new(dir.path()).unwrap();
        let mut personal = docs
            .list_spaces()
            .unwrap()
            .into_iter()
            .find(|space| space.id == "1")
            .unwrap();
        personal.name = "Changed".into();
        docs.update_space(&personal).unwrap();
        conn.batch_execute("UPDATE settings SET value = 'dark' WHERE key = 'theme'")
            .unwrap();
        let record =
            SpaceDocsImport::create_record(&path, &dir.path().join("spaces"), "unused").unwrap();
        drop(conn);
        drop(docs);
        let _guard = HistoricalMigrations::reject();
        let mut conn = try_open_db_at_path(&path).unwrap();
        SpaceDocsImport::compare_files(&dir.path().join("spaces"), &record).unwrap();
        let docs = LoroSpaceDocDataSource::new(dir.path()).unwrap();
        assert_eq!(
            docs.list_spaces()
                .unwrap()
                .into_iter()
                .find(|space| space.id == "1")
                .unwrap()
                .name,
            "Changed"
        );
        assert_eq!(
            crate::schema::settings::table
                .find("theme")
                .select(crate::schema::settings::value)
                .first::<String>(&mut conn)
                .unwrap(),
            "dark"
        );
    }

    #[test]
    fn concurrent_openers_share_one_fresh_install() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let _guard = HistoricalMigrations::reject();
                    barrier.wait();
                    let mut conn = try_open_db_at_path(&path).unwrap();
                    conn.applied_migrations().unwrap().len()
                })
            })
            .collect();
        for thread in threads {
            assert_eq!(
                thread.join().unwrap(),
                crate::services::db::embedded_migration_versions()
                    .unwrap()
                    .len()
            );
        }
        assert_eq!(
            LoroSpaceDocDataSource::new(dir.path())
                .unwrap()
                .list_spaces()
                .unwrap()
                .len(),
            3
        );
        assert!(SpaceDocsImport::ownership_record(&path).unwrap().is_none());
    }

    #[test]
    fn changed_or_unowned_output_is_rejected_without_writes() {
        let fixture = InterruptedStart::new(true);
        let snapshot = fixture.dir.path().join("spaces/1/snapshot.bin");
        std::fs::write(&snapshot, b"changed").unwrap();
        assert!(try_open_db_at_path(&fixture.path()).is_err());
        assert_eq!(std::fs::read(&snapshot).unwrap(), b"changed");
        assert_eq!(
            SpaceDocsImport::ownership_record(&fixture.path()).unwrap(),
            Some(fixture.record.clone())
        );
        SpaceDocsImport::remove_record(&fixture.path(), &fixture.record).unwrap();
        let error = try_open_db_at_path(&fixture.path()).err().unwrap();
        assert!(error.contains("without an ownership record"), "{error}");
        assert_eq!(std::fs::read(snapshot).unwrap(), b"changed");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_output_is_rejected_without_writes() {
        let fixture = InterruptedStart::new(true);
        let snapshot = fixture.dir.path().join("spaces/1/snapshot.bin");
        let outside = fixture.dir.path().join("outside.bin");
        std::fs::rename(&snapshot, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &snapshot).unwrap();
        let bytes = std::fs::read(&outside).unwrap();
        let error = try_open_db_at_path(&fixture.path()).err().unwrap();
        assert!(error.contains("symlink"), "{error}");
        assert_eq!(std::fs::read(outside).unwrap(), bytes);
        assert!(std::fs::symlink_metadata(snapshot)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    fn invalid_fresh_seed_values_are_rejected() {
        for seed in [
            serde_json::Value::Null,
            serde_json::json!({}),
            serde_json::json!({"created_at":"not a date"}),
            serde_json::json!({"created_at":"2025-01-02T03:04:05+00:00"}),
            serde_json::json!({"created_at":"2025-01-02T03:04:05Z", "extra":true}),
        ] {
            let fixture = InterruptedStart::new(true);
            let mut record = fixture.record.clone();
            record["fresh_seed"] = seed;
            let record_path = fixture.dir.path().join(".fini-migration-32.json");
            std::fs::write(&record_path, serde_json::to_vec(&record).unwrap()).unwrap();
            assert!(try_open_db_at_path(&fixture.path()).is_err());
            SpaceDocsImport::compare_files(&fixture.dir.path().join("spaces"), &fixture.record)
                .unwrap();
            assert_eq!(
                std::fs::read(record_path).unwrap(),
                serde_json::to_vec(&record).unwrap()
            );
        }
    }

    #[test]
    fn changed_seed_source_is_rejected_without_changing_published_documents() {
        let fixture = InterruptedStart::new(true);
        let mut record = fixture.record.clone();
        record["fresh_seed"]["created_at"] = serde_json::json!("2025-02-02T03:04:05Z");
        SpaceDocsImport::write_record(&fixture.path(), &record, Some(&fixture.record)).unwrap();
        let error = try_open_db_at_path(&fixture.path()).err().unwrap();
        assert!(error.contains("source rows differ"), "{error}");
        SpaceDocsImport::compare_files(&fixture.dir.path().join("spaces"), &fixture.record)
            .unwrap();
    }

    #[test]
    fn old_five_field_records_still_recover_the_sql_import() {
        for publish in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("fini.db");
            let stage = tempfile::tempdir_in(dir.path()).unwrap();
            let mut conn = open_prior_db(&path, "00000000000031");
            conn.batch_execute("UPDATE spaces SET name = 'Existing' WHERE id = '1';
                INSERT INTO quests (id, space_id, title, description, created_at, updated_at) VALUES ('old-quest', '1', 'Keep quest', 'Keep description', '2025-01-02T03:04:05Z', '2025-01-02T03:04:05Z');
                INSERT INTO quest_occurrences (quest_id, period_key, status, closed_at) VALUES ('old-quest', '2025-01-03', 'completed', '2025-01-03T03:04:05Z');
                INSERT INTO reminders (id, quest_id, type, mm_offset) VALUES ('old-reminder', 'old-quest', 'relative', 10);
                INSERT INTO focus_history (id, quest_id, space_id, trigger) VALUES ('old-focus', 'old-quest', '1', 'manual');").unwrap();
            let mut record = None;
            let result: Result<(), String> = conn.write_transaction(|conn| {
                conn.run_pending_migrations(crate::services::db::Migrations::new(
                    &stage.path().join("fini.db"),
                ))
                .unwrap();
                let next = SpaceDocsImport::create_record(
                    &path,
                    &stage.path().join("spaces"),
                    &SpaceDocsImport::source_hash(conn)?,
                )?;
                assert_eq!(next.as_object().unwrap().len(), 5);
                SpaceDocsImport::write_record(&path, &next, None)?;
                record = Some(next);
                if publish {
                    std::fs::rename(stage.path().join("spaces"), dir.path().join("spaces"))
                        .unwrap();
                }
                Err("test interruption".into())
            });
            assert!(result.is_err());
            drop(conn);
            drop(stage);
            let mut conn = try_open_db_at_path(&path).unwrap();
            if publish {
                SpaceDocsImport::compare_files(&dir.path().join("spaces"), &record.unwrap())
                    .unwrap();
            }
            let docs = LoroSpaceDocDataSource::new(dir.path()).unwrap();
            assert_eq!(
                docs.list_spaces()
                    .unwrap()
                    .into_iter()
                    .find(|space| space.id == "1")
                    .unwrap()
                    .name,
                "Existing"
            );
            let quests = docs.list_quests("1").unwrap();
            assert_eq!(quests.len(), 1);
            assert_eq!(quests[0].id, "old-quest");
            assert_eq!(quests[0].title, "Keep quest");
            assert_eq!(quests[0].description.as_deref(), Some("Keep description"));
            let marks = docs.list_occurrences("1").unwrap();
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].period_key, "2025-01-03");
            assert_eq!(marks[0].status.as_deref(), Some("completed"));
            assert_eq!(
                crate::schema::reminders::table
                    .select(crate::schema::reminders::quest_id)
                    .first::<String>(&mut conn)
                    .unwrap(),
                "old-quest"
            );
            assert_eq!(
                crate::schema::focus_history::table
                    .select(crate::schema::focus_history::quest_id)
                    .first::<String>(&mut conn)
                    .unwrap(),
                "old-quest"
            );
            assert!(SpaceDocsImport::ownership_record(&path).unwrap().is_none());
        }
    }

    #[cfg(feature = "cli-plane")]
    #[test]
    fn read_only_open_keeps_the_fresh_files_and_rejects_pending_upgrades() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        drop(try_open_db_at_path(&path).unwrap());
        let record =
            SpaceDocsImport::create_record(&path, &dir.path().join("spaces"), "unused").unwrap();
        drop(crate::services::db::DbPool::open_read_only(&path).unwrap());
        SpaceDocsImport::compare_files(&dir.path().join("spaces"), &record).unwrap();
        let prior = tempfile::tempdir().unwrap();
        let path = prior.path().join("fini.db");
        drop(open_prior_db(&path, "00000000000031"));
        let error = crate::services::db::DbPool::open_read_only(&path)
            .err()
            .unwrap();
        assert!(error.contains("needs startup migrations"), "{error}");
        assert!(!prior.path().join("spaces").exists());
    }

    struct LaterMigration;

    impl std::fmt::Display for LaterMigration {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("00000000000033_test_later_migration")
        }
    }

    impl diesel::migration::MigrationName for LaterMigration {
        fn version(&self) -> diesel::migration::MigrationVersion<'_> {
            diesel::migration::MigrationVersion::from("00000000000033")
        }
    }

    impl diesel::migration::MigrationMetadata for LaterMigration {}

    impl diesel::migration::Migration<Sqlite> for LaterMigration {
        fn run(
            &self,
            conn: &mut dyn diesel::connection::BoxableConnection<Sqlite>,
        ) -> diesel::migration::Result<()> {
            conn.batch_execute(
                "INSERT INTO settings (key, value) VALUES ('later-migration', 'ran')",
            )
            .map_err(Into::into)
        }
        fn revert(
            &self,
            _conn: &mut dyn diesel::connection::BoxableConnection<Sqlite>,
        ) -> diesel::migration::Result<()> {
            Ok(())
        }
        fn metadata(&self) -> &dyn diesel::migration::MigrationMetadata {
            self
        }
        fn name(&self) -> &dyn diesel::migration::MigrationName {
            self
        }
    }

    impl MigrationSource<Sqlite> for LaterMigration {
        fn migrations(
            &self,
        ) -> diesel::migration::Result<Vec<Box<dyn diesel::migration::Migration<Sqlite>>>> {
            Ok(vec![Box::new(Self)])
        }
    }

    #[test]
    fn baseline_marks_only_covered_versions_and_leaves_later_migrations_pending() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fini.db");
        let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        conn.applied_migrations().unwrap();
        conn.write_transaction(|conn| FreshSchema::new(None)?.create_sql(conn))
            .unwrap();
        let applied = conn.applied_migrations().unwrap();
        assert_eq!(
            applied.len(),
            crate::services::db::embedded_migration_versions()
                .unwrap()
                .into_iter()
                .filter(|version| version.as_str() <= FreshSchema::VERSION)
                .count()
        );
        assert!(applied
            .iter()
            .all(|version| version.to_string().as_str() <= FreshSchema::VERSION));
        assert_eq!(conn.pending_migrations(LaterMigration).unwrap().len(), 1);
        conn.run_pending_migrations(LaterMigration).unwrap();
        assert_eq!(
            crate::schema::settings::table
                .find("later-migration")
                .select(crate::schema::settings::value)
                .first::<String>(&mut conn)
                .unwrap(),
            "ran"
        );
        assert!(conn.pending_migrations(LaterMigration).unwrap().is_empty());
    }
}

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
