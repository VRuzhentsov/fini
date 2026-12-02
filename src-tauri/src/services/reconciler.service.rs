use std::collections::HashSet;

use chrono::Utc;
use diesel::prelude::*;
use tauri::AppHandle;

use crate::models::{ListQuestsInput, Quest, QuestFilter, Reminder};
use crate::repositories::{QuestRepository, ReminderRepository, SpaceDocDataSource};
use crate::schema::{focus_history, notification_snoozes, reminders};
use crate::services::db::DbPool;
use crate::services::notification;
use crate::services::reminder::ReminderService;

/// Schedule device reminders at startup and after system resume.
pub fn start(
    app: &AppHandle,
    db: &DbPool,
    quests: &QuestRepository,
    reminders: &ReminderRepository,
    docs: &dyn SpaceDocDataSource,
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
        let result = schedule_reminder(
            app,
            db,
            quests,
            reminders,
            docs,
            service,
            &row,
            snoozed.contains(&row.id),
        );
        if let Err(error) = result {
            log::warn!(
                "[reconciler] could not schedule reminder {}: {error}",
                row.id
            );
        }
    }

    // Cancel absent quests before snooze reads can delete their reminder rows.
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

fn schedule_reminder(
    app: &AppHandle,
    db: &DbPool,
    quests: &QuestRepository,
    reminders: &ReminderRepository,
    docs: &dyn SpaceDocDataSource,
    service: &ReminderService,
    row: &Reminder,
    snoozed: bool,
) -> Result<(), String> {
    let Some(stored) = docs.get_quest(&row.quest_id)? else {
        return service.delete_reminders(app, &row.quest_id);
    };
    if stored.deleted_at.is_some() {
        return service.cancel_quest_notifications(app, &stored.id);
    }
    let (stored, space) = quests.get_quest_space(&row.quest_id)?;
    if stored.status != "active" || (stored.due.is_none() && !quests.is_repeating(&stored.id)?) {
        return service.delete_reminders(app, &stored.id);
    }
    // A snooze owns this reminder's timer and must not also fire the base alarm.
    if snoozed {
        return Ok(());
    }
    let reminder = reminders.get(&row.id)?;
    let now = Utc::now();
    if let Some(quest) = quests.missed_reminder_occurrence(&stored, |day| {
        reminder.moment(day).is_some_and(|at| at <= now)
    })? {
        if let Some((quest, space)) = service.notification_target(app, &reminder, &quest)? {
            if !has_focus_history(&mut db.connection(), &quest, &reminder)? {
                if let Some(at) = reminder.moment(&quest) {
                    let at = at.format("%Y-%m-%dT%H:%M:%SZ").to_string();
                    quests.record_focus_history(
                        &quest.id,
                        &quest.space_id,
                        "reminder",
                        Some(&at),
                    )?;
                    notification::show_reminder(app, &reminder, &quest, &space);
                }
            }
        }
    }

    // Re-arm existing future rows too, not only rows created by the bridge.
    let target = if quests.is_repeating(&stored.id)? {
        service.armed_day(&stored.id)?
    } else {
        Some(stored)
    };
    if target.is_none() {
        return service.delete_reminders(app, &reminder.quest_id);
    }
    notification::cancel_timer(app, &reminder.id);
    if let Some(id) = &reminder.scheduled_notification_id {
        notification::cancel_reminder(app, id);
    }
    let notification_id = target.as_ref().and_then(|quest| {
        reminder
            .moment(quest)
            .filter(|at| *at > Utc::now())
            .and_then(|_| notification::schedule_reminder(app, &reminder, quest, &space))
    });
    reminders.set_scheduled_notification_id(&reminder.id, notification_id.as_deref())?;
    Ok(())
}

fn has_focus_history(
    conn: &mut SqliteConnection,
    quest: &Quest,
    reminder: &Reminder,
) -> Result<bool, String> {
    let Some(at) = reminder.moment(quest) else {
        return Ok(false);
    };
    let at = at.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    diesel::select(diesel::dsl::exists(
        focus_history::table
            .filter(focus_history::quest_id.eq(&quest.id))
            .filter(focus_history::trigger.eq("reminder"))
            .filter(focus_history::created_at.eq(at)),
    ))
    .get_result(conn)
    .map_err(|error| error.to_string())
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
