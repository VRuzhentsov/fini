use crate::models::*;

/// Device writes that must share one SQL transaction.
pub enum LocalWrite {
    Space(Space),
    DeleteSpace(String),
    Reminder(Reminder),
    DeleteReminder(String),
    DeleteQuestReminders(String),
    FocusHistory(FocusHistoryEntry),
    DeleteFocusHistory(String),
    MoveQuest {
        source_id: String,
        quest_id: String,
        space_id: String,
    },
    Device(Device),
    DeleteDevice(String),
    Channel(Channel),
    Mapping(SpaceMapping),
    DeleteMapping(String, String),
    Setting(String, String),
    Snooze(NotificationSnooze),
    DeleteSnooze(String),
}

/// A device-data call. No SQL or library connection crosses this port.
pub trait DbSession {
    fn list_spaces(&mut self) -> Result<Vec<Space>, String>;
    fn list_reminders(&mut self) -> Result<Vec<Reminder>, String>;
    fn quest_reminders(&mut self, quest_id: &str) -> Result<Vec<Reminder>, String> {
        Ok(self
            .list_reminders()?
            .into_iter()
            .filter(|row| row.quest_id == quest_id)
            .collect())
    }
    fn find_reminder(&mut self, id: &str) -> Result<Option<Reminder>, String> {
        Ok(self.list_reminders()?.into_iter().find(|row| row.id == id))
    }
    fn list_focus_history(&mut self) -> Result<Vec<FocusHistoryEntry>, String>;
    fn list_devices(&mut self) -> Result<Vec<Device>, String>;
    fn list_channels(&mut self) -> Result<Vec<Channel>, String>;
    fn list_mappings(&mut self) -> Result<Vec<SpaceMapping>, String>;
    fn list_snoozes(&mut self) -> Result<Vec<NotificationSnooze>, String>;
    fn find_setting(&mut self, key: &str) -> Result<Option<String>, String>;
    fn write(&mut self, value: LocalWrite) -> Result<(), String>;
}

pub trait DbDataSource: Send + Sync {
    fn read_session(
        &self,
        work: &mut dyn FnMut(&mut dyn DbSession) -> Result<(), String>,
    ) -> Result<(), String>;
    fn write_session(
        &self,
        work: &mut dyn FnMut(&mut dyn DbSession) -> Result<(), String>,
    ) -> Result<(), String>;
}

impl dyn DbDataSource {
    pub fn read<T>(
        &self,
        work: impl FnOnce(&mut dyn DbSession) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut work = Some(work);
        let mut result = None;
        self.read_session(&mut |db| {
            result = Some(work.take().ok_or("database operation called twice")?(db)?);
            Ok(())
        })?;
        result.ok_or_else(|| "database operation was not called".to_string())
    }

    pub fn write_transaction<T>(
        &self,
        work: impl FnOnce(&mut dyn DbSession) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut work = Some(work);
        let mut result = None;
        self.write_session(&mut |db| {
            result = Some(work.take().ok_or("database operation called twice")?(db)?);
            Ok(())
        })?;
        result.ok_or_else(|| "database operation was not called".to_string())
    }
}
