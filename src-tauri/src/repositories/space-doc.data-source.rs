use crate::models::{Quest, QuestOccurrence, Space};

/// The stored space data. Reads include deleted keys; repositories select
/// one copy per quest id before they apply public filters.
pub trait SpaceDocDataSource: Send + Sync {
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
}
