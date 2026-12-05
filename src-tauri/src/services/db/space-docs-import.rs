//! Version 32 reads the historical SQL rows and writes full Loro snapshots.
//! Keep these writes fixed. They do not use the current storage adapter.
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use diesel::connection::BoxableConnection;
use diesel::migration::{
    Migration, MigrationMetadata, MigrationName, MigrationSource, MigrationVersion,
};
use diesel::prelude::*;
use diesel::sqlite::Sqlite;
use loro::{ExportMode, LoroDoc, LoroMap, LoroText, LoroValue};

use super::MIGRATIONS;
use crate::models::{Quest, QuestOccurrence, Space};
use crate::schema::{quest_occurrences, quests, spaces};

pub struct Migrations {
    data_dir: PathBuf,
}

impl Migrations {
    pub fn new(db_path: &Path) -> Self {
        let parent = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Self {
            data_dir: parent.into(),
        }
    }
}

impl MigrationSource<Sqlite> for Migrations {
    fn migrations(&self) -> diesel::migration::Result<Vec<Box<dyn Migration<Sqlite>>>> {
        let embedded = <_ as MigrationSource<Sqlite>>::migrations(&MIGRATIONS)?;
        let mut migrations: Vec<Box<dyn Migration<Sqlite>>> = embedded
            .into_iter()
            .map(|migration| {
                if migration.name().version().to_string() == "00000000000028" {
                    Box::new(SqlMigration { migration }) as Box<dyn Migration<Sqlite>>
                } else {
                    migration
                }
            })
            .collect();
        migrations.push(Box::new(SpaceDocsImport {
            data_dir: self.data_dir.clone(),
        }));
        migrations.sort_by(|a, b| a.name().version().cmp(&b.name().version()));
        Ok(migrations)
    }
}

/// Migration 28 has SQL BEGIN/COMMIT statements. Startup now owns that
/// transaction, so this adapter removes only those two exact statements.
struct SqlMigration {
    migration: Box<dyn Migration<Sqlite>>,
}

impl Migration<Sqlite> for SqlMigration {
    fn run(&self, conn: &mut dyn BoxableConnection<Sqlite>) -> diesel::migration::Result<()> {
        let sql = include_str!("../../../migrations/00000000000028_quest_occurrences/up.sql")
            .replace("\nBEGIN;\n", "\n")
            .replace("\nCOMMIT;\n", "\n");
        conn.batch_execute(&sql).map_err(Into::into)
    }
    fn revert(&self, conn: &mut dyn BoxableConnection<Sqlite>) -> diesel::migration::Result<()> {
        self.migration.revert(conn)
    }
    fn metadata(&self) -> &dyn MigrationMetadata {
        self.migration.metadata()
    }
    fn name(&self) -> &dyn MigrationName {
        self.migration.name()
    }
}

pub struct SpaceDocsImport {
    data_dir: PathBuf,
}

impl fmt::Display for SpaceDocsImport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("00000000000032_space_docs_import")
    }
}

impl MigrationName for SpaceDocsImport {
    fn version(&self) -> MigrationVersion<'_> {
        MigrationVersion::from("00000000000032")
    }
}

impl MigrationMetadata for SpaceDocsImport {}

impl Migration<Sqlite> for SpaceDocsImport {
    fn run(&self, conn: &mut dyn BoxableConnection<Sqlite>) -> diesel::migration::Result<()> {
        let conn = conn
            .downcast_mut::<SqliteConnection>()
            .ok_or("expected SQLite connection")?;
        self.import(conn).map_err(Into::into)
    }

    fn revert(&self, _conn: &mut dyn BoxableConnection<Sqlite>) -> diesel::migration::Result<()> {
        Ok(())
    }
    fn metadata(&self) -> &dyn MigrationMetadata {
        self
    }
    fn name(&self) -> &dyn MigrationName {
        self
    }
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = spaces)]
struct SpaceRow {
    id: String,
    name: String,
    item_order: i64,
    created_at: String,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = quests)]
struct QuestRow {
    id: String,
    space_id: String,
    title: String,
    description: Option<String>,
    status: String,
    energy: i64,
    priority: i64,
    due: Option<String>,
    due_time: Option<String>,
    repeat_rule: Option<String>,
    completed_at: Option<String>,
    order_rank: String,
    focus_enter_count: i64,
    created_at: String,
    updated_at: String,
    is_checklist: bool,
    checklist_base: Option<String>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = quest_occurrences)]
