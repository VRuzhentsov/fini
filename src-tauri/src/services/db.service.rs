use diesel::migration::MigrationSource;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, CustomizeConnection, Pool, PooledConnection};
use diesel::sqlite::Sqlite;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::services::update_recovery::unsupported_schema_guidance;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");
#[path = "db/fresh-schema.rs"]
mod fresh_schema;
use fresh_schema::FreshSchema;
#[path = "db/space-docs-import.rs"]
pub mod space_docs_import;
pub use space_docs_import::Migrations;
use space_docs_import::SpaceDocsImport;
#[cfg(target_os = "android")]
pub const APP_DATA_DIR_NAME: &str = "com.fini.app";
#[cfg(not(target_os = "android"))]
pub const APP_DATA_DIR_NAME: &str = "fini";

/// One connection taken from the pool; the pool takes it back when it is
/// dropped. It derefs to `SqliteConnection`.
pub type DbConnection = PooledConnection<ConnectionManager<SqliteConnection>>;

/// The connections of the process (`docs/db.md`): made once at start and
/// kept by Tauri (`app.manage`) or by the CLI run. A command, a service call
/// or a task takes one connection with `get` for its work.
#[derive(Clone)]
pub struct DbPool(Pool<ConnectionManager<SqliteConnection>>);

impl DbPool {
    /// Checks and migrates the database on one connection, then makes the
    /// pool (r2d2 default size, 10). The pool opens connections when they
    /// are needed, and sets the pragmas on each one.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_sized(path, None)
    }

    /// Read-only CLI reports must not run migrations or reset space files.
    #[cfg(feature = "cli-plane")]
    pub fn open_read_only(path: &Path) -> Result<Self, String> {
        let absolute = path.canonicalize().map_err(|err| err.to_string())?;
        let mut uri =
            url::Url::from_file_path(absolute).map_err(|()| "invalid database file path")?;
        uri.set_query(Some("mode=ro"));
        let mut conn = SqliteConnection::establish(uri.as_str()).map_err(|err| err.to_string())?;
        ReadOnlyPragmas
            .on_acquire(&mut conn)
            .map_err(|err| err.to_string())?;
        ensure_database_schema_is_supported(&mut conn)?;
        let pending = conn
            .pending_migrations(Migrations::new(path))
            .map_err(|err| err.to_string())?;
        if !pending.is_empty() {
            return Err(
                "database needs startup migrations; open Fini normally before a read-only report"
                    .into(),
            );
        }
        drop(conn);
        let manager = ConnectionManager::<SqliteConnection>::new(uri.to_string());
        Pool::builder()
            .min_idle(Some(1))
            .connection_customizer(Box::new(ReadOnlyPragmas))
            .build(manager)
            .map(Self)
            .map_err(|err| err.to_string())
    }

    /// A pool of one connection, as Diesel's documentation gives for tests.
    #[cfg(test)]
    pub fn open_for_test(path: &Path) -> Self {
        Self::open_sized(path, Some(1)).expect("open the test database pool")
    }

    fn open_sized(path: &Path, max_size: Option<u32>) -> Result<Self, String> {
        drop(try_open_db_at_path(path)?);
        let manager = ConnectionManager::<SqliteConnection>::new(
            path.to_str().ok_or("database path is not UTF-8")?,
        );
        let builder = Pool::builder()
            .min_idle(Some(1))
            .connection_customizer(Box::new(Pragmas));
        let builder = match max_size {
            Some(size) => builder.max_size(size),
            None => builder,
        };
        builder
            .build(manager)
            .map(Self)
            .map_err(|err| format!("failed to make the database pool: {err}"))
    }

    fn foreign_key_violations(
        conn: &mut SqliteConnection,
    ) -> Result<BTreeSet<(String, String, String)>, String> {
        let rows = Self::foreign_key_rows(conn,
            "SELECT json_group_array(json_array(\"table\", rowid, parent, fkid)) FROM pragma_foreign_key_check")?;
        let rows: Vec<(String, Option<i64>, String, i64)> =
            serde_json::from_str(&rows).map_err(|err| err.to_string())?;
        let mut violations = BTreeSet::new();
        for (table, rowid, parent, fkid) in rows {
            let table_name = table.replace('\'', "''");
            let relation = Self::foreign_key_rows(conn, &format!(
                "SELECT json_group_array(json_array(\"from\", \"to\")) FROM \
                 (SELECT \"from\", \"to\" FROM pragma_foreign_key_list('{table_name}') WHERE id = {fkid} ORDER BY seq)"
            ))?;
            let columns: Vec<(String, Option<String>)> =
                serde_json::from_str(&relation).map_err(|err| err.to_string())?;
            let keys = Self::foreign_key_rows(
                conn,
                &format!(
                    "SELECT json_group_array(name) FROM \
                 (SELECT name FROM pragma_table_info('{table_name}') WHERE pk > 0 ORDER BY pk)"
                ),
            )?;
            let keys: Vec<String> = serde_json::from_str(&keys).map_err(|err| err.to_string())?;
            if keys.is_empty() || columns.is_empty() || rowid.is_none() {
                return Err(format!(
                    "cannot identify foreign key violation in table {table}"
                ));
            }
            // Compare the relation, primary key, and child values, not SQLite row numbers.
            // A table rebuild can change rowid and the foreign key index.
            let values = keys
                .iter()
                .chain(columns.iter().map(|(column, _)| column))
                .map(|column| format!("quote(\"{}\")", column.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(", ");
            let key = Self::foreign_key_rows(
                conn,
                &format!(
                    "SELECT json_array({values}) FROM \"{}\" WHERE rowid = {}",
                    table.replace('"', "\"\""),
                    rowid.ok_or("missing foreign key rowid")?
                ),
            )?;
            let relation =
                serde_json::to_string(&(parent, columns, keys)).map_err(|err| err.to_string())?;
            violations.insert((table, relation, key));
        }
        Ok(violations)
    }

    fn foreign_key_rows(conn: &mut SqliteConnection, query: &str) -> Result<String, String> {
        diesel::select(diesel::dsl::sql::<diesel::sql_types::Text>(&format!(
            "({query})"
        )))
        .get_result::<String>(conn)
        .map_err(|err| err.to_string())
    }

    pub fn get(&self) -> Result<DbConnection, String> {
        self.0
            .get()
            .map_err(|err| format!("no database connection: {err}"))
    }

    /// A connection, for code that has no way to return an error: it stops
    /// the thread when the pool gives none in its timeout (30 s), as an open
    /// that failed did before the pool.
    pub fn connection(&self) -> DbConnection {
        self.get().expect("database connection")
    }
}

/// A write transaction for code whose errors are `String`s (the
/// repositories): it begins `IMMEDIATE` (docs/db.md, rule 5), commits when
/// the closure returns `Ok`, and rolls back and gives the closure's error
/// when it returns `Err`.
pub trait WriteTransaction {
    fn write_transaction<T>(
        &mut self,
        work: impl FnOnce(&mut SqliteConnection) -> Result<T, String>,
    ) -> Result<T, String>;
}

impl WriteTransaction for SqliteConnection {
    fn write_transaction<T>(
        &mut self,
        work: impl FnOnce(&mut SqliteConnection) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut failure = None;
        self.immediate_transaction::<T, diesel::result::Error, _>(|conn| {
            work(conn).map_err(|err| {
                failure = Some(err);
                diesel::result::Error::RollbackTransaction
            })
        })
        .map_err(|err| failure.take().unwrap_or_else(|| err.to_string()))
    }
}

/// Sets the pragmas on each connection that the pool opens.
#[derive(Debug)]
struct Pragmas;

#[cfg(feature = "cli-plane")]
#[derive(Debug)]
struct ReadOnlyPragmas;

#[cfg(feature = "cli-plane")]
impl CustomizeConnection<SqliteConnection, diesel::r2d2::Error> for ReadOnlyPragmas {
    fn on_acquire(&self, conn: &mut SqliteConnection) -> Result<(), diesel::r2d2::Error> {
        for pragma in [
            "PRAGMA busy_timeout = 15000",
            "PRAGMA foreign_keys = ON",
            "PRAGMA query_only = ON",
        ] {
            diesel::sql_query(pragma)
                .execute(conn)
                .map_err(diesel::r2d2::Error::QueryError)?;
        }
        Ok(())
    }
}

impl CustomizeConnection<SqliteConnection, diesel::r2d2::Error> for Pragmas {
    fn on_acquire(&self, conn: &mut SqliteConnection) -> Result<(), diesel::r2d2::Error> {
        set_pragmas(conn).map_err(|err| {
            diesel::r2d2::Error::ConnectionError(ConnectionError::BadConnection(err))
        })
    }
}

pub fn utc_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn db_default_path() -> PathBuf {
    if let Ok(p) = std::env::var("FINI_DB_PATH") {
        return PathBuf::from(p);
    }
    dirs::data_dir()
        .expect("failed to get data dir")
        .join(APP_DATA_DIR_NAME)
        .join("fini.db")
}

#[cfg(any(feature = "ui-plane", test))]
pub fn app_data_dir(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(p) = std::env::var("FINI_APP_DATA_DIR") {
        return PathBuf::from(p);
    }

    if std::env::var_os("FLATPAK_ID").is_some() {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(APP_DATA_DIR_NAME);
        }
    }

    use tauri::Manager;
    app.path()
        .app_data_dir()
        .expect("failed to resolve app data dir")
}

