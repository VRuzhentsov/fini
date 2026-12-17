//! Selected domain state shared by local writes, peer imports and CLI imports.
use std::collections::{BTreeMap, BTreeSet};

use crate::models::{Event, Quest, QuestOccurrence, Reminder, Space};
use crate::repositories::{ReminderRepository, SpaceDocDataSource};
use crate::services::event_bus_service::EventBus;

#[allow(
    clippy::multiple_inherent_impl,
    reason = "The state module owns scoped state publication"
)]
impl super::SpaceSyncService {
    pub(super) fn check_running(&self) -> Result<(), String> {
        if *self.stopping.borrow() {
            Err("space sync is stopped".into())
        } else {
            Ok(())
        }
    }

    pub(super) fn start_task(
        &self,
        future: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        let mut stopping = self.stopping.subscribe();
        let task = tauri::async_runtime::spawn(async move {
            tokio::select! {
                biased;
                _ = stopping.wait_for(|stop| *stop) => {},
                () = future => {},
            }
        });
        #[cfg(feature = "ui-plane")]
        self.keeper_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(task);
        #[cfg(not(feature = "ui-plane"))]
        let _ = task;
    }

    pub fn stop_admission(&self) {
        self.stopping.send_replace(true);
        if let Ok(sessions) = self.sessions.lock() {
            for sender in sessions.running.values() {
                sender.close.notify_one();
            }
        }
    }