struct QuestOccurrenceRow {
    quest_id: String,
    period_key: String,
    status: Option<String>,
    closed_at: Option<String>,
    title: Option<String>,
    description: Option<String>,
    energy: Option<i64>,
    priority: Option<i64>,
    due_time: Option<String>,
    checklist_base: Option<String>,
    created_at: String,
    updated_at: String,
}

impl SpaceDocsImport {
    fn import(&self, conn: &mut SqliteConnection) -> Result<(), String> {
        let spaces = spaces::table
            .select(SpaceRow::as_select())
            .load::<SpaceRow>(conn)
            .map_err(|e| e.to_string())?;
        let quests = quests::table
            .select(QuestRow::as_select())
            .load::<QuestRow>(conn)
            .map_err(|e| e.to_string())?;
        let days = quest_occurrences::table
            .select(QuestOccurrenceRow::as_select())
            .load::<QuestOccurrenceRow>(conn)
            .map_err(|e| e.to_string())?;
        for space in &spaces {
            let mut parts = Path::new(&space.id).components();
            if space.id.is_empty()
                || space.id.contains('\\')
                || !matches!(parts.next(), Some(Component::Normal(_)))
                || parts.next().is_some()
            {
                return Err(format!("invalid historical space id: {:?}", space.id));
            }
        }
        let root = self.data_dir.join("spaces");
        // Startup holds SQLite IMMEDIATE access. Only a pending migration
        // reaches this reset; a waiting opener sees the committed version.
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        Self::sync_directory(&self.data_dir)?;
        for space in &spaces {
            let doc = LoroDoc::new();
            let meta = doc.get_map("meta");
            meta.insert("name", space.name.as_str())
                .map_err(|e| e.to_string())?;
            meta.insert("created_at", space.created_at.as_str())
                .map_err(|e| e.to_string())?;
            for quest in quests.iter().filter(|q| q.space_id == space.id) {
                Self::write_quest(
                    &doc.get_map("quests")
                        .ensure_mergeable_map(&quest.id)
                        .map_err(|e| e.to_string())?,
                    quest,
                )?;
                for day in days.iter().filter(|d| d.quest_id == quest.id) {
                    Self::write_occurrence(
                        &doc.get_map("occurrences")
                            .ensure_mergeable_map(&format!("{}/{}", day.quest_id, day.period_key))
                            .map_err(|e| e.to_string())?,
                        day,
                    )?;
                }
            }
            doc.commit();
            let bytes = doc
                .export(ExportMode::Snapshot)
                .map_err(|e| e.to_string())?;
            let folder = root.join(&space.id);
            fs::create_dir_all(folder.join("updates")).map_err(|e| e.to_string())?;
            Self::sync_directory(&root)?;
            Self::sync_directory(&folder)?;
            let mut file = tempfile::NamedTempFile::new_in(&folder).map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            file.as_file().sync_all().map_err(|e| e.to_string())?;
            file.persist(folder.join("snapshot.bin"))
                .map_err(|e| e.to_string())?;
            Self::sync_directory(&folder)?;
        }
        Self::sync_directory(&root)
    }

    fn sync_directory(path: &Path) -> Result<(), String> {
        #[cfg(unix)]
        File::open(path)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }

