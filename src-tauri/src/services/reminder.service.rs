use std::sync::Arc;

#[cfg(any(feature = "ui-plane", test))]
use std::collections::HashSet;
#[cfg(all(any(feature = "ui-plane", test), not(mobile)))]
use tauri::Manager;
#[cfg(any(feature = "ui-plane", test))]
use tauri::{AppHandle, State};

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
    pool: DbPool,
}

impl ReminderService {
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
            pool,
        }
    }

    /// The CLI changes rows only. A deleted stored key keeps its rows.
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
        // Timer ids survive a CLI removal of the corresponding reminder row.
        let mut ids: HashSet<String> = notification::cancel_quest_timers(app, quest_id)
            .into_iter()
            .collect();
        // Read device rows before a quest read can delete rows for an absent quest.
        let rows = self.reminders.stored_reminders(quest_id);
        for reminder in captured.iter().chain(rows.as_deref().unwrap_or_default()) {
            self.cancel_scheduled(app, reminder);
            ids.insert(reminder.id.clone());
        }
        let mut conn = self.pool.connection();
        for id in ids {
            notification::cancel_snooze(&mut conn, app, &id);
        }
        rows.map(|_| ())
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

    /// Schedule every current row, after cancelling all old timers and snoozes.
    #[cfg(any(feature = "ui-plane", test))]
    pub fn schedule_reminders(&self, app: &AppHandle, quest_id: &str) -> Result<(), String> {
        self.cancel_quest_notifications(app, quest_id)?;
        let Some(quest) = self.reminder_target(quest_id)? else {
            if self
                .docs
                .get_quest(quest_id)?
                .is_none_or(|quest| quest.deleted_at.is_some())
            {
                return Ok(());
            }
            return self.delete_quest_reminders(quest_id);
        };
        let (_, space) = self.quests.get_quest_space(quest_id)?;
        self.update_due_reminder(quest_id)?;
        for reminder in self.reminders.list(quest_id)? {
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
    ) -> Result<(), String> {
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
        self.cancel_scheduled(app, &existing);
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
            let result = match events.recv().await {
                Ok(
                    Event::QuestCreated { quest_id }
                    | Event::QuestUpdated { quest_id }
                    | Event::QuestRestored { quest_id },
                ) => tokio::task::block_in_place(|| self.schedule_reminders(&app, &quest_id)),
                Ok(Event::QuestDeleted {
                    quest_id,
                    reminders,
                }) => tokio::task::block_in_place(|| {
                    self.cancel_notifications(&app, &quest_id, &reminders)
                }),
                Ok(Event::QuestPurged { quest_id }) => {
                    tokio::task::block_in_place(|| self.cancel_quest_notifications(&app, &quest_id))
                }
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
#[tauri::command]
pub fn reminder_list(
    state: State<Arc<ReminderService>>,
    quest_id: String,
) -> Result<Vec<Reminder>, String> {
    state.list(&quest_id)
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn reminder_create(
    app: AppHandle,
    state: State<Arc<ReminderService>>,
    input: CreateReminderInput,
) -> Result<Reminder, String> {
    state.create_quest_reminder(&app, input)
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn reminder_update(
    app: AppHandle,
    state: State<Arc<ReminderService>>,
    id: String,
    input: UpdateReminderInput,
) -> Result<Reminder, String> {
    state.update_scheduled_reminder(&app, &id, input)
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn reminder_cancel_notifications(
    app: AppHandle,
    state: State<Arc<ReminderService>>,
    quest_id: String,
) -> Result<(), String> {
    state.cancel_quest_notifications(&app, &quest_id)
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn reminder_delete(
    app: AppHandle,
    state: State<Arc<ReminderService>>,
    id: String,
) -> Result<(), String> {
    state.delete_reminder(&app, &id)
}
