use super::{DbDataSource, LocalWrite};
use crate::models::SpaceMapping;
use crate::services::db::utc_now;
use std::sync::Arc;

pub type SpaceMappingRow = (String, Option<String>, Option<String>, String);

#[derive(Clone)]
pub struct SpaceMappingRepository {
    db: Arc<dyn DbDataSource>,
}
impl SpaceMappingRepository {
    pub fn new(db: Arc<dyn DbDataSource>) -> Self {
        Self { db }
    }
    pub fn active(&self, peer: &str) -> Result<Vec<String>, String> {
        self.db.read(|db| {
            Ok(db
                .list_mappings()?
                .into_iter()
                .filter(|row| row.peer_device_id == peer && row.end_of_sync_at.is_none())
                .map(|row| row.space_id)
                .collect())
        })
    }
    pub fn all(&self, peer: &str) -> Result<Vec<String>, String> {
        self.db.read(|db| {
            Ok(db
                .list_mappings()?
                .into_iter()
                .filter(|row| row.peer_device_id == peer)
                .map(|row| row.space_id)
                .collect())
        })
    }
    /// Space id, last sync, end, and enabled moment.
    pub fn rows(&self, peer: &str) -> Result<Vec<SpaceMappingRow>, String> {
        self.db.read(|db| {
            Ok(db
                .list_mappings()?
                .into_iter()
                .filter(|row| row.peer_device_id == peer)
                .map(|row| {
                    (
                        row.space_id,
                        row.last_synced_at,
                        row.end_of_sync_at,
                        row.enabled_at,
                    )
                })
                .collect())
        })
    }
    pub fn is_active(&self, peer: &str, space: &str) -> Result<bool, String> {
        Ok(self.active(peer)?.iter().any(|id| id == space))
    }
    pub fn stop(&self, peer: &str, spaces: &[String], ended_at: &str) -> Result<(), String> {
        self.db.write_transaction(|db| {
            for mut row in db
                .list_mappings()?
                .into_iter()
                .filter(|row| row.peer_device_id == peer && spaces.contains(&row.space_id))
            {
                row.end_of_sync_at = Some(ended_at.to_string());
                db.write(LocalWrite::Mapping(row))?;
            }
            Ok(())
        })
    }
    pub fn start(&self, peer: &str, spaces: &[String]) -> Result<(), String> {
        self.db.write_transaction(|db| {
            let existing = db.list_mappings()?;
            let now = utc_now();
            for space in spaces {
                let mut row = existing
                    .iter()
                    .find(|row| row.peer_device_id == peer && &row.space_id == space)
                    .cloned()
                    .unwrap_or_else(|| SpaceMapping {
                        peer_device_id: peer.to_string(),
                        space_id: space.clone(),
                        enabled_at: now.clone(),
                        last_synced_at: None,
                        end_of_sync_at: None,
                    });
                row.enabled_at = now.clone();
                row.last_synced_at = None;
                row.end_of_sync_at = None;
                db.write(LocalWrite::Mapping(row))?;
            }
            Ok(())
        })
    }
    pub fn record_synced(&self, peer: &str, space: &str, at: &str) -> Result<(), String> {
        self.db.write_transaction(|db| {
            if let Some(mut row) = db
                .list_mappings()?
                .into_iter()
                .find(|row| row.peer_device_id == peer && row.space_id == space)
            {
                if row
                    .last_synced_at
                    .as_deref()
                    .is_none_or(|current| current < at)
                {
                    row.last_synced_at = Some(at.to_string());
                    db.write(LocalWrite::Mapping(row))?;
                }
            }
            Ok(())
        })
    }
    pub fn space_peers(&self, space: &str) -> Result<Vec<String>, String> {
        self.db.read(|db| {
            Ok(db
                .list_mappings()?
                .into_iter()
                .filter(|row| row.space_id == space)
                .map(|row| row.peer_device_id)
                .collect())
        })
    }
    pub fn move_space(&self, from: &str, to: &str) -> Result<(), String> {
        self.db.write_transaction(|db| {
            let rows = db.list_mappings()?;
            for mut row in rows.iter().filter(|row| row.space_id == from).cloned() {
                let peer = row.peer_device_id.clone();
                row.space_id = to.to_string();
                row.enabled_at = utc_now();
                if !rows
                    .iter()
                    .any(|other| other.peer_device_id == peer && other.space_id == to)
                {
                    db.write(LocalWrite::Mapping(row))?;
                }
                db.write(LocalWrite::DeleteMapping(peer, from.to_string()))?;
            }
            Ok(())
        })
    }
}
