use std::collections::HashSet;

use diesel::prelude::*;
use tauri::AppHandle;

use crate::models::{ListQuestsInput, Quest, QuestFilter, Reminder};
use crate::repositories::{QuestRepository, ReminderRepository};
use crate::schema::{notification_snoozes, reminders};
use crate::services::db::DbPool;
use crate::services::notification;
use crate::services::reminder::ReminderService;

/// Schedule device reminders at startup and after system resume.
pub fn start(
    app: &AppHandle,
    db: &DbPool,
    quests: &QuestRepository,
    reminders: &ReminderRepository,
    service: &ReminderService,
) {
    if let Err(error) = service.import_notification_data(app) {
        log::warn!("[reconciler] could not import quest data: {error}");
        return;
    }
    // Keep these ids for this pass even when a past-due snooze fires now.
    let rows = {
        let mut conn = db.connection();
        notification_snoozes::table
            .select(notification_snoozes::reminder_id)
            .load::<String>(&mut *conn)
    };
    let snoozed: HashSet<String> = match rows {
        Ok(rows) => rows.into_iter().collect(),
        Err(error) => {
            log::warn!("[reconciler] could not read snoozes: {error}");
            return;
        }
    };

    // Enumerate device rows only. Read each quest through its selected doc.
    let rows = {
        let mut conn = db.connection();
        reminders::table
            .select(Reminder::as_select())
            .load::<Reminder>(&mut *conn)
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("[reconciler] could not read reminders: {error}");
            return;
        }
    };
    for row in rows {
        let result = service.schedule_reminder(app, &row, snoozed.contains(&row.id));
        if let Err(error) = result {
            log::warn!(
                "[reconciler] could not schedule reminder {}: {error}",
                row.id
            );
        }
    }

    // Cancel unavailable quests before checking their snoozes.
    notification::schedule_snoozed_reminders(app);

    // The existing bridge also covers an imported quest with no reminder row.
    let quests = match unscheduled_quests(quests, reminders) {
        Ok(quests) => quests,
        Err(error) => {
            log::warn!("[reconciler] could not read unscheduled quests: {error}");
            return;
        }
    };
    for quest in quests {
        if let Err(error) = service.schedule_reminders(app, &quest.id) {
            log::warn!(
                "[reconciler] could not schedule quest {}: {error}",
                quest.id
            );
        }
    }
}

fn unscheduled_quests(
    quests: &QuestRepository,
    reminders: &ReminderRepository,
) -> Result<Vec<Quest>, String> {
    let rows = quests.list(ListQuestsInput {
        filter: QuestFilter {
            status: Some("active".to_string()),
            ..Default::default()
        },
        ..Default::default()
    })?;
    let mut ids = HashSet::new();
    let mut result = Vec::new();
    for quest in rows {
        if quest.due.is_some()
            && ids.insert(quest.id.clone())
            && reminders.list(&quest.id)?.is_empty()
        {
            result.push(quest);
        }
    }
    Ok(result)
}