/// A connection of its own, outside the pool: for tests that need two
/// connections to one file, or a database that the pool does not serve.
#[cfg(test)]
pub fn open_db_at_path(path: &Path) -> SqliteConnection {
    try_open_db_at_path(path).expect("failed to open compatible Fini database")
}

pub fn try_open_db_at_path(path: &Path) -> Result<SqliteConnection, String> {
    // Retries the whole open (connect + pragmas + migration check), not
    // just one query inside it: a CI-only "database is locked" failure
    // ADR-0003's dual-connection revision surfaced (a new DB round-trip on
    // every session claim/release, `DeviceConnectionState::
    // bluetooth_primary_eligibility`) survived both a `busy_timeout` bump
    // (5000 -> 15000) and a `journal_mode` change (WAL -> DELETE for test
    // builds) with zero effect on real CI runners, while passing reliably
    // in a local reproduction of the same container image both times --
    // meaning SQLite's own busy-retry isn't resolving whatever this
    // actually is under GitHub-hosted runners' specific load/IO
    // characteristics (observed CI runs taking ~4-8x longer wall-clock
    // than the same suite locally). An application-level retry here is
    // the more robust fix precisely because it doesn't depend on
    // diagnosing SQLite's internal locking correctly -- it just accepts
    // that a transient "locked"/"busy" open can happen and tries again
    // shortly after, which is safe: `try_open_db_at_path` has made no
    // partial writes to retry over, it can only fail before or during the
    // connect/pragma/migration-check sequence.
    let mut last_err = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(200 * attempt as u64));
        }
        match try_open_db_at_path_once(path) {
            Ok(conn) => return Ok(conn),
            Err(err) => {
                let retriable =
                    err.contains("database is locked") || err.contains("database is busy");
                last_err = err;
                if !retriable {
                    return Err(last_err);
                }
            }
        }
    }
    Err(last_err)
}

