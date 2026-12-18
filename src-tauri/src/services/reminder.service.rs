#[cfg(any(feature = "ui-plane", test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg(feature = "ui-plane")]
use crate::commands::ReadyState as State;
#[cfg(any(feature = "ui-plane", test))]
use crate::models::{NotificationSnooze, QuestOccurrence};
#[cfg(any(feature = "ui-plane", test))]
use std::collections::{HashMap, HashSet};
#[cfg(any(feature = "ui-plane", test))]
use std::sync::Mutex;
#[cfg(any(feature = "ui-plane", test))]
use tauri::AppHandle;
#[cfg(all(any(feature = "ui-plane", test), not(mobile)))]
use tauri::Manager;

use crate::models::{CreateReminderInput, Quest, Reminder, UpdateReminderInput};
use crate::repositories::{QuestRepository, ReminderRepository, SpaceDocDataSource};
use crate::services::db::DbPool;
#[cfg(any(feature = "ui-plane", test))]
use crate::services::notification;

/// Keeps device reminders consistent with the selected quest.
pub struct ReminderService {
    reminders: Arc<ReminderRepository>,
    quests: Arc<QuestRepository>,
    docs: Arc<dyn SpaceDocDataSource>,
    #[cfg(any(feature = "ui-plane", test))]
    stopped: Arc<AtomicBool>,
    #[cfg(any(feature = "ui-plane", test))]
    operations: Arc<(Mutex<usize>, std::sync::Condvar)>,
    #[cfg(any(feature = "ui-plane", test))]
    space_ids: Vec<String>,
    #[cfg(any(feature = "ui-plane", test))]
    pool: DbPool,
    #[cfg(any(feature = "ui-plane", test))]
    notification_rows: Arc<Mutex<HashMap<String, NotificationRows>>>,
}

/// Accepted device rows and the document state that gave them their target.
#[cfg(any(feature = "ui-plane", test))]
struct NotificationRows {
    order: u64,
    quest: Quest,
    occurrences: Vec<QuestOccurrence>,
    reminders: Vec<Reminder>,
    snoozes: Vec<NotificationSnooze>,
}

#[cfg(any(feature = "ui-plane", test))]
impl NotificationRows {
    fn is_current(
        &self,
        quest: &Quest,
        occurrences: &[QuestOccurrence],
        reminders: &[Reminder],
    ) -> bool {
        self.quest == *quest
            && self.occurrences.as_slice() == occurrences
            && self.reminders.len() == reminders.len()
            && self.reminders.iter().all(|saved| {
                reminders.iter().any(|row| {
                    saved.id == row.id
                        && saved.quest_id == row.quest_id
                        && saved.kind == row.kind
                        && saved.mm_offset == row.mm_offset
                        && saved.due_at_utc == row.due_at_utc
                        && saved.created_at == row.created_at
                })
            })
    }
}

/// Keeps reminder command and callback storage open until the operation returns.
#[cfg(any(feature = "ui-plane", test))]
pub(crate) struct ReminderOperation {
    operations: Arc<(Mutex<usize>, std::sync::Condvar)>,
}

#[cfg(any(feature = "ui-plane", test))]
impl Drop for ReminderOperation {
    fn drop(&mut self) {
        let (operations, completed) = self.operations.as_ref();
        let mut count = operations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *count -= 1;
        completed.notify_all();
    }
}

impl ReminderService {
    #[cfg(any(feature = "ui-plane", test))]
    pub fn scoped(&self, ids: &[String]) -> Result<Self, String> {
        let quests = Arc::new(self.quests.scoped(ids)?);
        let docs: Arc<dyn SpaceDocDataSource> = if ids.is_empty() {
            self.docs.clone()
        } else {
            Arc::new(crate::repositories::SpaceDocScope::new(
                self.docs.clone(),
                ids.to_vec(),
            ))
        };
        Ok(Self {
            reminders: Arc::new(self.reminders.new_scope(docs.clone())),
            quests,
            docs,
            pool: self.pool.clone(),
            stopped: self.stopped.clone(),
            operations: self.operations.clone(),
            space_ids: ids.to_vec(),
            notification_rows: self.notification_rows.clone(),
        })
    }

