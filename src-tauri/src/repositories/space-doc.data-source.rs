use crate::models::{Quest, QuestOccurrence, Space};

/// The stored space data. Reads include deleted keys; repositories select
/// one copy per quest id before they apply public filters.
#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpaceLoadState {
    Unloaded,
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, serde::Serialize)]
pub struct SpaceStatus {
    pub id: String,
    pub name: Option<String>,
    pub state: SpaceLoadState,
    pub error: Option<String>,
}

pub trait SpaceDocDataSource: Send + Sync {
    /// Global reads use the current local membership, not folder presence.
    fn set_local_data(&self, _db: std::sync::Arc<dyn super::DbDataSource>) {}
    fn space_status(&self, id: &str) -> Result<SpaceStatus, String> {
        let space = self.space(id)?;
        Ok(SpaceStatus {
            id: id.into(),
            name: Some(space.name),
            state: SpaceLoadState::Ready,
            error: None,
        })
    }
    fn space(&self, id: &str) -> Result<Space, String> {
        self.list_spaces()?
            .into_iter()
            .find(|space| space.id == id)
            .ok_or_else(|| format!("space not found: {id}"))
    }
    /// Read the stored space doc into its cache; a valid cache needs no read.
    /// An explicit call can read again after failure. It does not reset data or start services.
    fn start_space(&self, id: &str) -> Result<(), String> {
        self.space(id).map(|_| ())
    }
    fn close(&self) {}
    fn compare_space_files(&self, id: &str) -> Result<(), String> {
        self.space(id).map(|_| ())
    }
    /// Release a cache after a confirmed local membership removal; never delete bytes.
    fn release_space(&self, _id: &str) {}
    fn list_spaces(&self) -> Result<Vec<Space>, String>;
    fn list_quests(&self, space_id: &str) -> Result<Vec<Quest>, String>;
    fn list_occurrences(&self, space_id: &str) -> Result<Vec<QuestOccurrence>, String>;
    fn get_quest(&self, id: &str) -> Result<Option<Quest>, String>;
    fn create_space(&self, space: &Space) -> Result<(), String>;
    fn update_space(&self, space: &Space) -> Result<(), String>;
    fn delete_space(&self, space_id: &str) -> Result<(), String>;
    fn write_quest(&self, space_id: &str, quest: &Quest) -> Result<(), String>;
    fn delete_quest(&self, space_id: &str, quest_id: &str) -> Result<(), String>;
    fn write_occurrence(&self, space_id: &str, occurrence: &QuestOccurrence) -> Result<(), String>;
    fn delete_occurrence(
        &self,
        space_id: &str,
        quest_id: &str,
        period_key: &str,
    ) -> Result<(), String>;
    fn version_vector(&self, space_id: &str) -> Result<Vec<u8>, String>;
    fn compare_version_vector(&self, space_id: &str, peer: &[u8]) -> Result<bool, String>;
    fn export_updates(&self, space_id: &str, peer: &[u8]) -> Result<Vec<u8>, String>;
    fn import_updates(&self, space_id: &str, bytes: &[u8]) -> Result<(), String>;
    fn export_snapshot(&self, space_id: &str) -> Result<Vec<u8>, String>;
    /// Read archive values in isolation. Never merge an archive into a live doc.
    fn import_snapshot(
        &self,
        space_id: &str,
        bytes: &[u8],
    ) -> Result<(Space, Vec<Quest>, Vec<QuestOccurrence>), String>;
    /// Return changed space ids, including added and removed space folders.
    fn compare_update_files(&self) -> Result<Vec<String>, String>;
    fn export_snapshot_file(&self, space_id: &str) -> Result<(), String>;
    fn list_history(&self, quest_id: &str, field: &str) -> Result<Vec<Quest>, String>;
    fn space_history(
        &self,
        space_id: &str,
        quest_id: &str,
        field: &str,
    ) -> Result<Vec<Quest>, String> {
        let _ = space_id;
        Err(format!(
            "space history is not supported for quest {quest_id}, field {field}"
        ))
    }
}

/// A read and write scope. It never substitutes an empty result for a failed source.
pub struct SpaceDocScope {
    source: std::sync::Arc<dyn SpaceDocDataSource>,
    ids: Vec<String>,
}

impl SpaceDocScope {
    pub fn new(source: std::sync::Arc<dyn SpaceDocDataSource>, ids: Vec<String>) -> Self {
        Self { source, ids }
    }
    fn check(&self, id: &str) -> Result<(), String> {
        if self.ids.iter().any(|selected| selected == id) {
            Ok(())
        } else {
            Err(format!("space is outside the requested scope: {id}"))
        }
    }
}

