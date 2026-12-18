//! Quest commands publish facts from the selected state before and after a write.

use std::sync::Arc;

use crate::commands::ReadyState as State;
use chrono::Utc;
use tauri::Manager;

use crate::models::{
    CreateQuestInput, EditScope, ListQuestsInput, Quest, QuestPlacement, QuestUpdatePatch,
    UpdateQuestCommandInput, UpdateQuestInputBuilder, OCCURRENCE_COMPLETED,
};
use crate::repositories::{QuestRepository, ReminderRepository, SpaceDocDataSource};
use crate::services::event_bus_service::EventBus;
use crate::services::space_sync_service::SpaceSyncService;

type SpaceSync<'a> = State<'a, Arc<SpaceSyncService>>;

// ── Tauri commands ───────────────────────────────────────────────────────────

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_list(
    quests: State<'_, Arc<QuestRepository>>,
    input: ListQuestsInput,
) -> Result<Vec<Quest>, String> {
    let quests = quests.inner().clone();
    tauri::async_runtime::spawn_blocking(move || quests.list(input))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_create(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    input: CreateQuestInput,
) -> Result<Quest, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = vec![input.space_id.clone()];
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || quests.create(input))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Complete a quest from a notification action. Logs errors rather than
/// returning them: the callers are notification action handlers. For a
/// repeating quest it closes the oldest open occurrence, as a tap on
/// Complete does (ADR-0012 D6, D7).
#[cfg(any(feature = "ui-plane", test))]
pub fn complete_quest(app: &tauri::AppHandle, quest_id: &str) {
    let (Some(quests), Some(docs), Some(reminders), Some(space_sync), Some(bus)) = (
        app.try_state::<Arc<QuestRepository>>(),
        app.try_state::<Arc<dyn SpaceDocDataSource>>(),
        app.try_state::<Arc<ReminderRepository>>(),
        app.try_state::<Arc<SpaceSyncService>>(),
        app.try_state::<Arc<EventBus>>(),
    ) else {
        eprintln!("[notification] complete: the app is not started yet");
        return;
    };

    let patch = QuestUpdatePatch::unchanged(
        UpdateQuestInputBuilder::default()
            .status(OCCURRENCE_COMPLETED)
            .build(),
    );
    let written = update_quest(docs.inner().as_ref(), &reminders, &space_sync, &bus, || {
        quests.update(quest_id, patch, EditScope::All, None, None)
    });
    if let Err(error) = written {
        eprintln!("[notification] complete: update failed for {quest_id}: {error}");
    }
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_find_focus(
    quests: State<'_, Arc<QuestRepository>>,
    space_id: Option<String>,
) -> Result<Option<Quest>, String> {
    let quests = quests.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        quests
            .scoped(&space_id.into_iter().collect::<Vec<_>>())?
            .focus(Utc::now())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_set_focus(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    space_id: Option<String>,
) -> Result<Quest, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = space_id.into_iter().collect::<Vec<_>>();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || quests.set_focus(&id, "manual"))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// `input.scope` and `input.period_key` apply to a repeating quest only
/// (ADR-0012 D8).
#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_update(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    input: UpdateQuestCommandInput,
    space_id: Option<String>,
) -> Result<Quest, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(source) = &space_id {
            quests.scoped(std::slice::from_ref(source))?.get(&id)?;
        }
        let mut ids = space_id.into_iter().collect::<Vec<_>>();
        if !ids.is_empty() {
            if let Some(destination) = &input.space_id {
                if !ids.contains(destination) {
                    ids.push(destination.clone());
                }
            }
        }
        let quests = quests.scoped(&ids)?;
        let scope = EditScope::parse(input.scope.as_deref())?;
        let period_key = input.period_key.clone();
        space_sync.update_local_selected(&ids, || {
            let change =
                quests.update(&id, input.into_patch(), scope, period_key.as_deref(), None)?;
            Ok(change.quest)
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Moves a quest in the manual order (`QuestRepository::move_quest`).
/// Returns each quest that it wrote, as the UI shows it: usually only the
/// moved quest, all quests after a rebalance.
#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_move(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    placement: QuestPlacement,
    space_id: Option<String>,
) -> Result<Vec<Quest>, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = space_id.into_iter().collect::<Vec<_>>();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || {
            let written = quests.move_quest(&id, &placement)?;
            written
                .iter()
                .map(|quest_id| quests.resolved(quest_id))
                .collect::<Result<Vec<_>, _>>()
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// "Complete through today" (ADR-0012 D7).
#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_complete_open_days(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    space_id: Option<String>,
) -> Result<Quest, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = space_id.into_iter().collect::<Vec<_>>();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || {
            quests
                .complete_open_days(&id, None)
                .map(|change| change.quest)
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_delete(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    space_id: Option<String>,
) -> Result<(), String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = space_id.into_iter().collect::<Vec<_>>();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || quests.delete(&id).map(|_| ()))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Compare domain state even when a device-row write fails after the doc write.
#[cfg(any(feature = "ui-plane", test))]
fn update_quest<T>(
    docs: &dyn SpaceDocDataSource,
    reminders: &ReminderRepository,
    space_sync: &SpaceSyncService,
    bus: &EventBus,
    write: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let _ = (docs, reminders, bus);
    space_sync.update_local(false, write)
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_restore(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
    id: String,
    space_id: Option<String>,
) -> Result<Quest, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = space_id.into_iter().collect::<Vec<_>>();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || quests.restore(&id))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_list_history(
    quests: State<'_, Arc<QuestRepository>>,
    id: String,
    field: String,
    space_id: Option<String>,
) -> Result<Vec<Quest>, String> {
    let quests = quests.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        quests
            .scoped(&space_id.into_iter().collect::<Vec<_>>())?
            .list_history(&id, &field)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn quest_purge(
    quests: State<'_, Arc<QuestRepository>>,
    space_sync: SpaceSync<'_>,
) -> Result<Vec<String>, String> {
    let quests = quests.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = Vec::new();
        let quests = quests.scoped(&ids)?;
        space_sync.update_local_selected(&ids, || quests.purge())
    })
    .await
    .map_err(|error| error.to_string())?
}

