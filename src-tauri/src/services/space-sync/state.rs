//! Selected domain state shared by local writes, peer imports and CLI imports.
use std::collections::{BTreeMap, BTreeSet};

use crate::models::{Event, Quest, QuestOccurrence, Reminder, Space};
use crate::repositories::{ReminderRepository, SpaceDocDataSource};
use crate::services::event_bus_service::EventBus;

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