fn try_open_db_at_path_once(path: &Path) -> Result<SqliteConnection, String> {
    let mut conn = SqliteConnection::establish(path.to_str().ok_or("database path is not UTF-8")?)
        .map_err(|err| format!("failed to open database: {err}"))?;
    // One statement per call, deliberately.
    //
    // These lived in a single semicolon-separated string, and only the
    // first of them ever ran: diesel prepares the statement rather than
    // handing the whole script to `sqlite3_exec`, so everything after the
    // first `;` was parsed and dropped. The database has therefore been
    // running in `delete` journal mode with no busy timeout at all, while
    // this line said otherwise.
    //
    // That is the whole explanation for the `database is locked` failures
    // recorded above -- including why raising the timeout from 5000 to
    // 15000 and changing the journal mode both had "zero effect". Neither
    // value was ever applied. Without WAL a reader blocks a writer, and
    // without a busy timeout the loser fails instantly instead of waiting.
    // `busy_timeout` first, and that order is load-bearing: switching a
    // database to WAL needs a moment when no one else is mid-transaction,
    // and with no timeout set yet that attempt fails instantly against any
    // concurrent connection. Setting the timeout first gives the switch
    // something to wait with -- otherwise this open, which previously
    // "succeeded" by silently applying nothing, would now fail outright.
    set_pragmas(&mut conn)?;
    // Historical table rebuilds require foreign keys off before BEGIN.
    // Reject new violations during migration, not unrelated historical rows.
    diesel::sql_query("PRAGMA foreign_keys = OFF")
        .execute(&mut conn)
        .map_err(|err| err.to_string())?;
    let mut failure = None;
    let mut files = None;
    let mut published = false;
    let mut record = None;
    let mut fresh_record = false;
    let data_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let root = data_dir.join("spaces");
    let migration_result = conn
        .immediate_transaction::<(), diesel::result::Error, _>(|conn| {
            let result = (|| -> Result<(), String> {
                // A waiting opener checks versions only after it gets write access.
                ensure_database_schema_is_supported(conn)?;
                let fresh = FreshSchema::is_fresh(conn)?;
                let pending = conn
                    .pending_migrations(Migrations::new(path))
                    .map_err(|err| err.to_string())?;
                record = SpaceDocsImport::ownership_record(path)?;
                let fresh_seed = record.as_ref().and_then(|record| record.get("fresh_seed"));
                // Old records keep the historical recovery path, even after SQL rollback.
                let seed = if fresh && (record.is_none() || fresh_seed.is_some()) {
                    Some(FreshSchema::new(record.as_ref())?)
                } else {
                    let fresh_import_pending = fresh_seed.is_some()
                        && pending.iter().any(|migration| migration.name().version().to_string() == FreshSchema::VERSION);
                    if fresh_import_pending {
                        return Err("fresh schema ownership record requires an empty database; existing files are unchanged".into());
                    }
                    None
                };
                if pending.is_empty() {
                    return Ok(());
                }
                let before = DbPool::foreign_key_violations(conn)?;
                let imports_docs = pending
                    .iter()
                    .any(|migration| migration.name().version().to_string() == "00000000000032");
                let migrations = if imports_docs {
                    let reuse = match std::fs::symlink_metadata(&root) {
                        Ok(_) => {
                            let record = record.as_ref().ok_or_else(|| format!(
                                "cannot migrate database while {} exists without an ownership record; existing space files are unchanged",
                                root.display()
                            ))?;
                            SpaceDocsImport::compare_files(&root, record)?;
                            true
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
                        Err(err) => return Err(err.to_string()),
                    };
                    if reuse {
                        Migrations::new(path).reuse_space_docs()
                    } else {
                        files = Some(tempfile::tempdir_in(data_dir).map_err(|err| err.to_string())?);
                        Migrations::new(
                            &files
                                .as_ref()
                                .ok_or("missing migration folder")?
                                .path()
                                .join("fini.db"),
                        )
                    }
                } else {
                    Migrations::new(path)
                };
                if let Some(seed) = &seed {
                    seed.create_sql(conn)?;
                    if let Some(files) = &files {
                        seed.create_docs(files.path())?;
                    }
                }
                conn.run_pending_migrations(migrations)
                    .map_err(|err| format!("failed to run database migrations: {err}"))?;
                let after = DbPool::foreign_key_violations(conn)?;
                let violations = after.difference(&before).count();
                if violations != 0 {
                    return Err(format!(
                        "database migration has {violations} new foreign key violations"
                    ));
                }
                if imports_docs {
                    // Fresh seeds have no historical SQL source rows.
                    let source_hash = match &seed {
                        Some(seed) => seed.source_hash()?,
                        None => SpaceDocsImport::source_hash(conn)?,
                    };
                    if let Some(record) = &record {
                        if record["source_sha256"].as_str() != Some(source_hash.as_str()) {
                            return Err("migration source rows differ from the ownership record; existing space files are unchanged".into());
                        }
                    }
                    if SpaceDocsImport::ownership_record(path)? != record {
                        return Err("migration ownership record changed; existing space files are unchanged".into());
                    }
                    if let Some(files) = &files {
                        let mut next = SpaceDocsImport::create_record(
                            path,
                            &files.path().join("spaces"),
                            &source_hash,
                        )?;
                        if let Some(seed) = &seed {
                            next["fresh_seed"] = serde_json::to_value(seed).map_err(|err| err.to_string())?;
                        }
                        // Make ownership durable before publishing any space files.
                        SpaceDocsImport::write_record(path, &next, record.as_ref())?;
                        record = Some(next);
                        fresh_record = true;
                        match std::fs::symlink_metadata(&root) {
                            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                            Ok(_) => {
                                return Err("space folder appeared during migration; existing files are unchanged".into());
                            }
                            Err(err) => return Err(err.to_string()),
                        }
                        std::fs::rename(files.path().join("spaces"), &root)
                            .map_err(|err| err.to_string())?;
                        published = true;
                        SpaceDocsImport::sync_directory(files.path())?;
                        SpaceDocsImport::sync_directory(data_dir)?;
                    } else {
                        // Recovery never exports or changes the published bytes.
                        SpaceDocsImport::compare_files(
                            &root,
                            record.as_ref().ok_or("missing migration ownership record")?,
                        )?;
                    }
                }
                Ok(())
            })();
            result.map_err(|err| {
                failure = Some(err);
                diesel::result::Error::RollbackTransaction
            })
        })
        .map_err(|err| failure.unwrap_or_else(|| err.to_string()));
    if let Err(error) = &migration_result {
        // Keep published files and their record for the next recovery attempt.
        // A file writer can change them after the last hash check.
        if fresh_record && !published {
            // Take write access again. A waiting opener can have completed recovery.
            conn.write_transaction(|conn| {
                let applied = conn.applied_migrations().map_err(|err| err.to_string())?;
                if applied
                    .iter()
                    .any(|version| version.to_string() == "00000000000032")
                {
                    return Ok(());
                }
                let expected = record
                    .as_ref()
                    .ok_or("missing migration ownership record")?;
                if SpaceDocsImport::ownership_record(path)?.as_ref() != Some(expected) {
                    return Err(
                        "migration ownership record changed; failed migration files are preserved"
                            .into(),
                    );
                }
                SpaceDocsImport::remove_record(path, expected)
            })
            .map_err(|err| format!("{error}; failed migration cleanup stopped: {err}"))?;
        }
    }
    if migration_result.is_ok() && record.is_some() {
        conn.write_transaction(|conn| {
            let applied = conn.applied_migrations().map_err(|err| err.to_string())?;
            if !applied
                .iter()
                .any(|version| version.to_string() == "00000000000032")
            {
                return Err("cannot remove ownership record before migration 32 commits".into());
            }
            // A waiting opener can already have removed this stale record.
            if let Some(current) = SpaceDocsImport::ownership_record(path)? {
                if Some(&current) != record.as_ref() {
                    return Err(
                        "migration ownership record changed; existing space files are unchanged"
                            .into(),
                    );
                }
                SpaceDocsImport::remove_record(path, &current)?;
            }
            Ok(())
        })?;
    }
    diesel::sql_query("PRAGMA foreign_keys = ON")
        .execute(&mut conn)
        .map_err(|err| err.to_string())?;
    migration_result?;
    Ok(conn)
}

fn set_pragmas(conn: &mut SqliteConnection) -> Result<(), String> {
    for pragma in [
        "PRAGMA busy_timeout = 15000",
        "PRAGMA foreign_keys = ON",
        "PRAGMA journal_mode = WAL",
    ] {
        diesel::sql_query(pragma)
            .execute(conn)
            .map_err(|err| format!("failed to set {pragma}: {err}"))?;
    }
    Ok(())
}

fn ensure_database_schema_is_supported(conn: &mut SqliteConnection) -> Result<(), String> {
    let known_versions = embedded_migration_versions()?;
    let applied_versions = conn
        .applied_migrations()
        .map_err(|err| format!("failed to read database migration state: {err}"))?;

    if let Some(version) = applied_versions
        .iter()
        .map(ToString::to_string)
        .find(|version| !known_versions.contains(version))
    {
        return Err(format!(
            "database schema is not supported by this Fini binary. Fini version: {}; unknown database migration: {version}. {}",
            env!("CARGO_PKG_VERSION"),
            unsupported_schema_guidance()
        ));
    }

    Ok(())
}

fn embedded_migration_versions() -> Result<BTreeSet<String>, String> {
    <Migrations as MigrationSource<Sqlite>>::migrations(&Migrations::new(Path::new("fini.db")))
        .map_err(|err| format!("failed to read embedded database migrations: {err}"))
        .map(|migrations| {
            migrations
                .into_iter()
                .map(|migration| migration.name().version().to_string())
                .collect()
        })
}

/// The app's database file: `FINI_DB_PATH`, or `fini.db` in the app data
/// folder. Makes the folder when it is missing.
#[cfg(any(feature = "ui-plane", test))]
pub fn app_db_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let db_path = if std::env::var_os("FINI_DB_PATH").is_some() {
        db_default_path()
    } else {
        app_data_dir(app).join("fini.db")
    };
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create app data dir: {err}"))?;
    }
    Ok(db_path)
}