    fn energy_name(value: i64) -> &'static str {
        match value {
            1 => "small",
            3 => "large",
            _ => "medium",
        }
    }
    fn priority_name(value: i64) -> &'static str {
        match value {
            1 => "low",
            3 => "high",
            _ => "medium",
        }
    }

    fn write_optional(map: &LoroMap, key: &str, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(value) => map.insert(key, value),
            None => map.insert(key, LoroValue::Null),
        }
        .map_err(|e| e.to_string())
    }

    fn description(value: &str) -> String {
        let mut output = String::new();
        let mut rest = value;
        while let Some(start) = rest.find("<!--k=") {
            let Some(end) = rest[start..].find("-->") else {
                break;
            };
            output.push_str(&rest[..start]);
            rest = &rest[start + end + 3..];
        }
        output.push_str(rest);
        output
    }

    fn write_description(map: &LoroMap, description: Option<&str>) -> Result<(), String> {
        match description {
            None => map
                .insert("description", LoroValue::Null)
                .map_err(|e| e.to_string()),
            Some(value) => {
                let text = map
                    .insert_container("description", LoroText::new())
                    .map_err(|e| e.to_string())?;
                text.update(&Self::description(value), Default::default())
                    .map_err(|e| e.to_string())
            }
        }
    }

    fn write_quest(map: &LoroMap, quest: &QuestRow) -> Result<(), String> {
        for (key, value) in [
            ("title", quest.title.as_str()),
            ("status", quest.status.as_str()),
            ("energy", Self::energy_name(quest.energy)),
            ("priority", Self::priority_name(quest.priority)),
            ("order_rank", quest.order_rank.as_str()),
            ("created_at", quest.created_at.as_str()),
            ("updated_at", quest.updated_at.as_str()),
        ] {
            map.insert(key, value).map_err(|e| e.to_string())?;
        }
        for (key, value) in [
            ("due", quest.due.as_deref()),
            ("due_time", quest.due_time.as_deref()),
            ("repeat_rule", quest.repeat_rule.as_deref()),
            ("completed_at", quest.completed_at.as_deref()),
            ("deleted_at", None),
        ] {
            Self::write_optional(map, key, value)?;
        }
        Self::write_description(map, quest.description.as_deref())
    }

    fn write_occurrence(map: &LoroMap, day: &QuestOccurrenceRow) -> Result<(), String> {
        for (key, value) in [
            ("status", day.status.as_deref()),
            ("closed_at", day.closed_at.as_deref()),
            ("title", day.title.as_deref()),
            ("energy", day.energy.map(Self::energy_name)),
            ("priority", day.priority.map(Self::priority_name)),
            ("due_time", day.due_time.as_deref()),
        ] {
            Self::write_optional(map, key, value)?;
        }
        Self::write_description(map, day.description.as_deref())?;
        map.insert("created_at", day.created_at.as_str())
            .map_err(|e| e.to_string())?;
        map.insert("updated_at", day.updated_at.as_str())
            .map_err(|e| e.to_string())
    }
}

impl QuestRow {
    fn quest(self) -> Quest {
        let description = self.description.map(|s| SpaceDocsImport::description(&s));
        // These historical fields have no current stored equivalent.
        let _ = (
            self.focus_enter_count,
            self.is_checklist,
            self.checklist_base,
        );
        Quest {
            id: self.id,
            space_id: self.space_id,
            title: self.title,
            is_checklist: description.as_deref().is_some_and(|s| {
                s.lines().any(|line| {
                    line.trim_start().starts_with("- [ ] ")
                        || line.trim_start().starts_with("- [x] ")
                        || line.trim_start().starts_with("- [X] ")
                })
            }),
            description,
            status: self.status,
            energy: self.energy,
            priority: self.priority,
            due: self.due,
            due_time: self.due_time,
            repeat_rule: self.repeat_rule,
            completed_at: self.completed_at,
            order_rank: self.order_rank,
            focus_enter_count: 0,
            created_at: self.created_at,
            updated_at: self.updated_at,
            deleted_at: None,
        }
    }
}

impl QuestOccurrenceRow {
    fn occurrence(self) -> QuestOccurrence {
        let _ = self.checklist_base;
        QuestOccurrence {
            quest_id: self.quest_id,
            period_key: self.period_key,
            status: self.status,
            closed_at: self.closed_at,
            title: self.title,
            description: self.description.map(|s| SpaceDocsImport::description(&s)),
            energy: self.energy,
            priority: self.priority,
            due_time: self.due_time,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

pub fn list_old_spaces(conn: &mut SqliteConnection) -> Result<Vec<Space>, String> {
    spaces::table
        .select(SpaceRow::as_select())
        .load::<SpaceRow>(conn)
        .map(|rows| {
            rows.into_iter()
                .map(|row| Space {
                    id: row.id,
                    name: row.name,
                    item_order: row.item_order,
                    created_at: row.created_at,
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

pub fn list_old_quests(conn: &mut SqliteConnection) -> Result<Vec<Quest>, String> {
    quests::table
        .select(QuestRow::as_select())
        .load::<QuestRow>(conn)
        .map(|rows| rows.into_iter().map(QuestRow::quest).collect())
        .map_err(|e| e.to_string())
}

pub fn list_old_occurrences(conn: &mut SqliteConnection) -> Result<Vec<QuestOccurrence>, String> {
    quest_occurrences::table
        .select(QuestOccurrenceRow::as_select())
        .load::<QuestOccurrenceRow>(conn)
        .map(|rows| {
            rows.into_iter()
                .map(QuestOccurrenceRow::occurrence)
                .collect()
        })
        .map_err(|e| e.to_string())
}
