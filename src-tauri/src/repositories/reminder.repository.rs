use super::{DbDataSource, LocalWrite, SpaceDocDataSource};
use crate::models::{CreateReminderInput, Reminder, UpdateReminderInput, REMINDER_RELATIVE};
use crate::services::db::utc_now;
use std::sync::Arc;

#[derive(Clone)]
pub struct ReminderRepository {
    docs: Arc<dyn SpaceDocDataSource>,
    db: Arc<dyn DbDataSource>,
}

impl ReminderRepository {
    pub fn new(db: Arc<dyn DbDataSource>, docs: Arc<dyn SpaceDocDataSource>) -> Self {
        Self { docs, db }
    }

    pub fn get(&self, id: &str) -> Result<Reminder, String> {
        let row = self
            .db
            .read(|db| Ok(db.list_reminders()?.into_iter().find(|row| row.id == id)))?
            .ok_or_else(|| format!("reminder {id} not found"))?;
        if self.docs.get_quest(&row.quest_id)?.is_none() {
            self.delete_quest_reminders(&row.quest_id)?;
            return Err(format!("quest {} not found", row.quest_id));
        }
        Ok(row)
    }

    pub fn find_due_reminder(&self, quest_id: &str) -> Result<Option<Reminder>, String> {
        Ok(self.list(quest_id)?.into_iter().next())
    }

    pub fn update_due_reminder(&self, quest_id: &str) -> Result<Reminder, String> {
        if self.docs.get_quest(quest_id)?.is_none() {
            return Err(format!("quest {quest_id} not found"));
        }
        self.db.write_transaction(|db| {
            if let Some(row) = db
                .list_reminders()?
                .into_iter()
                .find(|row| row.quest_id == quest_id)
            {
                return Ok(row);
            }
            let row = Reminder {
                id: uuid::Uuid::new_v4().to_string(),
                quest_id: quest_id.to_string(),
                kind: REMINDER_RELATIVE.to_string(),
                mm_offset: Some(0),
                due_at_utc: None,
                created_at: utc_now(),
                scheduled_notification_id: None,
            };
            db.write(LocalWrite::Reminder(row.clone()))?;
            Ok(row)
        })
    }

    pub fn set_scheduled_notification_id(
        &self,
        id: &str,
        notification_id: Option<&str>,
    ) -> Result<Reminder, String> {
        self.get(id)?;
        self.db.write_transaction(|db| {
            let mut row = db
                .list_reminders()?
                .into_iter()
                .find(|row| row.id == id)
                .ok_or("reminder not found")?;
            row.scheduled_notification_id = notification_id.map(str::to_string);
            db.write(LocalWrite::Reminder(row.clone()))?;
            Ok(row)
        })
    }

    pub fn delete_quest_reminders(&self, quest_id: &str) -> Result<(), String> {
        self.db.write_transaction(|db| {
            db.write(LocalWrite::DeleteQuestReminders(quest_id.to_string()))
        })
    }

    /// Deleted stored keys retain their local rows; only absent identities are cleaned up.
    pub fn list(&self, quest_id: &str) -> Result<Vec<Reminder>, String> {
        if self.docs.get_quest(quest_id)?.is_none() {
            self.delete_quest_reminders(quest_id)?;
            return Ok(Vec::new());
        }
        self.stored_reminders(quest_id)
    }

    pub(crate) fn stored_reminders(&self, quest_id: &str) -> Result<Vec<Reminder>, String> {
        self.db.read(|db| {
            Ok(db
                .list_reminders()?
                .into_iter()
                .filter(|row| row.quest_id == quest_id)
                .collect())
        })
    }

    pub fn create(&self, input: CreateReminderInput) -> Result<Reminder, String> {
        if self.docs.get_quest(&input.quest_id)?.is_none() {
            return Err(format!("quest {} not found", input.quest_id));
        }
        let row = Reminder {
            id: uuid::Uuid::new_v4().to_string(),
            quest_id: input.quest_id,
            kind: input.kind,
            mm_offset: input.mm_offset,
            due_at_utc: input.due_at_utc,
            created_at: utc_now(),
            scheduled_notification_id: None,
        };
        self.db
            .write_transaction(|db| db.write(LocalWrite::Reminder(row.clone())))?;
        Ok(row)
    }

    pub fn update(&self, id: &str, input: UpdateReminderInput) -> Result<Reminder, String> {
        self.get(id)?;
        self.db.write_transaction(|db| {
            let mut row = db
                .list_reminders()?
                .into_iter()
                .find(|row| row.id == id)
                .ok_or("reminder not found")?;
            if let Some(kind) = input.kind {
                row.kind = kind;
            }
            if let Some(offset) = input.mm_offset {
                row.mm_offset = Some(offset);
            }
            if let Some(at) = input.due_at_utc {
                row.due_at_utc = Some(at);
            }
            if let Some(notification_id) = input.scheduled_notification_id {
                row.scheduled_notification_id = Some(notification_id);
            }
            db.write(LocalWrite::Reminder(row.clone()))?;
            Ok(row)
        })
    }
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.db
            .write_transaction(|db| db.write(LocalWrite::DeleteReminder(id.to_string())))
    }
}
