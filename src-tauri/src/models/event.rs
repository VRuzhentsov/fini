//! Durable domain facts carried to backend subscribers and the UI.
//! A quest event identifies the quest. Each subscriber reads the data it needs.
//! Backend notification order separates normal edits from backup events (`None`).
//! The order is not sent to the UI.

use serde::Serialize;

use crate::models::channel::ChannelKind;
use crate::models::Reminder;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
#[allow(clippy::large_enum_variant)]
pub enum Event {
    /// A session on one channel to one paired device started or ended: the
    /// channel row turns green or grey.
    #[serde(rename_all = "camelCase")]
    SessionChanged {
        peer_device_id: String,
        kind: ChannelKind,
        established: bool,
    },
    /// The channels of one paired device changed: added, removed, switched,
    /// or the primary changed.
    #[serde(rename_all = "camelCase")]
    ChannelsChanged { peer_device_id: String },
    /// The Bluetooth adapter of this device became usable or unusable: the
    /// Bluetooth row of each paired device can change colour.
    AdapterChanged,
    /// The paired devices changed: a pair was made or removed.
    PairedDevicesChanged,
    /// The devices that Add Device can list changed.
    AvailableDevicesChanged,
    /// A pair request arrived, was answered, or ended.
    PairRequestsChanged,
    /// Quests, spaces or mappings changed because of a peer.
    SpaceDataChanged,
    /// A paired device asked to sync a space, or ended the sync of one.
    SpaceMappingRequestsChanged,
    /// A version comparison, durable edit or channel status changed the sync summary.
    SyncQueueChanged,
    /// A channel heard a paired device: a connection to it can start now.
    #[serde(rename_all = "camelCase")]
    DeviceHeard {
        peer_device_id: String,
        kind: ChannelKind,
    },
    /// A connection to a paired device failed or was rejected, or the wait
    /// after that ended: the work for it can go another way, or try again.
    #[serde(rename_all = "camelCase")]
    ConnectChanged {
        peer_device_id: String,
        kind: ChannelKind,
    },
    /// Device reminders were imported, also when the quest data stayed the same.
    #[serde(rename_all = "camelCase")]
    RemindersImported { quest_ids: Vec<String> },
    /// A source-local change is not proof that a device-wide identity was deleted.
    #[serde(rename = "quest-updated", rename_all = "camelCase")]
    QuestSourceUpdated {
        quest_id: String,
        #[serde(skip)]
        space_ids: Vec<String>,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// A quest was created on this device, including a CLI import, or by a peer.
    #[serde(rename_all = "camelCase")]
    QuestCreated {
        quest_id: String,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// A quest or its days changed on this device, including a CLI import, or by a peer.
    #[serde(rename_all = "camelCase")]
    QuestUpdated {
        quest_id: String,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// A quest was deleted on this device, including a CLI import, or by a peer.
    #[serde(rename_all = "camelCase")]
    QuestDeleted {
        quest_id: String,
        #[serde(skip)]
        reminders: Vec<Reminder>,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// A quest was restored on this device, including a CLI import, or by a peer.
    #[serde(rename_all = "camelCase")]
    QuestRestored {
        quest_id: String,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// No stored copy of a purged quest remains on this device.
    #[serde(rename_all = "camelCase")]
    QuestPurged {
        quest_id: String,
        #[serde(skip)]
        notification_order: Option<u64>,
    },
    /// The durable metadata of one space changed.
    #[serde(rename_all = "camelCase")]
    SpaceUpdated { space_id: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quest_event_keeps_its_ui_fields() {
        for notification_order in [Some(1), None] {
            let event = Event::QuestUpdated {
                quest_id: "quest".to_string(),
                notification_order,
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                serde_json::json!({"type": "quest-updated", "questId": "quest"}),
            );
        }
    }
}