    pub fn shutdown(&self) {
        self.stop_admission();
        // Commands that passed admission keep their write locks until publication ends.
        let owners: Vec<_> = self
            .local_writes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for owner in owners {
            let _write = owner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        {
            let _comparison = self
                .comparison_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        #[cfg(feature = "ui-plane")]
        let tasks: Vec<_> = self
            .keeper_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        #[cfg(feature = "ui-plane")]
        for task in tasks {
            if let Err(error) = tauri::async_runtime::block_on(task) {
                log::warn!("[space-sync] task stopped with an error: {error}");
            }
        }
        // SessionGuard releases each claim after the session loop ends.
        while !self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .running
            .is_empty()
        {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    pub fn create_local_space(
        &self,
        spaces: &crate::repositories::SpaceRepository,
        input: crate::models::CreateSpaceInput,
    ) -> Result<Space, String> {
        let _comparison = self
            .comparison_lock
            .lock()
            .map_err(|error| error.to_string())?;
        self.check_running()?;
        let space = spaces.create(input)?;
        self.bus.publish(Event::SpaceDataChanged);
        self.bus.publish(Event::SyncQueueChanged);
        self.wake();
        Ok(space)
    }

    pub fn update_local_selected<T>(
        &self,
        ids: &[String],
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.check_running()?;
        if ids.is_empty() {
            return self.update_local(false, write);
        }
        let mut keys = ids.to_vec();
        keys.sort();
        keys.dedup();
        let owners = {
            let mut owners = self
                .local_writes
                .lock()
                .map_err(|error| error.to_string())?;
            keys.iter()
                .map(|id| {
                    owners
                        .entry(id.clone())
                        .or_insert_with(|| std::sync::Arc::new(std::sync::Mutex::new(())))
                        .clone()
                })
                .collect::<Vec<_>>()
        };
        let _writes = owners
            .iter()
            .map(|owner| owner.lock().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        self.check_running()?;
        let order_before = Self::local_rows(&self.spaces)?.0;
        let before = SpaceState::get_selected(self.docs.as_ref(), &self.reminders, ids)?;
        let result = write();
        let after = SpaceState::get_selected(self.docs.as_ref(), &self.reminders, ids)?;
        for (id, space) in &after.spaces {
            if before.spaces.get(id) != Some(space) {
                self.bus.publish(Event::SpaceUpdated {
                    space_id: id.clone(),
                });
            }
        }
        if order_before != Self::local_rows(&self.spaces)?.0 {
            self.bus.publish(Event::SpaceDataChanged);
        }
        // A scoped change does not prove device-wide deletion.
        let notification_order = Some(self.bus.create_notification_order());
        let changed: BTreeSet<_> = before
            .quests
            .keys()
            .chain(after.quests.keys())
            .filter(|id| before.quests.get(*id) != after.quests.get(*id))
            .cloned()
            .collect();
        for quest_id in changed {
            self.bus.publish(Event::QuestSourceUpdated {
                quest_id,
                space_ids: ids.to_vec(),
                notification_order,
            });
        }
        // Keep the complete comparison baseline intact. A selected copy must
        // not overwrite a globally selected duplicate from another source.
        if before.vectors != after.vectors {
            self.bus.publish(Event::SyncQueueChanged);
            self.wake();
        }
        result
    }
}

#[derive(Clone, Default)]
pub struct SpaceState {
    pub quests: BTreeMap<String, (Quest, Vec<QuestOccurrence>)>,
    pub reminders: BTreeMap<String, Vec<Reminder>>,
    pub spaces: BTreeMap<String, Space>,
    pub vectors: BTreeMap<String, Vec<u8>>,
}

impl SpaceState {
    pub fn get(
        docs: &dyn SpaceDocDataSource,
        reminders: &ReminderRepository,
    ) -> Result<Self, String> {
        Self::get_selected(docs, reminders, &[])
    }

    pub fn get_selected(
        docs: &dyn SpaceDocDataSource,
        reminders: &ReminderRepository,
        ids: &[String],
    ) -> Result<Self, String> {
        let mut state = Self::default();
        let mut spaces = if ids.is_empty() {
            docs.list_spaces()?
        } else {
            ids.iter()
                .map(|id| docs.space(id))
                .collect::<Result<Vec<_>, _>>()?
        };
        spaces.sort_by(|a, b| a.id.as_bytes().cmp(b.id.as_bytes()));
        for space in spaces {
            let mut occurrences = BTreeMap::<String, Vec<QuestOccurrence>>::new();
            for day in docs.list_occurrences(&space.id)? {
                occurrences
                    .entry(day.quest_id.clone())
                    .or_default()
                    .push(day);
            }
            for quest in docs.list_quests(&space.id)? {
                let selected = state.quests.get(&quest.id);
                if selected.is_some_and(|(selected, _)| {
                    (
                        selected.moved_to.is_none(),
                        selected.deleted_at.is_some(),
                        selected.space_id.as_bytes(),
                    ) <= (
                        quest.moved_to.is_none(),
                        quest.deleted_at.is_some(),
                        quest.space_id.as_bytes(),
                    )
                }) {
                    continue;
                }
                let mut days = occurrences.remove(&quest.id).unwrap_or_default();
                days.sort_by(|a, b| a.period_key.cmp(&b.period_key));
                state.quests.insert(quest.id.clone(), (quest, days));
            }
            state
                .vectors
                .insert(space.id.clone(), docs.version_vector(&space.id)?);
            state.spaces.insert(space.id.clone(), space);
        }
        for reminder in reminders.all()? {
            state
                .reminders
                .entry(reminder.quest_id.clone())
                .or_default()
                .push(reminder);
        }
        Ok(state)
    }

    pub fn publish(&self, after: &Self, bus: &EventBus, space_deleted: bool) -> BTreeSet<String> {
        self.publish_notifications(
            after,
            bus,
            space_deleted,
            Some(bus.create_notification_order()),
        )
    }

    pub fn publish_import(
        &self,
        after: &Self,
        bus: &EventBus,
        space_deleted: bool,
    ) -> BTreeSet<String> {
        self.publish_notifications(after, bus, space_deleted, None)
    }

    fn publish_notifications(
        &self,
        after: &Self,
        bus: &EventBus,
        space_deleted: bool,
        notification_order: Option<u64>,
    ) -> BTreeSet<String> {
        let ids: BTreeSet<_> = self
            .quests
            .keys()
            .chain(after.quests.keys())
            .cloned()
            .collect();
        let mut ids: Vec<_> = ids.into_iter().collect();
        // Cancel old timers before scheduling a moved reminder with the same id.
        ids.sort_by_key(|id| {
            after
                .quests
                .get(id)
                .is_some_and(|(quest, _)| quest.deleted_at.is_none() && quest.moved_to.is_none())
        });
        let mut changed = BTreeSet::new();
        for quest_id in ids {
            let before = self.quests.get(&quest_id);
            let next = after.quests.get(&quest_id);
            // Device reminders do not change the quest. The CLI comparison schedules changed rules.
            if before == next {
                continue;
            }
            let event = match (before, next) {
                (_, Some((quest, _))) if quest.moved_to.is_some() => Event::QuestDeleted {
                    quest_id: quest_id.clone(),
                    notification_order,
                    reminders: self.reminders.get(&quest_id).cloned().unwrap_or_default(),
                },
                (None, Some(_)) => Event::QuestCreated {
                    quest_id: quest_id.clone(),
                    notification_order,
                },
                (Some(_), None) if space_deleted => Event::QuestDeleted {
                    quest_id: quest_id.clone(),
                    notification_order,
                    reminders: self.reminders.get(&quest_id).cloned().unwrap_or_default(),
                },
                (Some(_), None) => Event::QuestPurged {
                    quest_id: quest_id.clone(),
                    notification_order,
                },
                (Some((old, _)), Some((new, _)))
                    if old.deleted_at.is_none() && new.deleted_at.is_some() =>
                {
                    Event::QuestDeleted {
                        quest_id: quest_id.clone(),
                        notification_order,
                        reminders: self.reminders.get(&quest_id).cloned().unwrap_or_default(),
                    }
                }
                (Some((old, _)), Some((new, _)))
                    if old.deleted_at.is_some() && new.deleted_at.is_none() =>
                {
                    Event::QuestRestored {
                        quest_id: quest_id.clone(),
                        notification_order,
                    }
                }
                (Some(_), Some(_)) => Event::QuestUpdated {
                    quest_id: quest_id.clone(),
                    notification_order,
                },
                (None, None) => continue,
            };
            bus.publish(event);
            changed.insert(quest_id);
        }
        changed
    }
}