    pub fn new(
        reminders: Arc<ReminderRepository>,
        quests: Arc<QuestRepository>,
        docs: Arc<dyn SpaceDocDataSource>,
        pool: DbPool,
    ) -> Self {
        #[cfg(not(any(feature = "ui-plane", test)))]
        let _ = pool;
        Self {
            reminders,
            quests,
            docs,
            #[cfg(any(feature = "ui-plane", test))]
            stopped: Arc::new(AtomicBool::new(false)),
            #[cfg(any(feature = "ui-plane", test))]
            operations: Arc::new((Mutex::new(0), std::sync::Condvar::new())),
            #[cfg(any(feature = "ui-plane", test))]
            space_ids: Vec::new(),
            #[cfg(any(feature = "ui-plane", test))]
            pool,
            #[cfg(any(feature = "ui-plane", test))]
            notification_rows: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn stop(&self) {
        let _operations = self
            .operations
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.stopped.store(true, Ordering::Release);
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn start_operation(&self) -> Result<ReminderOperation, String> {
        let mut count = self
            .operations
            .0
            .lock()
            .map_err(|error| error.to_string())?;
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        *count += 1;
        Ok(ReminderOperation {
            operations: self.operations.clone(),
        })
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn shutdown(&self) {
        self.stop();
        let (operations, completed) = self.operations.as_ref();
        let mut count = operations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *count != 0 {
            count = completed
                .wait(count)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn is_running(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn import_notifications<T>(
        &self,
        bus: &crate::services::event_bus_service::EventBus,
        write: impl FnOnce() -> Result<(T, Vec<String>, Vec<NotificationSnooze>), String>,
    ) -> Result<T, String> {
        self.write_notifications(bus, true, write, |_| {})
    }

    /// Exclude notification updates until accepted rows and timers have an owner.
    #[cfg(any(feature = "ui-plane", test))]
    fn write_notifications<T>(
        &self,
        bus: &crate::services::event_bus_service::EventBus,
        imported: bool,
        write: impl FnOnce() -> Result<(T, Vec<String>, Vec<NotificationSnooze>), String>,
        schedule: impl FnOnce(&T),
    ) -> Result<T, String> {
        let mut imports = self
            .notification_rows
            .lock()
            .map_err(|error| error.to_string())?;
        let (result, quest_ids, snoozes) = write()?;
        let order = bus.create_notification_order();
        for id in &quest_ids {
            imports.remove(id);
            let Some(quest) = self.quests.find_active(id)? else {
                continue;
            };
            let reminders = self.reminders.stored_reminders(id)?;
            let now = chrono::Utc::now();
            let accepted = snoozes
                .iter()
                .filter(|row| {
                    row.fire_at_utc
                        .parse::<chrono::DateTime<chrono::Utc>>()
                        .is_ok_and(|at| at > now)
                        && reminders
                            .iter()
                            .any(|reminder| reminder.id == row.reminder_id)
                })
                .cloned()
                .collect::<Vec<_>>();
            if accepted.is_empty() {
                continue;
            }
            imports.insert(
                id.clone(),
                NotificationRows {
                    order,
                    quest,
                    occurrences: self.quests.occurrences(id)?,
                    reminders,
                    snoozes: accepted,
                },
            );
        }
        if !imported {
            if !self.is_running() {
                return Err("reminder service is stopped".into());
            }
            let accepted = snoozes.iter().all(|row| {
                imports.values().any(|rows| {
                    rows.snoozes.iter().any(|saved| {
                        saved.reminder_id == row.reminder_id
                            && saved.fire_at_utc == row.fire_at_utc
                            && saved.created_at == row.created_at
                    })
                })
            });
            if !accepted {
                return Err("snooze target is absent".into());
            }
        }
        schedule(&result);
        // Backup callers still hold the comparison lock. Publish before its release.
        if imported && !quest_ids.is_empty() {
            bus.publish(crate::models::Event::RemindersImported { quest_ids });
        }
        Ok(result)
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn snooze_notification(
        &self,
        bus: &crate::services::event_bus_service::EventBus,
        id: &str,
        minutes: i64,
        schedule: impl FnOnce(Reminder, Quest, String),
    ) -> Result<(), String> {
        use crate::schema::notification_snoozes;
        use diesel::prelude::*;

        self.write_notifications(
            bus,
            false,
            || {
                if !self.is_running() {
                    return Err("reminder service is stopped".into());
                }
                let Some((reminder, quest, _)) = self.notification_data(id)? else {
                    return Ok((None, Vec::new(), Vec::new()));
                };
                let row = NotificationSnooze {
                    reminder_id: id.to_string(),
                    fire_at_utc: (chrono::Utc::now() + chrono::Duration::minutes(minutes))
                        .format("%Y-%m-%dT%H:%M:%SZ")
                        .to_string(),
                    created_at: crate::services::db::utc_now(),
                };
                {
                    let mut conn = self.pool.connection();
                    diesel::insert_into(notification_snoozes::table)
                        .values(&crate::models::InsertNotificationSnooze {
                            reminder_id: row.reminder_id.clone(),
                            fire_at_utc: row.fire_at_utc.clone(),
                            created_at: row.created_at.clone(),
                        })
                        .on_conflict(notification_snoozes::reminder_id)
                        .do_update()
                        .set((
                            notification_snoozes::fire_at_utc.eq(&row.fire_at_utc),
                            notification_snoozes::created_at.eq(&row.created_at),
                        ))
                        .execute(&mut *conn)
                        .map_err(|error| error.to_string())?;
                }
                let quest_ids = vec![quest.id.clone()];
                Ok((
                    Some((reminder, quest, row.fire_at_utc.clone())),
                    quest_ids,
                    vec![row],
                ))
            },
            |target| {
                if let Some((reminder, quest, fire_at)) = target {
                    schedule(reminder.clone(), quest.clone(), fire_at.clone());
                }
            },
        )
        .map(|_| ())
    }

    /// A later edit cancels accepted snoozes. Older queued events keep the
    /// accepted rows without writing them again.
    #[cfg(any(feature = "ui-plane", test))]
    fn accepted_snoozes(
        &self,
        quest_id: &str,
        imports: &mut HashMap<String, NotificationRows>,
        notification_order: Option<u64>,
    ) -> Result<Vec<NotificationSnooze>, String> {
        use crate::schema::notification_snoozes;
        use diesel::prelude::*;

        let Some(imported) = imports.get(quest_id) else {
            return Ok(Vec::new());
        };
        if notification_order.is_some_and(|order| order > imported.order) {
            imports.remove(quest_id);
            return Ok(Vec::new());
        }
        let quest = self.docs.get_quest(quest_id)?;
        let is_current = match quest {
            Some(quest) => imported.is_current(
                &quest,
                &self.quests.occurrences(quest_id)?,
                &self.reminders.stored_reminders(quest_id)?,
            ),
            None => false,
        };
        if !is_current {
            imports.remove(quest_id);
            return Ok(Vec::new());
        }
        let rows = notification_snoozes::table
            .select(NotificationSnooze::as_select())
            .load::<NotificationSnooze>(&mut *self.pool.connection())
            .map_err(|error| error.to_string())?;
        let accepted = imported
            .snoozes
            .iter()
            .filter(|saved| {
                rows.iter().any(|row| {
                    row.reminder_id == saved.reminder_id
                        && row.fire_at_utc == saved.fire_at_utc
                        && row.created_at == saved.created_at
                })
            })
            .cloned()
            .collect::<Vec<_>>();
        if accepted.is_empty() {
            imports.remove(quest_id);
        }
        Ok(accepted)
    }

    /// The CLI changes rows only. A deleted stored key keeps its rows.
    #[cfg(any(feature = "cli-plane", test))]
    pub fn update_reminders(&self, quest_id: &str) -> Result<(), String> {
        match self.reminder_target(quest_id)? {
            Some(_) => self.update_due_reminder(quest_id).map(|_| ()),
            None => {
                if self
                    .docs
                    .get_quest(quest_id)?
                    .is_none_or(|quest| quest.deleted_at.is_some())
                {
                    return Ok(());
                }
                self.delete_quest_reminders(quest_id)
            }
        }
    }

    pub fn update_due_reminder(&self, quest_id: &str) -> Result<Reminder, String> {
        self.quests.get(quest_id)?;
        self.reminders.update_due_reminder(quest_id)
    }

    pub fn delete_quest_reminders(&self, quest_id: &str) -> Result<(), String> {
        self.reminders.delete_quest_reminders(quest_id)
    }

    pub fn get(&self, id: &str) -> Result<Reminder, String> {
        let reminder = self.reminders.get(id)?;
        self.quests.get(&reminder.quest_id)?;
        Ok(reminder)
    }

    /// Read moments through a live quest, never through an orphan row.
    pub fn list(&self, quest_id: &str) -> Result<Vec<Reminder>, String> {
        let Some(stored) = self.docs.get_quest(quest_id)? else {
            return Ok(Vec::new());
        };
        if stored.deleted_at.is_some() {
            return Ok(Vec::new());
        }
        let target = self.shown_quest(quest_id)?;
        Ok(self
            .reminders
            .list(quest_id)?
            .into_iter()
            .map(|reminder| match &target {
                Some(quest) => reminder.with_moment(quest),
                None => reminder,
            })
            .collect())
    }

    #[cfg(any(feature = "cli-plane", test))]
    pub fn create(&self, input: CreateReminderInput) -> Result<Reminder, String> {
        self.quests.get(&input.quest_id)?;
        let reminder = self.reminders.create(input)?;
        self.shown_reminder(reminder)
    }

    pub fn update(&self, id: &str, input: UpdateReminderInput) -> Result<Reminder, String> {
        self.get(id)?;
        self.reminders.update(id, input)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.reminders.delete(id)
    }

    fn shown_quest(&self, quest_id: &str) -> Result<Option<Quest>, String> {
        if self.quests.is_repeating(quest_id)? {
            self.armed_day(quest_id)
        } else {
            self.quests.get(quest_id).map(Some)
        }
    }

    /// The first open day with a reminder moment still to come.
    pub fn armed_day(&self, quest_id: &str) -> Result<Option<Quest>, String> {
        let reminders = self.reminders.list(quest_id)?;
        let now = chrono::Utc::now();
        self.quests.reminder_occurrence(quest_id, |day| {
            if reminders.is_empty() {
                return day.due_at().is_some_and(|at| at > now);
            }
            reminders
                .iter()
                .any(|reminder| reminder.moment(day).is_some_and(|at| at > now))
        })
    }

    fn shown_reminder(&self, reminder: Reminder) -> Result<Reminder, String> {
        Ok(match self.shown_quest(&reminder.quest_id)? {
            Some(quest) => reminder.with_moment(&quest),
            None => reminder,
        })
    }

    fn reminder_target(&self, quest_id: &str) -> Result<Option<Quest>, String> {
        let Some(stored) = self.docs.get_quest(quest_id)? else {
            return Ok(None);
        };
        if stored.deleted_at.is_some() {
            return Ok(None);
        }
        let quest = self.quests.get(quest_id)?;
        if quest.status != "active" {
            return Ok(None);
        }
        if self.quests.is_repeating(quest_id)? {
            return self.armed_day(quest_id);
        }
        Ok(quest.due.is_some().then_some(quest))
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn import_notification_data(&self, app: &AppHandle) -> Result<(), String> {
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        if !self.space_ids.is_empty() {
            for id in &self.space_ids {
                self.docs.compare_space_files(id)?;
            }
            return Ok(());
        }
        #[cfg(not(mobile))]
        {
            use crate::services::space_sync_service::SpaceSyncService;

            if let Some(sync) = app.try_state::<Arc<SpaceSyncService>>() {
                for id in sync.compare_cli_updates()? {
                    self.schedule_reminders(app, &id)?;
                }
            } else {
                // Startup can precede the event bus and SpaceSync composition.
                self.docs.compare_update_files()?;
            }
        }
        #[cfg(mobile)]
        let _ = app;
        Ok(())
    }

    /// Import durable CLI writes before reading a notification target.
    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn notification_context(
        &self,
        app: &AppHandle,
        id: &str,
    ) -> Result<Option<(Reminder, Quest, crate::models::Space)>, String> {
        self.import_notification_data(app)?;
        self.notification_data(id)
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn notification_data(
        &self,
        id: &str,
    ) -> Result<Option<(Reminder, Quest, crate::models::Space)>, String> {
        let reminder = self.reminders.get(id)?;
        let Some(stored) = self.docs.get_quest(&reminder.quest_id)? else {
            self.delete_quest_reminders(&reminder.quest_id)?;
            return Ok(None);
        };
        if stored.deleted_at.is_some() {
            return Ok(None);
        }
        let (stored, space) = self.quests.get_quest_space(&reminder.quest_id)?;
        if stored.status != "active" {
            return Ok(None);
        }
        let now = chrono::Utc::now();
        let target = self.quests.missed_reminder_occurrence(&stored, |day| {
            reminder.moment(day).is_some_and(|at| at <= now)
        })?;
        let target = match target {
            Some(quest) => Some(quest),
            None => self.reminder_target(&stored.id)?,
        };
        Ok(target
            .filter(|quest| {
                quest.status == "active" && quest.due.is_some() && reminder.moment(quest).is_some()
            })
            .map(|quest| (reminder, quest, space)))
    }

    /// Read the current row and the same open day immediately before delivery.
    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn notification_target(
        &self,
        app: &AppHandle,
        expected: &Reminder,
        target: &Quest,
    ) -> Result<Option<(Quest, crate::models::Space)>, String> {
        use crate::models::{parse_period_key, RepeatingQuest};

        if self.space_ids.is_empty() {
            return self
                .scoped(std::slice::from_ref(&target.space_id))?
                .notification_target(app, expected, target);
        }
        self.import_notification_data(app)?;
        let current = self.reminders.get(&expected.id)?;
        if current.quest_id != expected.quest_id
            || current.kind != expected.kind
            || current.mm_offset != expected.mm_offset
            || current.due_at_utc != expected.due_at_utc
        {
            return Ok(None);
        }
        let Some(stored) = self.docs.get_quest(&current.quest_id)? else {
            return Ok(None);
        };
        if stored.deleted_at.is_some() {
            return Ok(None);
        }
        let (stored, space) = self.quests.get_quest_space(&current.quest_id)?;
        if stored.status != "active" {
            return Ok(None);
        }
        let marks = self.quests.occurrences(&stored.id)?;
        let quest = match RepeatingQuest::new(&stored, &marks) {
            Some(repeating) => {
                let Some(day) = target.due.as_deref().and_then(parse_period_key) else {
                    return Ok(None);
                };
                let Some(key) = repeating
                    .open_from(day)
                    .next()
                    .filter(|key| Some(key.as_str()) == target.due.as_deref())
                else {
                    return Ok(None);
                };
                repeating.on_day(&key)
            }
            None => stored,
        };
        let moment = current.moment(&quest);
        if quest.status != "active"
            || quest.due.is_none()
            || moment.is_none()
            || moment != expected.moment(target)
        {
            return Ok(None);
        }
        Ok(Some((quest, space)))
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn cancel_scheduled(&self, app: &AppHandle, reminder: &Reminder) {
        if let Some(id) = &reminder.scheduled_notification_id {
            notification::cancel_reminder(app, id);
        }
        notification::cancel_timer(app, &reminder.id);
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn cancel_notifications(
        &self,
        app: &AppHandle,
        quest_id: &str,
        captured: &[Reminder],
    ) -> Result<(), String> {
        let mut imports = self
            .notification_rows
            .lock()
            .map_err(|error| error.to_string())?;
        imports.remove(quest_id);
        self.cancel_notification_rows(app, quest_id, captured, &HashSet::new())
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn cancel_notification_rows(
        &self,
        app: &AppHandle,
        quest_id: &str,
        captured: &[Reminder],
        kept_ids: &HashSet<&str>,
    ) -> Result<(), String> {
        let rows = self.reminders.stored_reminders(quest_id)?;
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        // Timer ids survive a CLI removal of the corresponding reminder row.
        let mut ids: HashSet<String> = notification::cancel_quest_timers(app, quest_id)
            .into_iter()
            .collect();
        for reminder in captured.iter().chain(&rows) {
            self.cancel_scheduled(app, reminder);
            ids.insert(reminder.id.clone());
        }
        let mut conn = self.pool.connection();
        for id in ids {
            if !kept_ids.contains(id.as_str()) {
                notification::cancel_snooze(&mut conn, app, &id);
            }
        }
        Ok(())
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn cancel_event_notifications(
        &self,
        app: &AppHandle,
        quest_id: &str,
        captured: &[Reminder],
        notification_order: Option<u64>,
    ) -> Result<(), String> {
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        // A complete read must prove identity-wide deletion before cancellation.
        if self
            .docs
            .get_quest(quest_id)?
            .is_some_and(|quest| quest.deleted_at.is_none() && quest.moved_to.is_none())
        {
            return self.schedule_notification_rows(app, quest_id, notification_order);
        }
        let mut imports = self
            .notification_rows
            .lock()
            .map_err(|error| error.to_string())?;
        // A queued deletion can precede a backup that restored the same id.
        if !self
            .accepted_snoozes(quest_id, &mut imports, notification_order)?
            .is_empty()
        {
            return Ok(());
        }
        imports.remove(quest_id);
        self.cancel_notification_rows(app, quest_id, captured, &HashSet::new())
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn cancel_quest_notifications(
        &self,
        app: &AppHandle,
        quest_id: &str,
    ) -> Result<(), String> {
        self.cancel_notifications(app, quest_id, &[])
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn delete_reminders(&self, app: &AppHandle, quest_id: &str) -> Result<(), String> {
        self.cancel_quest_notifications(app, quest_id)?;
        self.delete_quest_reminders(quest_id)
    }

    /// Schedule current rows. Keep accepted snoozes while their target is unchanged.
    #[cfg(any(feature = "ui-plane", test))]
    pub fn schedule_reminders(&self, app: &AppHandle, quest_id: &str) -> Result<(), String> {
        self.schedule_notification_rows(app, quest_id, None)
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn schedule_notification_rows(
        &self,
        app: &AppHandle,
        quest_id: &str,
        notification_order: Option<u64>,
    ) -> Result<(), String> {
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        // Read the target and its rows before cancellation. A read error keeps timers.
        let target = self.reminder_target(quest_id)?;
        let stored = self.docs.get_quest(quest_id)?;
        let space = target
            .as_ref()
            .map(|_| {
                self.quests
                    .get_quest_space(quest_id)
                    .map(|(_, space)| space)
            })
            .transpose()?;
        let rows = if target.is_some() {
            self.update_due_reminder(quest_id)?;
            self.reminders.list(quest_id)?
        } else {
            Vec::new()
        };
        let mut imports = self
            .notification_rows
            .lock()
            .map_err(|error| error.to_string())?;
        let mut snoozes = Vec::new();
        for row in self.accepted_snoozes(quest_id, &mut imports, notification_order)? {
            if let Some((reminder, quest, _)) = self.notification_data(&row.reminder_id)? {
                snoozes.push((row, reminder, quest));
            }
        }
        let kept_ids = snoozes
            .iter()
            .map(|(row, _, _)| row.reminder_id.as_str())
            .collect();
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        self.cancel_notification_rows(app, quest_id, &[], &kept_ids)?;
        for (row, reminder, quest) in &snoozes {
            self.reminders
                .set_scheduled_notification_id(&reminder.id, None)?;
            notification::schedule_snooze(
                app,
                reminder.clone(),
                quest.clone(),
                row.fire_at_utc.clone(),
            );
        }
        let Some(quest) = target else {
            if !snoozes.is_empty() || stored.is_none_or(|quest| quest.deleted_at.is_some()) {
                return Ok(());
            }
            return self.delete_quest_reminders(quest_id);
        };
        let space = space.ok_or("reminder space is absent")?;
        for reminder in rows {
            if !self.is_running() {
                return Err("reminder service is stopped".into());
            }
            if kept_ids.contains(reminder.id.as_str()) {
                continue;
            }
            self.cancel_scheduled(app, &reminder);
            let id = reminder
                .moment(&quest)
                .filter(|at| *at > chrono::Utc::now())
                .and_then(|_| notification::schedule_reminder(app, &reminder, &quest, &space));
            self.reminders
                .set_scheduled_notification_id(&reminder.id, id.as_deref())?;
        }
        Ok(())
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn schedule_reminder(
        &self,
        app: &AppHandle,
        row: &Reminder,
        snoozed: bool,
    ) -> Result<(), String> {
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        let Some(stored) = self.docs.get_quest(&row.quest_id)? else {
            return self.cancel_quest_notifications(app, &row.quest_id);
        };
        if stored.deleted_at.is_some() {
            return self.cancel_quest_notifications(app, &stored.id);
        }
        let (stored, space) = self.quests.get_quest_space(&row.quest_id)?;
        if stored.status != "active"
            || (stored.due.is_none() && !self.quests.is_repeating(&stored.id)?)
        {
            return self.delete_reminders(app, &stored.id);
        }
        // A snooze owns this reminder's timer and must not also fire the base alarm.
        if snoozed {
            return Ok(());
        }
        let reminder = self.reminders.get(&row.id)?;
        let now = chrono::Utc::now();
        if let Some(quest) = self.quests.missed_reminder_occurrence(&stored, |day| {
            reminder.moment(day).is_some_and(|at| at <= now)
        })? {
            if let Some((quest, space)) = self.notification_target(app, &reminder, &quest)? {
                if !self.has_focus_history(&quest, &reminder)? {
                    if let Some(at) = reminder.moment(&quest) {
                        let at = at.format("%Y-%m-%dT%H:%M:%SZ").to_string();
                        self.quests.record_focus_history(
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
        let target = if self.quests.is_repeating(&stored.id)? {
            self.armed_day(&stored.id)?
        } else {
            Some(stored)
        };
        if target.is_none() {
            return self.delete_reminders(app, &reminder.quest_id);
        }
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        notification::cancel_timer(app, &reminder.id);
        if let Some(id) = &reminder.scheduled_notification_id {
            notification::cancel_reminder(app, id);
        }
        let notification_id = target.as_ref().and_then(|quest| {
            reminder
                .moment(quest)
                .filter(|at| *at > chrono::Utc::now())
                .and_then(|_| notification::schedule_reminder(app, &reminder, quest, &space))
        });
        self.reminders
            .set_scheduled_notification_id(&reminder.id, notification_id.as_deref())?;
        Ok(())
    }

    #[cfg(any(feature = "ui-plane", test))]
    fn has_focus_history(&self, quest: &Quest, reminder: &Reminder) -> Result<bool, String> {
        use crate::schema::focus_history;
        use diesel::prelude::*;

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
        .get_result(&mut *self.pool.connection())
        .map_err(|error| error.to_string())
    }

    /// Schedule the next day for the delivered row. Other alarms and snoozes keep their timers.
    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn schedule_next_reminder(
        &self,
        app: &AppHandle,
        expected: &Reminder,
        target: &Quest,
    ) -> Result<(), String> {
        if !self.is_running() {
            return Err("reminder service is stopped".into());
        }
        if self.space_ids.is_empty() {
            return self
                .scoped(std::slice::from_ref(&target.space_id))?
                .schedule_next_reminder(app, expected, target);
        }
        self.import_notification_data(app)?;
        let reminder = self.reminders.get(&expected.id)?;
        if reminder.quest_id != expected.quest_id
            || reminder.kind != expected.kind
            || reminder.mm_offset != expected.mm_offset
            || reminder.due_at_utc != expected.due_at_utc
        {
            return Ok(());
        }
        let Some(stored) = self.docs.get_quest(&reminder.quest_id)? else {
            return self.cancel_quest_notifications(app, &reminder.quest_id);
        };
        if stored.deleted_at.is_some() || stored.status != "active" {
            return Ok(());
        }
        let now = chrono::Utc::now();
        let next = self.quests.reminder_occurrence(&stored.id, |day| {
            reminder.moment(day).is_some_and(|at| at > now)
        })?;
        let notification_id = match next {
            Some(quest) => {
                let (_, space) = self.quests.get_quest_space(&quest.id)?;
                notification::schedule_reminder(app, &reminder, &quest, &space)
            }
            None => None,
        };
        self.reminders
            .set_scheduled_notification_id(&reminder.id, notification_id.as_deref())?;
        Ok(())
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn create_quest_reminder(
        &self,
        app: &AppHandle,
        input: CreateReminderInput,
    ) -> Result<Reminder, String> {
        let quest_id = input.quest_id.clone();
        self.quests.get(&quest_id)?;
        let reminder = self.reminders.create(input)?;
        self.schedule_reminders(app, &quest_id)?;
        self.shown_reminder(self.reminders.get(&reminder.id)?)
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn update_scheduled_reminder(
        &self,
        app: &AppHandle,
        id: &str,
        input: UpdateReminderInput,
    ) -> Result<Reminder, String> {
        let existing = self.get(id)?;
        self.update(id, input)?;
        self.schedule_reminders(app, &existing.quest_id)?;
        self.shown_reminder(self.reminders.get(id)?)
    }

    #[cfg(any(feature = "ui-plane", test))]
    pub fn delete_reminder(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        if let Ok(reminder) = self.reminders.get(id) {
            self.cancel_scheduled(app, &reminder);
        }
        notification::cancel_snooze(&mut self.pool.connection(), app, id);
        self.delete(id)
    }

    /// Reconcile readable sources independently. An unavailable source proves no absence.
    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn reconcile_sources(&self, app: &AppHandle) -> Result<(), String> {
        use diesel::prelude::*;
        use std::collections::BTreeMap;
        let mut selected = BTreeMap::<String, Quest>::new();
        let mut complete = true;
        for id in self.quests.local_space_ids()? {
            if !self.is_running() {
                return Ok(());
            }
            let rows = self
                .docs
                .compare_space_files(&id)
                .and_then(|()| self.docs.list_quests(&id));
            match rows {
                Ok(rows) => {
                    for quest in rows {
                        let replace = selected.get(&quest.id).is_none_or(|old| {
                            (
                                quest.moved_to.is_none(),
                                quest.deleted_at.is_some(),
                                quest.space_id.as_bytes(),
                            ) < (
                                old.moved_to.is_none(),
                                old.deleted_at.is_some(),
                                old.space_id.as_bytes(),
                            )
                        });
                        if replace {
                            selected.insert(quest.id.clone(), quest);
                        }
                    }
                }
                Err(error) => {
                    complete = false;
                    log::warn!("[reconciler] space {id} is unavailable; keep its device rows and timers: {error}");
                }
            }
        }
        if !self.is_running() {
            return Ok(());
        }
        let snoozes = crate::schema::notification_snoozes::table
            .select(NotificationSnooze::as_select())
            .load::<NotificationSnooze>(&mut *self.pool.connection())
            .map_err(|error| error.to_string())?;
        let snoozed = snoozes
            .iter()
            .map(|row| row.reminder_id.clone())
            .collect::<HashSet<_>>();
        for quest in selected.values().filter(|quest| {
            quest.deleted_at.is_none() && quest.moved_to.is_none() && quest.status == "active"
        }) {
            if !self.is_running() {
                return Ok(());
            }
            let scoped = self.scoped(std::slice::from_ref(&quest.space_id))?;
            let result = (|| {
                if scoped.reminder_target(&quest.id)?.is_none() {
                    return Ok(());
                }
                scoped.update_due_reminder(&quest.id)?;
                for row in scoped.reminders.stored_reminders(&quest.id)? {
                    if !self.is_running() {
                        return Ok(());
                    }
                    scoped.schedule_reminder(app, &row, snoozed.contains(&row.id))?;
                    for snooze in snoozes.iter().filter(|snooze| snooze.reminder_id == row.id) {
                        if let Some((reminder, target, _)) = scoped.notification_data(&row.id)? {
                            notification::schedule_snooze(
                                app,
                                reminder,
                                target,
                                snooze.fire_at_utc.clone(),
                            );
                        }
                    }
                }
                Ok::<(), String>(())
            })();
            if let Err(error) = result {
                log::warn!(
                    "[reconciler] could not schedule quest {}: {error}",
                    quest.id
                );
            }
        }
        // Only complete membership permits cancellation for an absent or inactive identity.
        if complete {
            for row in self.reminders.all()? {
                if !self.is_running() {
                    return Ok(());
                }
                let active = selected.get(&row.quest_id).is_some_and(|quest| {
                    quest.deleted_at.is_none()
                        && quest.moved_to.is_none()
                        && quest.status == "active"
                });
                if !active || self.reminder_target(&row.quest_id)?.is_none() {
                    self.schedule_reminder(app, &row, snoozed.contains(&row.id))?;
                }
            }
        }
        Ok(())
    }

    /// Receive domain events from local writes, CLI imports and peers.
    #[cfg(any(feature = "ui-plane", test))]
    pub async fn receive_events(
        &self,
        mut events: tokio::sync::broadcast::Receiver<crate::models::Event>,
        app: AppHandle,
    ) {
        use crate::models::Event;
        use tokio::sync::broadcast::error::RecvError;
        loop {
            if !self.is_running() {
                return;
            }
            let result = match events.recv().await {
                Ok(Event::QuestSourceUpdated {
                    quest_id,
                    space_ids,
                    notification_order,
                }) => tokio::task::block_in_place(|| {
                    let scoped = self.scoped(&space_ids)?;
                    let live = scoped.reminder_target(&quest_id)?.is_some();
                    if live {
                        scoped.schedule_notification_rows(&app, &quest_id, notification_order)
                    } else {
                        self.cancel_event_notifications(&app, &quest_id, &[], notification_order)
                    }
                }),
                Ok(Event::RemindersImported { quest_ids }) => {
                    tokio::task::block_in_place(|| {
                        for id in quest_ids {
                            if let Err(error) = self.schedule_reminders(&app, &id) {
                                log::warn!("[reminder] could not schedule imported reminders {id}: {error}");
                            }
                        }
                        Ok(())
                    })
                }
                Ok(
                    Event::QuestCreated {
                        quest_id,
                        notification_order,
                    }
                    | Event::QuestUpdated {
                        quest_id,
                        notification_order,
                    }
                    | Event::QuestRestored {
                        quest_id,
                        notification_order,
                    },
                ) => tokio::task::block_in_place(|| {
                    self.schedule_notification_rows(&app, &quest_id, notification_order)
                }),
                Ok(Event::QuestDeleted {
                    quest_id,
                    reminders,
                    notification_order,
                }) => tokio::task::block_in_place(|| {
                    self.cancel_event_notifications(&app, &quest_id, &reminders, notification_order)
                }),
                Ok(Event::QuestPurged {
                    quest_id,
                    notification_order,
                }) => tokio::task::block_in_place(|| {
                    self.cancel_event_notifications(&app, &quest_id, &[], notification_order)
                }),
                Ok(_) => continue,
                Err(RecvError::Lagged(missed)) => {
                    log::warn!("[reminder] missed {missed} events");
                    continue;
                }
                Err(RecvError::Closed) => return,
            };
            if let Err(error) = result {
                log::warn!("[reminder] could not update notifications: {error}");
            }
        }
    }
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn reminder_list(
    state: State<'_, Arc<ReminderService>>,
    quest_id: String,
    space_id: Option<String>,
) -> Result<Vec<Reminder>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = state.start_operation()?;
        let state = state.scoped(&space_id.into_iter().collect::<Vec<_>>())?;
        state.list(&quest_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn reminder_create(
    app: AppHandle,
    state: State<'_, Arc<ReminderService>>,
    input: CreateReminderInput,
    space_id: Option<String>,
) -> Result<Reminder, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = state.start_operation()?;
        let state = state.scoped(&space_id.into_iter().collect::<Vec<_>>())?;
        state.create_quest_reminder(&app, input)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn reminder_update(
    app: AppHandle,
    state: State<'_, Arc<ReminderService>>,
    id: String,
    input: UpdateReminderInput,
    space_id: Option<String>,
) -> Result<Reminder, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = state.start_operation()?;
        let state = state.scoped(&space_id.into_iter().collect::<Vec<_>>())?;
        state.update_scheduled_reminder(&app, &id, input)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn reminder_cancel_notifications(
    app: AppHandle,
    state: State<'_, Arc<ReminderService>>,
    quest_id: String,
    space_id: Option<String>,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = state.start_operation()?;
        let state = state.scoped(&space_id.into_iter().collect::<Vec<_>>())?;
        state.cancel_quest_notifications(&app, &quest_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn reminder_delete(
    app: AppHandle,
    state: State<'_, Arc<ReminderService>>,
    id: String,
    space_id: Option<String>,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = state.start_operation()?;
        let state = state.scoped(&space_id.into_iter().collect::<Vec<_>>())?;
        state.delete_reminder(&app, &id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CreateQuestInput, Event, Space};
    use crate::repositories::{
        DbDataSource, DieselDbDataSource, LocalWrite, LoroSpaceDocDataSource, SpaceRepository,
    };
    use crate::services::{
        backup, event_bus_service::EventBus, space_sync_service::state::SpaceState,
    };
    use std::path::PathBuf;

    struct Fixture {
        folder: PathBuf,
        docs: Arc<dyn SpaceDocDataSource>,
        db: Arc<dyn DbDataSource>,
        quests: Arc<QuestRepository>,
        reminders: Arc<ReminderRepository>,
        spaces: SpaceRepository,
        service: ReminderService,
    }

    impl Fixture {
        fn new() -> Self {
            let folder =
                std::env::temp_dir().join(format!("fini-import-snooze-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&folder).unwrap();
            let pool = DbPool::open_for_test(&folder.join("fini.db"));
            let db: Arc<dyn DbDataSource> = Arc::new(DieselDbDataSource::new(pool.clone()));
            let docs: Arc<dyn SpaceDocDataSource> =
                Arc::new(LoroSpaceDocDataSource::new(&folder).unwrap());
            let spaces = SpaceRepository::new(docs.clone(), db.clone());
            if docs
                .list_spaces()
                .unwrap()
                .iter()
                .all(|space| space.id != "1")
            {
                spaces
                    .create_space(&Space {
                        id: "1".to_string(),
                        name: "Personal".to_string(),
                        item_order: 0,
                        created_at: "2020-01-01T00:00:00Z".to_string(),
                    })
                    .unwrap();
            }
            let quests = Arc::new(QuestRepository::new(docs.clone(), db.clone()));
            let reminders = Arc::new(ReminderRepository::new(db.clone(), docs.clone()));
            let service =
                ReminderService::new(reminders.clone(), quests.clone(), docs.clone(), pool);
            Self {
                folder,
                docs,
                db,
                quests,
                reminders,
                spaces,
                service,
            }
        }

        fn create(&self) -> Quest {
            self.quests
                .create(
                    serde_json::from_str::<CreateQuestInput>(
                        r#"{"title":"Past due","due":"2020-01-01","due_time":"00:00"}"#,
                    )
                    .unwrap(),
                )
                .unwrap()
        }

        fn snooze(&self, quest: &Quest, fire_at: &str) -> NotificationSnooze {
            let reminder = self.reminders.update_due_reminder(&quest.id).unwrap();
            let row = NotificationSnooze {
                reminder_id: reminder.id,
                fire_at_utc: fire_at.to_string(),
                created_at: "2020-01-02T00:00:00Z".to_string(),
            };
            self.db
                .write_transaction(|db| db.write(LocalWrite::Snooze(row.clone())))
                .unwrap();
            row
        }

        fn export(&self) -> PathBuf {
            let path = self.folder.join("backup.zip");
            backup::export_backup(&self.spaces, &path, &["1".to_string()]).unwrap();
            path
        }

        fn accepted(&self, quest_id: &str, order: Option<u64>) -> Vec<NotificationSnooze> {
            let mut imports = self.service.notification_rows.lock().unwrap();
            self.service
                .accepted_snoozes(quest_id, &mut imports, order)
                .unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn backup_snooze_survives_earlier_queued_events_and_keeps_its_fire_time() {
        let source = Fixture::new();
        let quest = source.create();
        let fire_at = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let saved = source.snooze(&quest, &fire_at);
        let path = source.export();
        let target = Fixture::new();
        assert!(target.docs.get_quest(&quest.id).unwrap().is_none());
        let bus = EventBus::default();
        let mut events = bus.subscribe();
        let empty = SpaceState::default();
        let mut old = empty.clone();
        old.quests
            .insert(quest.id.clone(), (quest.clone(), Vec::new()));
        empty.publish(&old, &bus, false);
        let mut updated = old.clone();
        updated.quests.get_mut(&quest.id).unwrap().0.title = "Earlier edit".to_string();
        old.publish(&updated, &bus, false);

        target
            .service
            .import_notifications(&bus, || {
                // Notification updates cannot run between the write and registration.
                assert!(target.service.notification_rows.try_lock().is_err());
                backup::import_backup_data(&target.spaces, &target.quests, &path, &[], &[])
            })
            .unwrap();
        for _ in 0..2 {
            let order = match events.try_recv().unwrap() {
                Event::QuestCreated {
                    notification_order, ..
                }
                | Event::QuestUpdated {
                    notification_order, ..
                } => notification_order,
                event => panic!("expected a quest event, got {event:?}"),
            };
            let accepted = target.accepted(&quest.id, order);
            assert_eq!(accepted.len(), 1);
            assert_eq!(accepted[0].fire_at_utc, saved.fire_at_utc);
            assert_eq!(accepted[0].created_at, saved.created_at);
        }
        assert!(
            matches!(events.try_recv().unwrap(), Event::RemindersImported { quest_ids } if quest_ids == vec![quest.id.clone()])
        );
        let imported = SpaceState::get(target.docs.as_ref(), &target.reminders).unwrap();
        updated.publish_import(&imported, &bus, false);
        assert!(matches!(
            events.try_recv().unwrap(),
            Event::QuestUpdated {
                notification_order: None,
                ..
            }
        ));
        let accepted = target.accepted(&quest.id, None);
        assert_eq!(accepted[0].fire_at_utc, fire_at);
        let (reminder, target_quest, _) = target
            .service
            .notification_data(&saved.reminder_id)
            .unwrap()
            .unwrap();
        assert!(reminder.moment(&target_quest).unwrap() < chrono::Utc::now());
        assert_eq!(target_quest.id, quest.id);
        assert_eq!(
            target.db.read(|db| db.list_snoozes()).unwrap()[0].fire_at_utc,
            fire_at
        );

        // A later normal event cancels import protection even if edits returned
        // the document to exactly the imported values before the queue was read.
        let later = bus.create_notification_order();
        assert!(target.accepted(&quest.id, Some(later)).is_empty());
        assert!(target.accepted(&quest.id, None).is_empty());

        target
            .service
            .snooze_notification(&bus, &saved.reminder_id, 30, |reminder, day, at| {
                assert!(target.service.notification_rows.try_lock().is_err());
                assert_eq!(reminder.id, saved.reminder_id);
                assert_eq!(day.id, quest.id);
                assert_eq!(
                    target.db.read(|db| db.list_snoozes()).unwrap()[0].fire_at_utc,
                    at
                );
            })
            .unwrap();
        let local = target.db.read(|db| db.list_snoozes()).unwrap().remove(0);
        let accepted = target.accepted(&quest.id, Some(later));
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].fire_at_utc, local.fire_at_utc);
        assert_eq!(accepted[0].created_at, local.created_at);
        assert_eq!(target.accepted(&quest.id, None).len(), 1);
        assert!(events.try_recv().is_err());
        let later = bus.create_notification_order();
        assert!(target.accepted(&quest.id, Some(later)).is_empty());
        assert!(target.accepted(&quest.id, None).is_empty());
    }

    #[test]
    fn backup_snooze_publishes_an_import_event_when_the_documents_stay_the_same() {
        let source = Fixture::new();
        let quest = source.create();
        source.reminders.update_due_reminder(&quest.id).unwrap();
        let path = source.export();
        let target = Fixture::new();
        backup::import_backup(&target.spaces, &target.quests, &path, &[], &[]).unwrap();
        let before = SpaceState::get(target.docs.as_ref(), &target.reminders).unwrap();
        let fire_at = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        source.snooze(&quest, &fire_at);
        source.export();
        let bus = EventBus::default();
        let mut events = bus.subscribe();
        target
            .service
            .import_notifications(&bus, || {
                backup::import_backup_data(&target.spaces, &target.quests, &path, &[], &[])
            })
            .unwrap();
        let after = SpaceState::get(target.docs.as_ref(), &target.reminders).unwrap();
        assert_eq!(before.quests, after.quests);
        assert!(before.publish_import(&after, &bus, false).is_empty());
        assert!(
            matches!(events.try_recv().unwrap(), Event::RemindersImported { quest_ids } if quest_ids == vec![quest.id.clone()])
        );
        assert!(events.try_recv().is_err());
        assert_eq!(target.accepted(&quest.id, None)[0].fire_at_utc, fire_at);
    }

    #[test]
    fn backup_snooze_keeps_local_choices_and_rejects_invalid_fire_times() {
        for fire_at in ["invalid", "2020-01-02T00:00:00Z"] {
            let source = Fixture::new();
            let quest = source.create();
            source.snooze(&quest, fire_at);
            let path = source.export();
            let target = Fixture::new();
            let bus = EventBus::default();
            target
                .service
                .import_notifications(&bus, || {
                    backup::import_backup_data(&target.spaces, &target.quests, &path, &[], &[])
                })
                .unwrap();
            assert!(target.accepted(&quest.id, None).is_empty());
        }

        let source = Fixture::new();
        let quest = source.create();
        let fire_at = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        source.snooze(&quest, &fire_at);
        let path = source.export();
        let target = Fixture::new();
        let mut local = quest.clone();
        local.title = "Keep local".to_string();
        target.quests.import_quest(&local).unwrap();
        let bus = EventBus::default();
        target
            .service
            .import_notifications(&bus, || {
                backup::import_backup_data(
                    &target.spaces,
                    &target.quests,
                    &path,
                    &[],
                    &[backup::BackupConflictResolutionInput {
                        entity_type: "quest".to_string(),
                        id: quest.id.clone(),
                        resolution: "local".to_string(),
                    }],
                )
            })
            .unwrap();
        assert!(target.accepted(&quest.id, None).is_empty());
        assert!(target.db.read(|db| db.list_snoozes()).unwrap().is_empty());
    }

    #[test]
    fn backup_snooze_never_recreates_a_cancelled_row() {
        let source = Fixture::new();
        let quest = source.create();
        let fire_at = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let saved = source.snooze(&quest, &fire_at);
        let path = source.export();
        let target = Fixture::new();
        let bus = EventBus::default();
        target
            .service
            .import_notifications(&bus, || {
                backup::import_backup_data(&target.spaces, &target.quests, &path, &[], &[])
            })
            .unwrap();
        assert_eq!(target.accepted(&quest.id, None).len(), 1);
        target
            .db
            .write_transaction(|db| db.write(LocalWrite::DeleteSnooze(saved.reminder_id)))
            .unwrap();
        assert!(target.accepted(&quest.id, None).is_empty());
        assert!(target.db.read(|db| db.list_snoozes()).unwrap().is_empty());

        let reminder = target.reminders.update_due_reminder(&quest.id).unwrap();
        target
            .service
            .snooze_notification(&bus, &reminder.id, 30, |_, _, _| {
                assert!(target.service.notification_rows.try_lock().is_err());
            })
            .unwrap();
        assert_eq!(target.accepted(&quest.id, None).len(), 1);
        target
            .db
            .write_transaction(|db| db.write(LocalWrite::DeleteSnooze(reminder.id)))
            .unwrap();
        assert!(target.accepted(&quest.id, None).is_empty());
        assert!(target.db.read(|db| db.list_snoozes()).unwrap().is_empty());
    }

    #[test]
    fn failed_backup_import_publishes_no_notification_event() {
        let target = Fixture::new();
        let bus = EventBus::default();
        let mut events = bus.subscribe();
        let result = target
            .service
            .import_notifications::<()>(&bus, || Err("import failed".to_string()));
        assert_eq!(result.unwrap_err(), "import failed");
        assert!(events.try_recv().is_err());
        assert!(target
            .service
            .notification_rows
            .lock()
            .unwrap()
            .is_empty());
    }
}