#[cfg(test)]
pub fn temp_db_path(label: &str) -> std::path::PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time went backwards")
        .as_nanos();
    let folder = std::env::temp_dir().join(format!("fini-{label}-{unique}"));
    std::fs::create_dir_all(&folder).expect("create the test data folder");
    folder.join("fini.db")
}

#[cfg(test)]
#[path = "db/migrations-tests.rs"]
mod migrations_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{quests, spaces};

    fn execute_sql_script(conn: &mut SqliteConnection, script: &str) {
        for statement in script.split(';') {
            let sql = statement.trim();
            if sql.is_empty() {
                continue;
            }
            diesel::sql_query(sql)
                .execute(conn)
                .expect("execute SQL statement from script");
        }
    }

    fn is_uuid_like(value: &str) -> bool {
        value.len() == 36
            && value.as_bytes()[8] == b'-'
            && value.as_bytes()[13] == b'-'
            && value.as_bytes()[18] == b'-'
            && value.as_bytes()[23] == b'-'
    }

    #[test]
    fn built_in_space_ids_exist_after_migration() {
        let db_path = temp_db_path("built-in-space-ids-exist-after-migration");
        let mut conn = open_db_at_path(&db_path);

        let ids: Vec<String> = spaces::table
            .select(spaces::id)
            .load(&mut conn)
            .expect("load spaces ids");

        assert!(
            ids.iter().any(|id| id == "1"),
            "Personal space id=1 must exist"
        );
        assert!(
            ids.iter().any(|id| id == "2"),
            "Family space id=2 must exist"
        );
        assert!(ids.iter().any(|id| id == "3"), "Work space id=3 must exist");

        let _ = std::fs::remove_file(db_path);
    }

    /// Migration 28 (ADR-0012) turns each series into one quest with the
    /// series id, and its closed occurrence rows into marks. Creates the
    /// v0.3.17 schema, seeds its series rows, and runs the real SQL forward.
    #[test]
    fn migration_28_turns_each_series_into_one_quest_with_marks() {
        use crate::schema::{focus_history, quest_occurrences, reminders};
        use diesel::connection::SimpleConnection;

        let db_path = temp_db_path("migration-28-series-to-marks");
        let mut conn = migrations_tests::open_prior_db(&db_path, "00000000000027");

        conn.batch_execute(
            "
            INSERT INTO quest_series (id, space_id, title, description, repeat_rule, active, created_at, updated_at, is_checklist, priority, energy) VALUES
                ('gym', '1', 'Gym', NULL, '{\"preset\":\"daily\"}', 1, '2026-10-01T00:00:00Z', '2026-10-01T00:00:00Z', 0, 2, 2),
                ('pack', '1', 'Pack', '- [ ] headphones <!--k=a1-->', '{\"preset\":\"daily\"}', 1, '2026-10-01T00:00:00Z', '2026-10-01T00:00:00Z', 1, 2, 2);
            INSERT INTO quests (id, space_id, title, description, status, due, due_time, repeat_rule, completed_at, created_at, updated_at, series_id, period_key, is_checklist) VALUES
                ('gym-1', '1', 'Gym', NULL, 'completed', '2026-10-01', '20:00', '{\"preset\":\"daily\"}', '2026-10-01T20:05:00Z', '2026-10-01T00:00:00Z', '2026-10-01T20:05:00Z', 'gym', '2026-10-01', 0),
                ('gym-2', '1', 'Gym', NULL, 'abandoned', '2026-10-02', '20:00', '{\"preset\":\"daily\"}', NULL, '2026-10-02T00:00:00Z', '2026-10-02T21:00:00Z', 'gym', '2026-10-02', 0),
                ('gym-3', '1', 'Gym', NULL, 'active', '2026-10-03', '20:00', '{\"preset\":\"daily\"}', NULL, '2026-10-03T00:00:00Z', '2026-10-03T00:00:00Z', 'gym', '2026-10-03', 0),
                ('pack-0', '1', 'Pack', '- [ ] headphones <!--k=a1-->', 'completed', '2026-09-30', NULL, '{\"preset\":\"daily\"}', '2026-09-30T20:00:00Z', '2026-09-30T00:00:00Z', '2026-09-30T20:00:00Z', 'pack', '2026-09-30', 1),
                ('pack-1', '1', 'Pack', '- [x] headphones <!--k=a1-->', 'active', '2026-10-01', NULL, '{\"preset\":\"daily\"}', NULL, '2026-10-01T00:00:00Z', '2026-10-01T08:00:00Z', 'pack', '2026-10-01', 1),
                ('one-time', '1', 'Call bank', NULL, 'active', '2026-10-05', NULL, NULL, NULL, '2026-10-01T00:00:00Z', '2026-10-01T00:00:00Z', NULL, NULL, 0);
            INSERT INTO focus_history (id, quest_id, space_id, trigger, created_at) VALUES ('focus-1', 'gym-3', '1', 'manual', '2026-10-03T09:00:00Z');
            INSERT INTO sync_outbox (event_id, correlation_id, origin_device_id, entity_type, entity_id, space_id, op_type, payload, updated_at, created_at)
                VALUES ('evt-activity', 'c', 'dev', 'checklist_activity', 'act-1', '1', 'upsert', '{\"id\":\"act-1\",\"quest_id\":\"pack-1\"}', 't', 't');
            INSERT INTO reminders (id, quest_id, type, mm_offset, due_at_utc, created_at) VALUES ('reminder-old', 'gym-3', 'relative', 10, '2026-10-03T19:50:00Z', '2026-10-03T00:00:00Z');
            INSERT INTO series_reminder_templates (id, series_id, kind, mm_offset, created_at) VALUES ('template-1', 'gym', 'relative', 10, '2026-10-01T00:00:00Z');
            ",
        )
        .expect("seed v0.3.17 series rows");

        conn.run_pending_migrations(MIGRATIONS)
            .expect("run migration 28 over v0.3.17 series");

        #[allow(clippy::type_complexity)]
        let quests_now: Vec<(
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = quests::table
            .order(quests::id.asc())
            .select((
                quests::id,
                quests::status,
                quests::due,
                quests::due_time,
                quests::description,
            ))
            .load(&mut conn)
            .expect("load quests");
        assert_eq!(
            quests_now,
            vec![
                ("gym".into(), "active".into(), Some("2026-10-03".into()), Some("20:00".into()), None),
                ("one-time".into(), "active".into(), Some("2026-10-05".into()), None, None),
                ("pack".into(), "active".into(), Some("2026-10-01".into()), None, Some("- [ ] headphones <!--k=a1-->".into())),
            ],
            "one quest per series with the series id, dated at its open day; the template keeps no ticks"
        );

        let marks: Vec<(String, String, Option<String>, Option<String>)> = quest_occurrences::table
            .order((
                quest_occurrences::quest_id.asc(),
                quest_occurrences::period_key.asc(),
            ))
            .select((
                quest_occurrences::quest_id,
                quest_occurrences::period_key,
                quest_occurrences::status,
                quest_occurrences::description,
            ))
            .load(&mut conn)
            .expect("load marks");
        assert_eq!(
            marks,
            vec![
                ("gym".into(), "2026-10-01".into(), Some("completed".into()), None),
                ("gym".into(), "2026-10-02".into(), Some("abandoned".into()), None),
                ("pack".into(), "2026-09-30".into(), Some("completed".into()), Some("- [ ] headphones <!--k=a1-->".into())),
                ("pack".into(), "2026-10-01".into(), None, Some("- [x] headphones <!--k=a1-->".into())),
            ],
            "closed days become marks; a checklist day keeps its own copy, also one equal to the template"
        );

        let focus: Vec<String> = focus_history::table
            .select(focus_history::quest_id)
            .load(&mut conn)
            .unwrap();
        assert_eq!(focus, vec!["gym".to_string()], "Focus points at the quest");
        let reminder_rows: Vec<(String, Option<i64>, Option<String>)> = reminders::table
            .select((
                reminders::quest_id,
                reminders::mm_offset,
                reminders::due_at_utc,
            ))
            .load(&mut conn)
            .unwrap();
        assert_eq!(
            reminder_rows,
            vec![("gym".to_string(), Some(10), None)],
            "reminders keep only their rule, on the quest"
        );
        assert!(
            diesel::sql_query("SELECT 1 FROM quest_series")
                .execute(&mut conn)
                .is_err(),
            "quest_series is gone"
        );
        let stale_activity: i64 = crate::schema::sync_outbox::table
            .filter(crate::schema::sync_outbox::entity_type.eq("checklist_activity"))
            .count()
            .get_result(&mut conn)
            .unwrap();
        assert_eq!(
            stale_activity, 0,
            "an activity event that names an old occurrence goes"
        );

        let _ = std::fs::remove_file(db_path);
    }

    /// Migration 23 turns six columns on `paired_devices` into `channels`
    /// rows, and the backfill has to reconstruct what each pair had.
    ///
    /// Three cases, and getting any of them wrong is invisible until a real
    /// person upgrades: a pair that never used Bluetooth must not come back
    /// with a Bluetooth channel offered, a pair that switched Bluetooth off
    /// must find it still off rather than on, and *every* pair must keep
    /// syncing over the network -- defaulting Network off would silently
    /// disconnect every pair in the field on first launch.
    ///
    /// Creates the pre-23 schema, seeds the three cases, then runs the real
    /// SQL forward through Diesel.
    #[test]
    fn migration_23_reconstructs_each_pairs_channels_from_the_old_columns() {
        use crate::schema::channels;

        let db_path = temp_db_path("migration-23-reconstructs-channels");
        let mut conn = migrations_tests::open_prior_db(&db_path, "00000000000022");

        diesel::sql_query(
            "INSERT INTO paired_devices
                 (peer_device_id, display_name, paired_at, pair_state,
                  bluetooth_enabled, bluetooth_disabled_by_user,
                  bluetooth_address, preferred_transport)
             VALUES
                 ('never-used-bt', 'Laptop',  '2026-01-01T00:00:00Z', 'paired', 0, 0, NULL, NULL),
                 ('bt-on',         'Phone',   '2026-01-02T00:00:00Z', 'paired', 1, 0, 'AA:BB:CC:DD:EE:FF', 'bluetooth'),
                 ('bt-switched-off','Tablet', '2026-01-03T00:00:00Z', 'paired', 0, 1, NULL, 'network')",
        )
        .execute(&mut conn)
        .expect("seed the three pre-migration cases");

        conn.run_pending_migrations(MIGRATIONS)
            .expect("re-run migration 23 over pre-existing pairs");

        let rows: Vec<(String, String, bool, Option<String>)> = channels::table
            .select((
                channels::device_id,
                channels::channel_kind,
                channels::enabled,
                channels::address,
            ))
            .order((channels::device_id, channels::channel_kind))
            .load(&mut conn)
            .expect("load the backfilled channels");

        assert_eq!(
            rows,
            vec![
                (
                    "bt-on".to_string(),
                    "bluetooth".to_string(),
                    true,
                    Some("AA:BB:CC:DD:EE:FF".to_string())
                ),
                ("bt-on".to_string(), "network".to_string(), true, None),
                (
                    "bt-switched-off".to_string(),
                    "bluetooth".to_string(),
                    false,
                    None
                ),
                (
                    "bt-switched-off".to_string(),
                    "network".to_string(),
                    true,
                    None
                ),
                (
                    "never-used-bt".to_string(),
                    "network".to_string(),
                    true,
                    None
                ),
            ],
            "every pair keeps Network on; Bluetooth appears only where it was actually set up, \
             switched off where the person had switched it off"
        );

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn deleting_custom_space_reassigns_quests_to_personal() {
        let db_path = temp_db_path("deleting-custom-space-reassigns-quests-to-personal");
        let mut conn = open_db_at_path(&db_path);

        diesel::insert_into(spaces::table)
            .values((
                spaces::id.eq("test-custom-space"),
                spaces::name.eq("Custom"),
                spaces::item_order.eq(99_i64),
            ))
            .execute(&mut conn)
            .expect("insert custom space");

        diesel::insert_into(quests::table)
            .values((
                quests::space_id.eq("test-custom-space"),
                quests::title.eq("reassign-on-delete"),
            ))
            .execute(&mut conn)
            .expect("insert quest in custom space");

        diesel::delete(spaces::table.find("test-custom-space"))
            .execute(&mut conn)
            .expect("delete custom space");

        let rows: Vec<String> = quests::table
            .filter(quests::title.eq("reassign-on-delete"))
            .select(quests::space_id)
            .load(&mut conn)
            .expect("query reassigned quest");

        assert_eq!(rows.len(), 1, "quest must still exist");
        assert_eq!(
            rows[0], "1",
            "deleting custom space must reassign quest space_id to 1"
        );

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn database_with_unknown_migration_is_rejected() {
        let db_path = temp_db_path("database-with-unknown-migration-is-rejected");

        let mut conn = SqliteConnection::establish(db_path.to_str().expect("valid temp db path"))
            .expect("open db path");

        diesel::sql_query(
            "CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
                version VARCHAR(50) PRIMARY KEY NOT NULL,
                run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&mut conn)
        .expect("create migrations metadata table");
        diesel::sql_query(
            "INSERT INTO __diesel_schema_migrations (version) VALUES ('99999999999999')",
        )
        .execute(&mut conn)
        .expect("seed unknown future migration version");
        drop(conn);

        let err = match try_open_db_at_path(&db_path) {
            Ok(_) => panic!("database with unknown migration must be rejected"),
            Err(err) => err,
        };

        assert!(
            err.contains("database schema is not supported by this Fini binary"),
            "error should explain unsupported schema, got: {err}"
        );
        assert!(
            err.contains("Fini version:"),
            "error should include Fini version, got: {err}"
        );
        assert!(
            err.contains("99999999999999"),
            "error should include unknown migration version, got: {err}"
        );

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn v2_numeric_id_db_migrates_to_text_ids_without_data_loss() {
        let db_path = temp_db_path("v2-numeric-id-db-migrates-to-text-ids");

        let mut conn = SqliteConnection::establish(db_path.to_str().expect("valid temp db path"))
            .expect("open v2 db path");

        diesel::sql_query("PRAGMA foreign_keys = ON")
            .execute(&mut conn)
            .expect("enable foreign keys on v2 db");

        execute_sql_script(
            &mut conn,
            include_str!("../../migrations/00000000000001_init/up.sql"),
        );
        execute_sql_script(
            &mut conn,
            include_str!("../../migrations/00000000000002_quest_model_v2/up.sql"),
        );

        diesel::sql_query(
            "CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
                version VARCHAR(50) PRIMARY KEY NOT NULL,
                run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&mut conn)
        .expect("create migrations metadata table");
        diesel::sql_query(
            "INSERT INTO __diesel_schema_migrations (version) VALUES
                ('00000000000001'),
                ('00000000000002')",
        )
        .execute(&mut conn)
        .expect("seed applied v2 migration versions");

        diesel::sql_query("INSERT INTO spaces (id, name, item_order) VALUES (7, 'V2 Custom', 7)")
            .execute(&mut conn)
            .expect("insert v2 custom space");
        diesel::sql_query(
            "INSERT INTO quests (id, space_id, title, description, status, energy, priority, pinned, created_at, updated_at)
             VALUES (55, 7, 'V2 Quest', 'before migration', 'active', 'medium', 1, 0, datetime('now'), datetime('now'))",
        )
        .execute(&mut conn)
        .expect("insert v2 quest row");
        drop(conn);

        let mut conn = open_db_at_path(&db_path);

        let migrated_space_id: String = spaces::table
            .filter(spaces::name.eq("V2 Custom"))
            .select(spaces::id)
            .first(&mut conn)
            .expect("load migrated v2 space id");
        assert_ne!(migrated_space_id, "1");
        assert_ne!(migrated_space_id, "2");
        assert_ne!(migrated_space_id, "3");
        assert!(
            is_uuid_like(&migrated_space_id),
            "v2 custom space id must become UUID"
        );

        let migrated_rows: Vec<(String, String, Option<String>)> = quests::table
            .filter(quests::title.eq("V2 Quest"))
            .select((quests::id, quests::space_id, quests::description))
            .load(&mut conn)
            .expect("load migrated v2 quest");

        assert_eq!(
            migrated_rows.len(),
            1,
            "v2 quest must still exist after migration"
        );
        let (quest_id, quest_space_id, description) = &migrated_rows[0];
        assert!(is_uuid_like(quest_id), "v2 quest id must become UUID");
        assert_eq!(
            quest_space_id, &migrated_space_id,
            "v2 quest must keep space membership"
        );
        assert_eq!(
            description.as_deref(),
            Some("before migration"),
            "v2 quest payload must be preserved"
        );

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn v2_custom_work_space_migrates_without_duplicate_work() {
        let db_path = temp_db_path("v2-custom-work-space-migrates-without-duplicate-work");

        let mut conn = SqliteConnection::establish(db_path.to_str().expect("valid temp db path"))
            .expect("open v2 db path");

        diesel::sql_query("PRAGMA foreign_keys = ON")
            .execute(&mut conn)
            .expect("enable foreign keys on v2 db");

        execute_sql_script(
            &mut conn,
            include_str!("../../migrations/00000000000001_init/up.sql"),
        );
        execute_sql_script(
            &mut conn,
            include_str!("../../migrations/00000000000002_quest_model_v2/up.sql"),
        );

        diesel::sql_query(
            "CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
                version VARCHAR(50) PRIMARY KEY NOT NULL,
                run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&mut conn)
        .expect("create migrations metadata table");
        diesel::sql_query(
            "INSERT INTO __diesel_schema_migrations (version) VALUES
                ('00000000000001'),
                ('00000000000002')",
        )
        .execute(&mut conn)
        .expect("seed applied v2 migration versions");

        diesel::sql_query("INSERT INTO spaces (id, name, item_order) VALUES (2, 'Work', 2)")
            .execute(&mut conn)
            .expect("insert v2 custom work space");
        diesel::sql_query(
            "INSERT INTO quests (id, space_id, title, status, energy, priority, pinned, created_at, updated_at)
             VALUES (77, 2, 'V2 Work Quest', 'active', 'medium', 1, 0, datetime('now'), datetime('now'))",
        )
        .execute(&mut conn)
        .expect("insert quest in v2 custom work space");

        conn.run_pending_migrations(MIGRATIONS)
            .expect("run pending migrations from v2 state");

        let work_count = spaces::table
            .filter(spaces::name.eq("Work"))
            .count()
            .get_result::<i64>(&mut conn)
            .expect("count Work spaces");
        let family_count = spaces::table
            .filter(spaces::name.eq("Family"))
            .count()
            .get_result::<i64>(&mut conn)
            .expect("count Family spaces");

        assert_eq!(
            work_count, 1,
            "migration must not create duplicate Work spaces"
        );
        assert_eq!(family_count, 1, "migration must produce one Family space");

        let quest_space_id: String = quests::table
            .filter(quests::title.eq("V2 Work Quest"))
            .select(quests::space_id)
            .first(&mut conn)
            .expect("load migrated work quest space id");
        assert_eq!(
            quest_space_id, "3",
            "v2 Work-named custom space should map to built-in Work id=3"
        );

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn repair_migration_fixes_duplicate_work_from_buggy_v4_state() {
        let db_path = temp_db_path("repair-migration-fixes-duplicate-work-from-buggy-v4-state");

        let mut conn = SqliteConnection::establish(db_path.to_str().expect("valid temp db path"))
            .expect("open post-v4 db path");

        diesel::sql_query("PRAGMA foreign_keys = ON")
            .execute(&mut conn)
            .expect("enable foreign keys");

        diesel::sql_query(
            "CREATE TABLE spaces (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                item_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            )",
        )
        .execute(&mut conn)
        .expect("create spaces table for simulated v4 state");

        diesel::sql_query(
            "CREATE TABLE quests (
                id TEXT PRIMARY KEY NOT NULL,
                space_id TEXT NOT NULL DEFAULT '1' REFERENCES spaces(id) ON DELETE SET DEFAULT,
                title TEXT NOT NULL,
                description TEXT,
                status TEXT NOT NULL DEFAULT 'active',
                energy TEXT NOT NULL DEFAULT 'medium',
                priority INTEGER NOT NULL DEFAULT 1,
                pinned BOOLEAN NOT NULL DEFAULT 0,
                due TEXT,
                due_time TEXT,
                repeat_rule TEXT,
                completed_at TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            )",
        )
        .execute(&mut conn)
        .expect("create quests table for simulated v4 state");

        diesel::sql_query(
            "CREATE TABLE __diesel_schema_migrations (
                version VARCHAR(50) PRIMARY KEY NOT NULL,
                run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&mut conn)
        .expect("create migrations metadata table");
        diesel::sql_query(
            "INSERT INTO __diesel_schema_migrations (version) VALUES
                ('00000000000001'),
                ('00000000000002'),
                ('00000000000003'),
                ('00000000000004')",
        )
        .execute(&mut conn)
        .expect("seed metadata to simulated v4 state");

        diesel::insert_into(spaces::table)
            .values(&vec![
                (
                    spaces::id.eq("1"),
                    spaces::name.eq("Personal"),
                    spaces::item_order.eq(0_i64),
                ),
                (
                    spaces::id.eq("2"),
                    spaces::name.eq("Work"),
                    spaces::item_order.eq(1_i64),
                ),
                (
                    spaces::id.eq("3"),
                    spaces::name.eq("Work"),
                    spaces::item_order.eq(2_i64),
                ),
            ])
            .execute(&mut conn)
            .expect("insert simulated duplicate-Work spaces");

        conn.run_pending_migrations(MIGRATIONS)
            .expect("apply repair migration");

        let id2_name: String = spaces::table
            .find("2")
            .select(spaces::name)
            .first(&mut conn)
            .expect("load repaired id=2 name");
        let work_count = spaces::table
            .filter(spaces::name.eq("Work"))
            .count()
            .get_result::<i64>(&mut conn)
            .expect("count Work spaces after repair");

        assert_eq!(
            id2_name, "Family",
            "repair migration must convert duplicate Work in id=2 to Family"
        );
        assert_eq!(
            work_count, 1,
            "repair migration must leave a single Work space"
        );

        let _ = std::fs::remove_file(db_path);
    }
}

#[cfg(test)]
mod write_lock_tests {
    use super::*;

    fn seed_space(conn: &mut SqliteConnection, id: &str) {
        diesel::sql_query(format!(
            "INSERT INTO spaces (id, name, created_at) VALUES ('{id}', 'S', '2026-01-01T00:00:00Z')"
        ))
        .execute(conn)
        .expect("seed space");
    }

    /// The same race, with the transaction taking the write lock up front.
    ///
    /// `immediate_transaction` asks for the write lock on `BEGIN` rather
    /// than on the first write, so there is no read snapshot to go stale
    /// and nothing for SQLite to refuse. A second writer now waits its turn
    /// against `busy_timeout` instead of failing, which is the behaviour
    /// everyone assumed they already had.
    #[test]
    fn an_immediate_transaction_keeps_the_write_lock_it_was_given() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("fini.db");
        let mut writer = open_db_at_path(&path);
        let mut other = open_db_at_path(&path);
        seed_space(&mut writer, "space-a");

        let outcome: Result<(), diesel::result::Error> = writer.immediate_transaction(|writer| {
            diesel::sql_query("SELECT COUNT(*) FROM spaces").execute(&mut *writer)?;
            // The other connection cannot slip a commit in here: this one
            // already holds the write lock, so its own write still lands.
            diesel::sql_query("UPDATE spaces SET name = 'T' WHERE id = 'space-a'")
                .execute(&mut *writer)?;
            Ok(())
        });

        outcome.expect("an immediate transaction must not lose its own write lock");

        // And the database is usable afterwards, by the connection that was
        // kept out while it ran.
        seed_space(&mut other, "space-b");
    }

    /// The shape behind the `database is locked` that keeps surfacing in CI.
    ///
    /// Both connections carry `busy_timeout = 15000`, so the obvious reading
    /// is that a busy database makes the loser wait fifteen seconds. It does
    /// not. A transaction that begins deferred takes a *read* snapshot on its
    /// first statement; when it later tries to write and another connection
    /// has committed in between, SQLite fails it immediately with
    /// `SQLITE_BUSY_SNAPSHOT`. Waiting cannot help -- the snapshot is already
    /// stale -- so `busy_timeout` is not consulted at all.
    ///
    /// That is exactly what this file's own history describes: a lock error
    /// that "survived both a `busy_timeout` bump (5000 -> 15000) and a
    /// `journal_mode` change with zero effect". It was never a slow holder.
    #[derive(diesel::QueryableByName)]
    struct TextRow {
        #[diesel(sql_type = diesel::sql_types::Text, column_name = journal_mode)]
        value: String,
    }

    #[derive(diesel::QueryableByName)]
    struct IntRow {
        #[diesel(sql_type = diesel::sql_types::Integer, column_name = timeout)]
        value: i32,
    }

    /// What the connection actually ends up configured with.
    #[test]
    fn opening_a_database_applies_every_pragma_it_names() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("fini.db");
        let mut conn = open_db_at_path(&path);

        let journal: Vec<TextRow> = diesel::sql_query("PRAGMA journal_mode")
            .load(&mut conn)
            .expect("read journal_mode");
        let busy: Vec<IntRow> = diesel::sql_query("PRAGMA busy_timeout")
            .load(&mut conn)
            .expect("read busy_timeout");

        assert_eq!(
            journal[0].value.to_lowercase(),
            "wal",
            "journal_mode should be WAL"
        );
        assert_eq!(busy[0].value, 15_000, "busy_timeout should be 15s");
    }

    #[test]
    fn a_deferred_read_then_write_loses_to_a_committed_writer_without_waiting() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("fini.db");
        let mut reader = open_db_at_path(&path);
        let mut writer = open_db_at_path(&path);
        seed_space(&mut reader, "space-a");

        let started = std::time::Instant::now();
        let outcome: Result<(), diesel::result::Error> = reader.transaction(|reader| {
            // A read first: this is what takes the snapshot, and it is the
            // ordinary shape of "look at the row, then update it".
            diesel::sql_query("SELECT COUNT(*) FROM spaces").execute(&mut *reader)?;

            // Someone else commits while we hold that snapshot.
            seed_space(&mut writer, "space-b");

            // Now write. With a deferred transaction this is refused.
            diesel::sql_query("UPDATE spaces SET name = 'T' WHERE id = 'space-a'")
                .execute(&mut *reader)?;
            Ok(())
        });

        let err = outcome.expect_err("the deferred transaction must lose this race");
        assert!(
            err.to_string().to_lowercase().contains("locked")
                || err.to_string().to_lowercase().contains("busy"),
            "expected a lock error, got: {err}"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "it failed immediately rather than waiting out busy_timeout, which is \
             why raising that timeout never helped: {:?}",
            started.elapsed()
        );
    }
}
