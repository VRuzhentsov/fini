use tauri::AppHandle;

use crate::repositories::{QuestRepository, ReminderRepository};
use crate::services::db::DbPool;
use crate::services::reminder::ReminderService;

/// Schedule readable sources at startup and after system resume.
pub fn start(
    app: &AppHandle,
    _db: &DbPool,
    _quests: &QuestRepository,
    _reminders: &ReminderRepository,
    service: &ReminderService,
) {
    if !service.is_running() {
        return;
    }
    if let Err(error) = service.reconcile_sources(app) {
        log::warn!("[reconciler] could not reconcile reminders: {error}");
    }
}
