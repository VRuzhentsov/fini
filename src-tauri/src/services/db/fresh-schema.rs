//! The fixed SQL schema and direct document creation for an empty database.
use std::path::Path;

use diesel::connection::SimpleConnection;
use diesel::migration::MigrationSource;
use diesel::prelude::*;
use diesel_migrations::MigrationHarness;
use sha2::{Digest, Sha256};

use super::{utc_now, Migrations};
use crate::models::{ChannelKind, Space};
use crate::repositories::{LoroSpaceDocDataSource, SpaceDocDataSource};
use crate::schema::{channel_kinds, settings, spaces};
use crate::services::settings::ThemeMode;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FreshSchema {
    created_at: String,
}

impl FreshSchema {
    pub(super) const VERSION: &str = "00000000000032";

    pub(super) fn is_fresh(conn: &mut SqliteConnection) -> Result<bool, String> {
        if !conn
            .applied_migrations()
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            return Ok(false);
        }
        let count = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
            "(SELECT COUNT(*) FROM sqlite_master WHERE name NOT GLOB 'sqlite_*' AND name != '__diesel_schema_migrations')",
        ))
        .get_result::<i64>(conn)
        .map_err(|e| e.to_string())?;
        if count != 0 {
            return Err(
                "unversioned database contains application objects; existing data is unchanged"
                    .into(),
            );
        }
        Ok(true)
    }

    pub(super) fn new(record: Option<&serde_json::Value>) -> Result<Self, String> {
        match record {
            Some(record) => Self::from_seed(&record["fresh_seed"]),
            None => Ok(Self {
                created_at: utc_now(),
            }),
        }
    }

    pub(super) fn from_seed(seed: &serde_json::Value) -> Result<Self, String> {
        let seed: Self = serde_json::from_value(seed.clone())
            .map_err(|e| format!("invalid fresh schema seed: {e}"))?;
        let date = chrono::DateTime::parse_from_rfc3339(&seed.created_at)
            .map_err(|e| format!("invalid fresh schema seed date: {e}"))?;
        if date
            .with_timezone(&chrono::Utc)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
            != seed.created_at
        {
            return Err("fresh schema seed date must use UTC seconds".into());
        }
        Ok(seed)
    }

    fn spaces(&self) -> Vec<Space> {
        [("1", "Personal", 0), ("2", "Family", 1), ("3", "Work", 2)]
            .into_iter()
            .map(|(id, name, item_order)| Space {
                id: id.into(),
                name: name.into(),
                item_order,
                created_at: self.created_at.clone(),
            })
            .collect()
    }

    pub(super) fn source_hash(&self) -> Result<String, String> {
        let bytes = serde_json::to_vec(&self.spaces()).map_err(|e| e.to_string())?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub(super) fn create_sql(&self, conn: &mut SqliteConnection) -> Result<(), String> {
        conn.batch_execute(include_str!("schema-32.sql"))
            .map_err(|e| e.to_string())?;
        for space in self.spaces() {
            diesel::insert_into(spaces::table)
                .values((
                    spaces::id.eq(space.id),
                    spaces::name.eq(space.name),
                    spaces::item_order.eq(space.item_order),
                    spaces::created_at.eq(space.created_at),
                ))
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
        diesel::insert_into(settings::table)
            .values((
                settings::key.eq("theme"),
                settings::value.eq(ThemeMode::System.as_str()),
            ))
            .execute(conn)
            .map_err(|e| e.to_string())?;
        for kind in [ChannelKind::Network, ChannelKind::Bluetooth] {
            diesel::insert_into(channel_kinds::table)
                .values(channel_kinds::code.eq(kind.code()))
                .execute(conn)
                .map_err(|e| e.to_string())?;
        }
        for migration in Migrations::new(Path::new("fini.db"))
            .migrations()
            .map_err(|e| e.to_string())?
        {
            let version = migration.name().version().to_string();
            if version.as_str() <= Self::VERSION {
                diesel::sql_query("INSERT INTO __diesel_schema_migrations (version) VALUES (?)")
                    .bind::<diesel::sql_types::Text, _>(version)
                    .execute(conn)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub(super) fn create_docs(&self, data_dir: &Path) -> Result<(), String> {
        let source = LoroSpaceDocDataSource::new(data_dir)?;
        for space in self.spaces() {
            source.create_space(&space)?;
        }
        Ok(())
    }
}