impl SpaceDocDataSource for SpaceDocScope {
    fn set_local_data(&self, db: std::sync::Arc<dyn super::DbDataSource>) {
        self.source.set_local_data(db);
    }
    fn compare_space_files(&self, id: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.compare_space_files(id)
    }
    fn list_spaces(&self) -> Result<Vec<Space>, String> {
        self.ids.iter().map(|id| self.source.space(id)).collect()
    }
    fn space(&self, id: &str) -> Result<Space, String> {
        self.check(id)?;
        self.source.space(id)
    }
    fn space_status(&self, id: &str) -> Result<SpaceStatus, String> {
        self.check(id)?;
        self.source.space_status(id)
    }
    fn start_space(&self, id: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.start_space(id)
    }
    fn list_quests(&self, id: &str) -> Result<Vec<Quest>, String> {
        self.check(id)?;
        self.source.list_quests(id)
    }
    fn list_occurrences(&self, id: &str) -> Result<Vec<QuestOccurrence>, String> {
        self.check(id)?;
        self.source.list_occurrences(id)
    }
    fn get_quest(&self, id: &str) -> Result<Option<Quest>, String> {
        let mut candidates = Vec::new();
        for space_id in &self.ids {
            candidates.extend(
                self.source
                    .list_quests(space_id)?
                    .into_iter()
                    .filter(|quest| quest.id == id),
            );
            // The first space is the displayed quest's source, not a move destination.
            if !candidates.is_empty() {
                break;
            }
        }
        Ok(candidates.into_iter().min_by(|a, b| {
            (
                a.moved_to.is_none(),
                a.deleted_at.is_some(),
                a.space_id.as_bytes(),
            )
                .cmp(&(
                    b.moved_to.is_none(),
                    b.deleted_at.is_some(),
                    b.space_id.as_bytes(),
                ))
        }))
    }
    fn create_space(&self, space: &Space) -> Result<(), String> {
        self.check(&space.id)?;
        self.source.create_space(space)
    }
    fn update_space(&self, space: &Space) -> Result<(), String> {
        self.check(&space.id)?;
        self.source.update_space(space)
    }
    fn delete_space(&self, id: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.delete_space(id)
    }
    fn write_quest(&self, id: &str, quest: &Quest) -> Result<(), String> {
        self.check(id)?;
        self.source.write_quest(id, quest)
    }
    fn delete_quest(&self, id: &str, quest: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.delete_quest(id, quest)
    }
    fn write_occurrence(&self, id: &str, day: &QuestOccurrence) -> Result<(), String> {
        self.check(id)?;
        self.source.write_occurrence(id, day)
    }
    fn delete_occurrence(&self, id: &str, quest: &str, day: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.delete_occurrence(id, quest, day)
    }
    fn version_vector(&self, id: &str) -> Result<Vec<u8>, String> {
        self.check(id)?;
        self.source.version_vector(id)
    }
    fn compare_version_vector(&self, id: &str, peer: &[u8]) -> Result<bool, String> {
        self.check(id)?;
        self.source.compare_version_vector(id, peer)
    }
    fn export_updates(&self, id: &str, peer: &[u8]) -> Result<Vec<u8>, String> {
        self.check(id)?;
        self.source.export_updates(id, peer)
    }
    fn import_updates(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        self.check(id)?;
        self.source.import_updates(id, bytes)
    }
    fn export_snapshot(&self, id: &str) -> Result<Vec<u8>, String> {
        self.check(id)?;
        self.source.export_snapshot(id)
    }
    fn import_snapshot(
        &self,
        id: &str,
        bytes: &[u8],
    ) -> Result<(Space, Vec<Quest>, Vec<QuestOccurrence>), String> {
        self.check(id)?;
        self.source.import_snapshot(id, bytes)
    }
    fn compare_update_files(&self) -> Result<Vec<String>, String> {
        Err("file comparison requires the complete source".into())
    }
    fn export_snapshot_file(&self, id: &str) -> Result<(), String> {
        self.check(id)?;
        self.source.export_snapshot_file(id)
    }
    fn list_history(&self, quest: &str, field: &str) -> Result<Vec<Quest>, String> {
        match self.get_quest(quest)? {
            Some(selected) => self.source.space_history(&selected.space_id, quest, field),
            None => Ok(Vec::new()),
        }
    }
    fn space_history(&self, id: &str, quest: &str, field: &str) -> Result<Vec<Quest>, String> {
        self.check(id)?;
        self.source.space_history(id, quest, field)
    }
}