// ── Tests ────────────────────────────────────────────────────────────────────

/// Test helper: one repository update and its Focus result.
#[cfg(test)]
pub fn update_quest_in_db(
    quests: &QuestRepository,
    id: &str,
    input: crate::models::UpdateQuestInput,
) -> Result<(Quest, bool, ()), String> {
    let change = quests.update(
        id,
        crate::models::QuestUpdatePatch::unchanged(input),
        EditScope::All,
        None,
        None,
    )?;
    Ok((change.quest, change.restore_should_focus, ()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        checklist, period_key_of, validate_metadata, QuestFieldPatch, QuestFilter, QuestOccurrence,
        RepeatingQuest, UpdateQuestInput,
    };
    use crate::repositories::{DbDataSource, DieselDbDataSource, LoroSpaceDocDataSource};
    use crate::services::db::DbPool;

    struct Fixture {
        quests: QuestRepository,
        docs: Arc<dyn SpaceDocDataSource>,
        db: Arc<dyn DbDataSource>,
    }

    impl Fixture {
        fn new() -> Self {
            let dir =
                std::env::temp_dir().join(format!("fini-quest-specs-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let db: Arc<dyn DbDataSource> = Arc::new(DieselDbDataSource::new(
                DbPool::open_for_test(&dir.join("fini.db")),
            ));
            let docs: Arc<dyn SpaceDocDataSource> =
                Arc::new(LoroSpaceDocDataSource::new(&dir).unwrap());
            Self {
                quests: QuestRepository::new(docs.clone(), db.clone()),
                docs,
                db,
            }
        }

        fn create(&self, description: Option<&str>) -> Quest {
            self.quests
                .create(CreateQuestInput {
                    description: description.map(str::to_string),
                    ..serde_json::from_str(r#"{"title":"Pack"}"#).unwrap()
                })
                .unwrap()
        }

        fn create_quest(
            &self,
            title: &str,
            priority: i64,
            created_at: &str,
            due: Option<&str>,
            due_time: Option<&str>,
        ) -> Quest {
            let quest = Quest {
                id: uuid::Uuid::new_v4().to_string(),
                title: title.to_string(),
                priority,
                created_at: created_at.to_string(),
                updated_at: created_at.to_string(),
                due: due.map(str::to_string),
                due_time: due_time.map(str::to_string),
                ..test_quest_row()
            };
            self.docs.write_quest("1", &quest).unwrap();
            quest
        }

        fn write(&self, quest: &Quest) {
            self.docs.write_quest(&quest.space_id, quest).unwrap();
        }

        fn record_history(&self, id: &str, trigger: &str, at: &str) {
            self.quests
                .record_focus_history(id, "1", trigger, Some(at))
                .unwrap();
        }

        fn update_description(&self, id: &str, value: &str, scope: EditScope) -> Quest {
            self.quests
                .update(
                    id,
                    QuestUpdatePatch {
                        description: QuestFieldPatch::Set(value.to_string()),
                        ..QuestUpdatePatch::unchanged(UpdateQuestInputBuilder::default().build())
                    },
                    scope,
                    None,
                    None,
                )
                .unwrap()
                .quest
        }

        fn create_repeating(&self, due: &str, rule: &str, description: Option<&str>) -> Quest {
            self.quests
                .create(CreateQuestInput {
                    title: "Gym".to_string(),
                    due: Some(due.to_string()),
                    due_time: Some("20:00".to_string()),
                    repeat_rule: Some(rule.to_string()),
                    description: description.map(str::to_string),
                    ..serde_json::from_str(r#"{"title":"Gym"}"#).unwrap()
                })
                .unwrap()
        }

        fn marks(&self, id: &str) -> Vec<(String, Option<String>)> {
            self.quests
                .occurrences(id)
                .unwrap()
                .into_iter()
                .map(|mark| (mark.period_key, mark.status))
                .collect()
        }
    }

    fn status_patch(status: &str) -> UpdateQuestInput {
        UpdateQuestInputBuilder::default().status(status).build()
    }

    #[test]
    fn quest_service_metadata_validation_rejects_values_outside_persistence_domain() {
        assert!(validate_metadata(1, 3).is_ok());
        assert_eq!(
            validate_metadata(0, 2).unwrap_err(),
            "invalid stored energy 0; expected 1, 2, or 3"
        );
        assert_eq!(
            validate_metadata(2, 4).unwrap_err(),
            "invalid stored priority 4; expected 1, 2, or 3"
        );
    }

    #[test]
    fn nullable_patch_clears_each_quest_field_and_omission_preserves_values() {
        let f = Fixture::new();
        let mut quest = f.create_quest(
            "nullable patch",
            1,
            "2026-03-28T10:00:00Z",
            Some("2026-04-01"),
            Some("10:30"),
        );
        quest.description = Some("keep or clear".to_string());
        quest.repeat_rule = Some(r#"{"preset":"weekly"}"#.to_string());
        f.write(&quest);
        let cleared = f
            .quests
            .update(
                &quest.id,
                QuestUpdatePatch {
                    input: status_patch("active"),
                    description: QuestFieldPatch::Clear,
                    due: QuestFieldPatch::Clear,
                    due_time: QuestFieldPatch::Clear,
                    repeat_rule: QuestFieldPatch::Clear,
                },
                EditScope::All,
                None,
                None,
            )
            .unwrap()
            .quest;
        assert_eq!(cleared.description, None);
        assert_eq!(cleared.due, None);
        assert_eq!(cleared.due_time, None);
        assert_eq!(cleared.repeat_rule, None);

        quest.description = Some("preserved".to_string());
        quest.due = Some("2026-05-01".to_string());
        quest.due_time = Some("08:00".to_string());
        quest.repeat_rule = Some("weekly".to_string());
        f.write(&quest);
        let preserved = f
            .quests
            .update(
                &quest.id,
                QuestUpdatePatch::unchanged(status_patch("active")),
                EditScope::All,
                None,
                None,
            )
            .unwrap()
            .quest;
        assert_eq!(preserved.description.as_deref(), Some("preserved"));
        assert_eq!(preserved.due.as_deref(), Some("2026-05-01"));
        assert_eq!(preserved.due_time.as_deref(), Some("08:00"));
        assert_eq!(preserved.repeat_rule.as_deref(), Some("weekly"));
        let empty = f.update_description(&quest.id, "", EditScope::All);
        assert_eq!(empty.description.as_deref(), Some(""));
        assert_eq!(empty.due.as_deref(), Some("2026-05-01"));
    }

    #[test]
    fn set_focus_records_manual_history_and_touches() {
        let f = Fixture::new();
        let quest = f.create_quest(
            "focus through service",
            1,
            "2020-01-01T00:00:00Z",
            None,
            None,
        );
        let focused = f.quests.set_focus(&quest.id, "manual").unwrap();
        assert_eq!(focused.id, quest.id);
        assert_ne!(focused.updated_at, "2020-01-01T00:00:00Z");
        let rows = f.db.read(|db| db.list_focus_history()).unwrap();
        let rows: Vec<_> = rows.iter().filter(|row| row.quest_id == quest.id).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].trigger, "manual");
        assert_eq!(rows[0].space_id, "1");
    }

    #[test]
    fn quests_space_id_rejects_null() {
        let f = Fixture::new();
        let vector = f.docs.version_vector("1").unwrap();
        assert!(
            serde_json::from_str::<CreateQuestInput>(r#"{"space_id":null,"title":"null"}"#)
                .is_err()
        );
        assert!(f.docs.list_quests("1").unwrap().is_empty());
        assert_eq!(f.docs.version_vector("1").unwrap(), vector);
    }

    #[test]
    fn quests_space_id_defaults_to_personal() {
        let f = Fixture::new();
        let quest = f
            .quests
            .create(serde_json::from_str(r#"{"title":"defaults-to-personal"}"#).unwrap())
            .unwrap();
        let rows = f.docs.list_quests("1").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, quest.id);
        assert_eq!(rows[0].space_id, "1");
    }

    #[test]
    fn new_quest_ids_are_uuid_like_strings() {
        let f = Fixture::new();
        let quest = f.create(None);
        let ids: Vec<_> = f
            .docs
            .list_quests("1")
            .unwrap()
            .into_iter()
            .map(|q| q.id)
            .collect();
        assert_eq!(ids, vec![quest.id.clone()]);
        assert_eq!(quest.id.len(), 36);
        assert_eq!(
            [
                quest.id.as_bytes()[8],
                quest.id.as_bytes()[13],
                quest.id.as_bytes()[18],
                quest.id.as_bytes()[23]
            ],
            [b'-'; 4]
        );
        assert!(uuid::Uuid::parse_str(&quest.id).is_ok());
    }

    #[test]
    fn manual_set_focus_overrides_fallback_selection() {
        let f = Fixture::new();
        let low = f.create_quest("manual-main-low", 1, "2026-03-01T10:00:00Z", None, None);
        let high = f.create_quest("manual-main-high", 3, "2026-03-02T10:00:00Z", None, None);
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, high.id);
        f.record_history(&low.id, "manual", "2026-03-03T12:00:00Z");
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, low.id);
    }

    #[test]
    fn reminder_preemption_unwinds_after_resolution() {
        let f = Fixture::new();
        let manual = f.create_quest("manual-main", 2, "2026-03-01T10:00:00Z", None, None);
        let reminder = f.create_quest("reminder-main", 2, "2026-03-01T11:00:00Z", None, None);
        f.record_history(&manual.id, "manual", "2026-03-05T09:00:00Z");
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, manual.id);
        f.record_history(&reminder.id, "reminder", "2026-03-05T09:30:00Z");
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, reminder.id);
        f.quests.complete(&reminder.id, None).unwrap();
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, manual.id);
    }

    #[test]
    fn due_reminder_competes_with_manual_focus_by_timestamp() {
        let f = Fixture::new();
        let manual = f.create_quest(
            "manual-focus-before-reminder",
            2,
            "2026-03-01T10:00:00Z",
            None,
            None,
        );
        let reminder = f.create_quest(
            "future-reminder-focus",
            2,
            "2026-03-01T11:00:00Z",
            Some("2026-03-05"),
            Some("09:31"),
        );
        let at = reminder.due_at().unwrap();
        f.record_history(
            &manual.id,
            "manual",
            &(at - chrono::Duration::minutes(1)).to_rfc3339(),
        );
        assert_eq!(
            f.quests
                .focus(at - chrono::Duration::seconds(1))
                .unwrap()
                .unwrap()
                .id,
            manual.id
        );
        assert_eq!(f.quests.focus(at).unwrap().unwrap().id, reminder.id);
    }

    #[test]
    fn newer_manual_focus_beats_already_due_reminder() {
        let f = Fixture::new();
        let manual = f.create_quest(
            "manual-focus-after-reminder",
            2,
            "2026-03-01T10:00:00Z",
            None,
            None,
        );
        let reminder = f.create_quest(
            "due-reminder-focus",
            2,
            "2026-03-01T11:00:00Z",
            Some("2026-03-05"),
            Some("09:31"),
        );
        let at = reminder.due_at().unwrap() + chrono::Duration::minutes(1);
        f.record_history(&manual.id, "manual", &at.to_rfc3339());
        assert_eq!(
            f.quests
                .focus(at + chrono::Duration::seconds(1))
                .unwrap()
                .unwrap()
                .id,
            manual.id
        );
    }

    #[test]
    fn fallback_order_is_overdue_then_priority_then_oldest() {
        let f = Fixture::new();
        f.create_quest(
            "overdue-low",
            1,
            "2026-03-01T08:00:00Z",
            Some("2000-01-01"),
            None,
        );
        let urgent = f.create_quest(
            "overdue-urgent",
            3,
            "2026-03-02T08:00:00Z",
            Some("2000-01-02"),
            None,
        );
        f.create_quest(
            "future-urgent",
            3,
            "2026-03-03T08:00:00Z",
            Some("2999-01-01"),
            None,
        );
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, urgent.id);
    }

    #[test]
    fn fallback_uses_rank_before_priority() {
        let f = Fixture::new();
        let low = f.create_quest(
            "rank-first-low-priority",
            1,
            "2026-03-01T08:00:00Z",
            None,
            None,
        );
        let mut high = f.create_quest(
            "rank-first-high-priority",
            3,
            "2026-03-01T09:00:00Z",
            None,
            None,
        );
        high.order_rank = "a1".to_string();
        f.write(&high);
        assert_eq!(f.quests.focus(Utc::now()).unwrap().unwrap().id, low.id);
    }

    #[test]
    fn fallback_uses_oldest_created_at_on_tie() {
        let f = Fixture::new();
        let oldest = f.create_quest("tie-oldest", 3, "2026-03-01T08:00:00Z", None, None);
        let newest = f.create_quest("tie-newest", 3, "2026-03-02T08:00:00Z", None, None);
        let winner = f.quests.focus(Utc::now()).unwrap().unwrap();
        assert_eq!(winner.id, oldest.id);
        assert_ne!(winner.id, newest.id);
    }

    #[test]
    fn update_quest_command_input_null_actually_clears_due_due_time_and_repeat_rule() {
        let f = Fixture::new();
        let mut quest = f.create_quest(
            "Clearable reminder",
            2,
            "2026-04-06T10:00:00Z",
            Some("2026-04-10"),
            Some("09:00"),
        );
        quest.repeat_rule = Some(r#"{"preset":"weekly"}"#.to_string());
        f.write(&quest);
        let input: UpdateQuestCommandInput =
            serde_json::from_str(r#"{"due":null,"due_time":null,"repeat_rule":null}"#).unwrap();
        f.quests
            .update(&quest.id, input.into_patch(), EditScope::All, None, None)
            .unwrap();
        let cleared = f.quests.get(&quest.id).unwrap();
        assert_eq!(cleared.due, None);
        assert_eq!(cleared.due_time, None);
        assert_eq!(cleared.repeat_rule, None);
    }

    #[test]
    fn update_quest_command_input_omitted_fields_leave_due_and_repeat_rule_untouched() {
        let f = Fixture::new();
        let mut quest = f.create_quest(
            "Untouched reminder",
            2,
            "2026-04-06T10:00:00Z",
            Some("2026-04-10"),
            Some("09:00"),
        );
        quest.repeat_rule = Some(r#"{"preset":"weekly"}"#.to_string());
        f.write(&quest);
        let input: UpdateQuestCommandInput =
            serde_json::from_str(r#"{"priority":"high"}"#).unwrap();
        f.quests
            .update(&quest.id, input.into_patch(), EditScope::All, None, None)
            .unwrap();
        let updated = f.quests.get(&quest.id).unwrap();
        assert_eq!(updated.priority, crate::models::PRIORITY_HIGH);
        assert_eq!(updated.due.as_deref(), Some("2026-04-10"));
        assert_eq!(updated.due_time.as_deref(), Some("09:00"));
        assert_eq!(
            updated.repeat_rule.as_deref(),
            Some(r#"{"preset":"weekly"}"#)
        );
    }

    #[test]
    fn restoring_future_due_quest_does_not_set_focus() {
        let f = Fixture::new();
        let mut quest = f.create_quest(
            "Future restore",
            2,
            "2026-03-01T09:00:00Z",
            Some("2999-01-01"),
            None,
        );
        quest.status = "completed".to_string();
        quest.completed_at = Some("2026-03-01T09:05:00Z".to_string());
        f.write(&quest);
        let (restored, should_focus, _) =
            update_quest_in_db(&f.quests, &quest.id, status_patch("active")).unwrap();
        assert_eq!(restored.status, "active");
        assert!(!should_focus);
        assert!(f.db.read(|db| db.list_focus_history()).unwrap().is_empty());
    }

    #[test]
    fn restoring_past_due_quest_appends_focus_history() {
        let f = Fixture::new();
        let mut quest = f.create_quest(
            "Past restore",
            2,
            "2026-03-01T09:00:00Z",
            Some("2000-01-01"),
            None,
        );
        quest.status = "completed".to_string();
        f.write(&quest);
        let (restored, should_focus, _) =
            update_quest_in_db(&f.quests, &quest.id, status_patch("active")).unwrap();
        assert_eq!(restored.status, "active");
        assert!(should_focus);
        let rows = f.db.read(|db| db.list_focus_history()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].quest_id, quest.id);
        assert_eq!(rows[0].trigger, "restore");
    }

    // ADR-0014 D2 replaces delete/upsert events with two durable doc edits.
    #[test]
    fn moving_quest_between_spaces_keeps_a_deleted_source_and_a_live_destination() {
        let f = Fixture::new();
        let quest = f.create_quest("space-move-events", 2, "2026-04-01T00:00:00Z", None, None);
        let source_vector = f.docs.version_vector("1").unwrap();
        let destination_vector = f.docs.version_vector("2").unwrap();
        let input = UpdateQuestInput {
            space_id: Some("2".to_string()),
            ..UpdateQuestInputBuilder::default().build()
        };
        let (updated, _, _) = update_quest_in_db(&f.quests, &quest.id, input).unwrap();
        let source = f.docs.list_quests("1").unwrap();
        let destination = f.docs.list_quests("2").unwrap();
        assert_eq!(source.len(), 1);
        assert_eq!(destination.len(), 1);
        assert_eq!(source[0].id, quest.id);
        assert_eq!(source[0].space_id, "1");
        assert!(source[0].deleted_at.is_some());
        assert_eq!(source[0].title, quest.title);
        assert_eq!(source[0].moved_to.as_deref(), Some(updated.id.as_str()));
        assert_ne!(destination[0].id, quest.id);
        assert_eq!(destination[0].space_id, "2");
        assert_eq!(destination[0].deleted_at, None);
        assert_eq!(destination[0].moved_to, None);
        assert_eq!(destination[0].title, quest.title);
        assert_eq!(updated, destination[0]);
        assert_eq!(f.quests.get(&updated.id).unwrap(), updated);
        assert!(f.quests.get(&quest.id).is_err());
        assert_ne!(source_vector, f.docs.version_vector("1").unwrap());
        assert_ne!(destination_vector, f.docs.version_vector("2").unwrap());
    }

    // ADR-0014 D8 removes item ids and activity. The description is the payload.
    #[test]
    fn checklist_description_is_exported_with_the_quest() {
        let f = Fixture::new();
        let quest = f.create(Some("- [ ] headphones"));
        let peer = Fixture::new();
        peer.docs
            .import_updates(
                "1",
                &f.docs
                    .export_updates("1", &peer.docs.version_vector("1").unwrap())
                    .unwrap(),
            )
            .unwrap();
        let stored = peer.quests.get(&quest.id).unwrap();
        assert_eq!(stored.id, quest.id);
        assert_eq!(stored.space_id, "1");
        assert_eq!(stored.title, "Pack");
        assert_eq!(stored.description.as_deref(), Some("- [ ] headphones"));
        assert!(stored.is_checklist);
        assert_eq!(checklist::counts(stored.description.as_deref()), (0, 1));
    }

    #[test]
    fn checklist_description_sync_does_not_duplicate_lines_on_a_second_import() {
        let f = Fixture::new();
        let peer = Fixture::new();
        let quest = f.create(Some("- [ ] headphones"));
        let initial = f
            .docs
            .export_updates("1", &peer.docs.version_vector("1").unwrap())
            .unwrap();
        peer.docs.import_updates("1", &initial).unwrap();
        f.update_description(&quest.id, "- [x] headphones", EditScope::All);
        let updates = f
            .docs
            .export_updates("1", &peer.docs.version_vector("1").unwrap())
            .unwrap();
        peer.docs.import_updates("1", &updates).unwrap();
        let vector = peer.docs.version_vector("1").unwrap();
        peer.docs.import_updates("1", &updates).unwrap();
        assert_eq!(peer.docs.version_vector("1").unwrap(), vector);
        let stored = peer.quests.get(&quest.id).unwrap();
        assert_eq!(stored.description.as_deref(), Some("- [x] headphones"));
        assert_eq!(checklist::counts(stored.description.as_deref()), (1, 1));
        assert_eq!(peer.docs.list_quests("1").unwrap().len(), 1);
    }

    #[test]
    fn moving_checklist_to_new_space_keeps_the_description_in_both_copies() {
        let f = Fixture::new();
        let quest = f.create(Some("- [x] headphones\n- [ ] lunch"));
        let input = UpdateQuestInput {
            space_id: Some("2".to_string()),
            ..UpdateQuestInputBuilder::default().build()
        };
        let (moved, _, _) = update_quest_in_db(&f.quests, &quest.id, input).unwrap();
        assert_ne!(moved.id, quest.id);
        assert_eq!(moved.space_id, "2");
        assert_eq!(moved.deleted_at, None);
        assert_eq!(moved.moved_to, None);
        assert_eq!(moved.description, quest.description);
        assert_eq!(checklist::counts(moved.description.as_deref()), (1, 2));
        assert!(moved.is_checklist);
        let source = f.docs.list_quests("1").unwrap();
        assert_eq!(source.len(), 1);
        assert_eq!(source[0].id, quest.id);
        assert_eq!(source[0].space_id, "1");
        assert!(source[0].deleted_at.is_some());
        assert_eq!(source[0].moved_to.as_deref(), Some(moved.id.as_str()));
        assert_eq!(source[0].description, quest.description);
        assert_eq!(f.quests.get(&moved.id).unwrap(), moved);
        assert!(f.quests.get(&quest.id).is_err());
        assert_eq!(f.docs.list_quests("2").unwrap(), vec![moved]);
    }

    #[test]
    fn checklist_lines_are_added_checked_edited_and_removed_in_the_description() {
        let f = Fixture::new();
        let quest = f.create(Some(""));
        let added = f.update_description(&quest.id, "- [ ] headphones", EditScope::All);
        assert_eq!(added.description.as_deref(), Some("- [ ] headphones"));
        assert_eq!(checklist::counts(added.description.as_deref()), (0, 1));
        let checked = f.update_description(&quest.id, "- [x] headphones", EditScope::All);
        assert!(checklist::parse(checked.description.as_deref().unwrap())[0].checked);
        let edited = f.update_description(&quest.id, "- [x] over-ear headphones", EditScope::All);
        assert_eq!(
            checklist::parse(edited.description.as_deref().unwrap())[0].text,
            "over-ear headphones"
        );
        let removed = f.update_description(&quest.id, "", EditScope::All);
        assert!(checklist::parse(removed.description.as_deref().unwrap()).is_empty());
        assert!(!removed.is_checklist);
    }

    #[test]
    fn generic_description_patch_can_replace_a_checklist_with_prose() {
        let f = Fixture::new();
        let quest = f.create(Some("- [x] headphones"));
        let changed = f
            .quests
            .update(
                &quest.id,
                QuestUpdatePatch::unchanged(UpdateQuestInput {
                    description: Some("notes".to_string()),
                    ..UpdateQuestInputBuilder::default().build()
                }),
                EditScope::All,
                None,
                None,
            )
            .unwrap()
            .quest;
        assert_eq!(changed.description.as_deref(), Some("notes"));
        assert!(!changed.is_checklist);
        let changed = f.update_description(&quest.id, "- [ ] lunch", EditScope::All);
        assert_eq!(changed.description.as_deref(), Some("- [ ] lunch"));
        assert!(changed.is_checklist);
        let changed = f.update_description(&quest.id, "notes", EditScope::All);
        assert_eq!(f.quests.get(&quest.id).unwrap(), changed);
        assert!(!changed.is_checklist);
    }

    // Removed item-id operations are replaced by editor writes (D8).
    // A missing quest must still reject each write without changing data or vector.
    #[test]
    fn checklist_description_set_on_a_missing_quest_is_rejected_without_writing() {
        let f = Fixture::new();
        let quest = f.create(Some("- [ ] headphones\n- [x] key fob"));
        let vector = f.docs.version_vector("1").unwrap();
        let result = f.quests.update(
            "missing",
            QuestUpdatePatch::unchanged(UpdateQuestInput {
                description: Some("- [x] headphones".to_string()),
                ..UpdateQuestInputBuilder::default().build()
            }),
            EditScope::All,
            None,
            None,
        );
        assert_eq!(result.err().unwrap(), "quest missing not found");
        assert_eq!(f.quests.get(&quest.id).unwrap(), quest);
        assert_eq!(f.docs.version_vector("1").unwrap(), vector);
    }

    #[test]
    fn checklist_description_patch_on_a_missing_quest_is_rejected_without_writing() {
        let f = Fixture::new();
        let quest = f.create(Some("- [ ] headphones"));
        let vector = f.docs.version_vector("1").unwrap();
        let result = f.quests.update(
            "missing",
            QuestUpdatePatch {
                description: QuestFieldPatch::Set("- [ ] new text".to_string()),
                ..QuestUpdatePatch::unchanged(UpdateQuestInputBuilder::default().build())
            },
            EditScope::All,
            None,
            None,
        );
        assert_eq!(result.err().unwrap(), "quest missing not found");
        assert_eq!(f.quests.get(&quest.id).unwrap(), quest);
        assert_eq!(f.docs.version_vector("1").unwrap(), vector);
    }

    #[test]
    fn checklist_description_clear_on_a_missing_quest_is_rejected_without_writing() {
        let f = Fixture::new();
        let quest = f.create(Some("- [ ] headphones"));
        let vector = f.docs.version_vector("1").unwrap();
        let result = f.quests.update(
            "missing",
            QuestUpdatePatch {
                description: QuestFieldPatch::Clear,
                ..QuestUpdatePatch::unchanged(UpdateQuestInputBuilder::default().build())
            },
            EditScope::All,
            None,
            None,
        );
        assert_eq!(result.err().unwrap(), "quest missing not found");
        assert_eq!(f.quests.get(&quest.id).unwrap(), quest);
        assert_eq!(f.docs.version_vector("1").unwrap(), vector);
    }

    #[test]
    fn completed_and_abandoned_quests_keep_their_status_when_description_changes() {
        for status in ["completed", "abandoned"] {
            let f = Fixture::new();
            let quest = f.create(Some("- [ ] headphones"));
            let before = f
                .quests
                .update(
                    &quest.id,
                    QuestUpdatePatch::unchanged(status_patch(status)),
                    EditScope::All,
                    None,
                    None,
                )
                .unwrap()
                .quest;
            let changed = f.update_description(&quest.id, "- [x] headphones", EditScope::All);
            assert_eq!(changed.status, status);
            assert_eq!(changed.completed_at, before.completed_at);
            assert_eq!(changed.description.as_deref(), Some("- [x] headphones"));
            assert_eq!(checklist::counts(changed.description.as_deref()), (1, 1));
            assert_eq!(changed.id, quest.id);
        }
    }

    #[test]
    fn prose_is_not_a_checklist_until_the_editor_writes_a_task_line() {
        let f = Fixture::new();
        let quest = f.create(Some("meeting notes"));
        assert!(!quest.is_checklist);
        assert!(checklist::parse(quest.description.as_deref().unwrap()).is_empty());
        let same = f.update_description(&quest.id, "meeting notes", EditScope::All);
        assert!(!same.is_checklist);
        assert_eq!(same.description, quest.description);
        let changed =
            f.update_description(&quest.id, "meeting notes\n- [ ] headphones", EditScope::All);
        assert!(changed.is_checklist);
        assert_eq!(
            changed.description.as_deref(),
            Some("meeting notes\n- [ ] headphones")
        );
        assert_eq!(checklist::counts(changed.description.as_deref()), (0, 1));
    }

    #[test]
    fn completing_a_checklist_keeps_its_description_and_progress() {
        let f = Fixture::new();
        let quest = f.create(Some("- [x] headphones\n- [ ] lunch"));
        let completed = f.quests.complete(&quest.id, Some("dev-a")).unwrap().quest;
        assert_eq!(completed.id, quest.id);
        assert_eq!(completed.status, "completed");
        assert!(completed.completed_at.is_some());
        assert_eq!(completed.description, quest.description);
        assert_eq!(checklist::counts(completed.description.as_deref()), (1, 2));
        assert_eq!(f.quests.get(&quest.id).unwrap(), completed);
    }

    #[test]
    fn editing_a_checklist_after_completion_keeps_the_completed_state() {
        let f = Fixture::new();
        let quest = f.create(Some("- [ ] headphones"));
        let completed = f.quests.complete(&quest.id, None).unwrap().quest;
        let changed = f.update_description(
            &quest.id,
            "- [ ] headphones\n- [ ] late addition",
            EditScope::All,
        );
        assert_eq!(changed.id, quest.id);
        assert_eq!(changed.status, "completed");
        assert_eq!(changed.completed_at, completed.completed_at);
        assert_eq!(
            changed.description.as_deref(),
            Some("- [ ] headphones\n- [ ] late addition")
        );
        assert_eq!(checklist::counts(changed.description.as_deref()), (0, 2));
    }

    fn day(offset: i64) -> String {
        period_key_of(chrono::Local::now().date_naive() + chrono::Duration::days(offset))
    }
    const DAILY: &str = r#"{"preset":"daily"}"#;

    #[test]
    fn a_repeating_quest_stores_no_day_rows_until_a_day_is_closed() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-2), DAILY, None);
        let listed = f.quests.list(ListQuestsInput::default()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, quest.id);
        assert_eq!(listed[0].due.as_deref(), Some(day(-2).as_str()));
        assert!(f.marks(&quest.id).is_empty());
        let changed = f.quests.complete(&quest.id, None).unwrap();
        assert_eq!(
            f.marks(&quest.id),
            vec![(day(-2), Some("completed".to_string()))]
        );
        assert_eq!(changed.quest.due.as_deref(), Some(day(-1).as_str()));
        assert_eq!(changed.quest.status, "active");
        assert_eq!(f.docs.list_quests("1").unwrap().len(), 1);
    }

    #[test]
    fn complete_through_today_closes_each_open_day_through_today() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-3), DAILY, None);
        let changed = f.quests.complete_open_days(&quest.id, None).unwrap();
        let expected: Vec<_> = (-3..=0)
            .map(|offset| (day(offset), Some("completed".to_string())))
            .collect();
        assert_eq!(f.marks(&quest.id), expected);
        assert_eq!(changed.occurrences.len(), 4);
        assert_eq!(changed.quest.due.as_deref(), Some(day(1).as_str()));
        assert!(f.quests.complete_open_days(&quest.id, None).is_err());
    }

    #[test]
    fn a_repeating_day_comes_to_focus_at_its_time() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-2), DAILY, None);
        f.quests.set_focus(&quest.id, "manual").unwrap();
        assert_eq!(
            f.quests.focus(Utc::now()).unwrap().map(|q| q.id),
            Some(quest.id.clone())
        );
        f.quests.complete_open_days(&quest.id, None).unwrap();
        assert_eq!(f.quests.focus(Utc::now()).unwrap().map(|q| q.id), None);
        let at = crate::utils::due_time::compute_fire_utc(&day(1), Some("20:00")).unwrap();
        assert_eq!(
            f.quests
                .focus(at - chrono::Duration::minutes(1))
                .unwrap()
                .map(|q| q.id),
            None
        );
        assert_eq!(f.quests.focus(at).unwrap().map(|q| q.id), Some(quest.id));
    }

    #[test]
    fn reopening_a_closed_day_removes_its_empty_mark() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-1), DAILY, None);
        f.quests.complete(&quest.id, None).unwrap();
        let reopened = f
            .quests
            .update(
                &quest.id,
                QuestUpdatePatch::unchanged(status_patch("active")),
                EditScope::All,
                Some(&day(-1)),
                None,
            )
            .unwrap();
        assert_eq!(reopened.removed_occurrences, vec![day(-1)]);
        assert!(f.marks(&quest.id).is_empty());
        assert_eq!(reopened.quest.due.as_deref(), Some(day(-1).as_str()));
    }

    #[test]
    fn a_day_edit_overrides_one_day_and_an_all_days_edit_changes_every_day() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-1), DAILY, None);
        let rename = |title: &str| {
            QuestUpdatePatch::unchanged(UpdateQuestInput {
                title: Some(title.to_string()),
                ..UpdateQuestInputBuilder::default().build()
            })
        };
        f.quests
            .update(&quest.id, rename("Gym (short)"), EditScope::Day, None, None)
            .unwrap();
        assert_eq!(f.quests.get(&quest.id).unwrap().title, "Gym");
        assert_eq!(f.quests.resolved(&quest.id).unwrap().title, "Gym (short)");
        f.quests
            .update(&quest.id, rename("Run"), EditScope::All, None, None)
            .unwrap();
        assert_eq!(f.quests.get(&quest.id).unwrap().title, "Run");
        assert_eq!(f.quests.resolved(&quest.id).unwrap().title, "Gym (short)");
        f.quests.complete(&quest.id, None).unwrap();
        assert_eq!(f.quests.resolved(&quest.id).unwrap().title, "Run");
    }

    // D8 removes item merging. Day text overrides stay separate from all-day text.
    #[test]
    fn a_day_description_keeps_its_copy_when_the_template_text_changes() {
        let f = Fixture::new();
        let template = "- [ ] headphones\n- [ ] charger";
        let quest = f.create_repeating(&day(0), DAILY, Some(template));
        let checked =
            f.update_description(&quest.id, "- [x] headphones\n- [ ] charger", EditScope::Day);
        assert!(checklist::parse(checked.description.as_deref().unwrap())[0].checked);
        assert_eq!(
            f.quests.get(&quest.id).unwrap().description.as_deref(),
            Some(template)
        );
        let changed = f.update_description(
            &quest.id,
            "- [ ] headphones\n- [ ] charger\n- [ ] lunch",
            EditScope::All,
        );
        assert_eq!(
            changed.description.as_deref(),
            Some("- [x] headphones\n- [ ] charger")
        );
        assert_eq!(checklist::counts(changed.description.as_deref()), (1, 2));
        assert_eq!(f.quests.occurrences(&quest.id).unwrap().len(), 1);
        assert_eq!(
            f.quests.occurrences(&quest.id).unwrap()[0].period_key,
            day(0)
        );
        f.quests.complete(&quest.id, None).unwrap();
        let next = f.quests.resolved(&quest.id).unwrap();
        assert_eq!(next.due.as_deref(), Some(day(1).as_str()));
        assert_eq!(
            next.description.as_deref(),
            Some("- [ ] headphones\n- [ ] charger\n- [ ] lunch")
        );
        assert_eq!(checklist::counts(next.description.as_deref()), (0, 3));
        assert!(checklist::parse(next.description.as_deref().unwrap())
            .iter()
            .all(|item| !item.checked));
    }

    #[test]
    fn stopping_the_repeat_ends_the_rule_at_the_last_closed_day() {
        let f = Fixture::new();
        let quest = f.create_repeating(&day(-2), DAILY, None);
        f.quests.complete(&quest.id, None).unwrap();
        f.quests
            .update(
                &quest.id,
                QuestUpdatePatch {
                    repeat_rule: QuestFieldPatch::Clear,
                    ..QuestUpdatePatch::unchanged(UpdateQuestInputBuilder::default().build())
                },
                EditScope::All,
                None,
                None,
            )
            .unwrap();
        let stored = f.quests.get(&quest.id).unwrap();
        assert_eq!(stored.status, "completed");
        assert!(stored.repeat_rule.as_deref().unwrap().contains(&day(-2)));
        assert!(f
            .quests
            .list(ListQuestsInput {
                filter: QuestFilter {
                    status: Some("active".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap()
            .is_empty());
        assert_eq!(
            f.marks(&quest.id),
            vec![(day(-2), Some("completed".to_string()))]
        );
    }

    #[test]
    fn a_rule_that_ends_after_n_has_no_open_day_after_n_completions() {
        let f = Fixture::new();
        let quest = f.create_repeating(
            &day(-5),
            r#"{"preset":"daily","end":"after_n","end_after":2}"#,
            None,
        );
        f.quests.complete_open_days(&quest.id, None).unwrap();
        assert_eq!(f.marks(&quest.id).len(), 2);
        assert!(f
            .quests
            .list(ListQuestsInput {
                filter: QuestFilter {
                    status: Some("active".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap()
            .is_empty());
    }

    #[test]
    fn custom_rules_compute_their_dates() {
        let quest_with = |due: &str, rule: &str| Quest {
            due: Some(due.to_string()),
            repeat_rule: Some(rule.to_string()),
            ..test_quest_row()
        };
        let none: Vec<QuestOccurrence> = Vec::new();
        let quest = quest_with(
            "2026-03-02",
            r#"{"preset":"custom","interval":2,"days_of_week":["Mo","We"]}"#,
        );
        let repeating = RepeatingQuest::new(&quest, &none).unwrap();
        let dates: Vec<_> = repeating.dates().take(4).map(period_key_of).collect();
        assert_eq!(
            dates,
            ["2026-03-02", "2026-03-04", "2026-03-16", "2026-03-18"]
        );
        let quest = quest_with(
            "2026-03-01",
            r#"{"preset":"custom","interval":3,"unit":"day"}"#,
        );
        let repeating = RepeatingQuest::new(&quest, &none).unwrap();
        let dates: Vec<_> = repeating.dates().take(3).map(period_key_of).collect();
        assert_eq!(dates, ["2026-03-01", "2026-03-04", "2026-03-07"]);
    }

    fn test_quest_row() -> Quest {
        Quest {
            id: "q".to_string(),
            space_id: "1".to_string(),
            title: "Gym".to_string(),
            description: None,
            status: "active".to_string(),
            energy: crate::models::ENERGY_MEDIUM,
            priority: crate::models::PRIORITY_MEDIUM,
            due: None,
            due_time: None,
            repeat_rule: None,
            completed_at: None,
            order_rank: "a0".to_string(),
            focus_enter_count: 0,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            is_checklist: false,
            deleted_at: None,
            moved_to: None,
        }
    }
}
