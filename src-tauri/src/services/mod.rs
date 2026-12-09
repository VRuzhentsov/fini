#[cfg(all(any(feature = "ui-plane", test), target_os = "linux"))]
#[path = "appimage-desktop.service.rs"]
pub mod appimage_desktop;
#[path = "backup.service.rs"]
pub mod backup;
#[cfg(all(target_os = "android", feature = "ui-plane"))]
#[path = "ble-plugin.service.rs"]
pub mod ble_plugin;
#[cfg(all(
    feature = "ui-plane",
    any(target_os = "linux", target_os = "android", target_os = "windows")
))]
#[path = "bluetooth-channel.service.rs"]
pub mod bluetooth_channel_service;
#[path = "channel.service.rs"]
pub mod channel_service;
#[cfg(feature = "cli-plane")]
#[path = "cli.service.rs"]
pub mod cli;
#[cfg(feature = "cli-plane")]
#[path = "cli-update.service.rs"]
pub mod cli_update;
#[path = "db.service.rs"]
pub mod db;
#[cfg(feature = "ui-plane")]
#[path = "desktop-update.service.rs"]
pub mod desktop_update;
#[path = "device.service.rs"]
pub mod device_service;
#[path = "event-bus.service.rs"]
pub mod event_bus_service;
#[path = "network-channel.service.rs"]
pub mod network_channel_service;
#[cfg(any(feature = "ui-plane", test))]
#[path = "notification.service.rs"]
pub mod notification;
#[cfg(any(feature = "ui-plane", test))]
#[path = "reconciler.service.rs"]
pub mod reconciler;
#[path = "reminder.service.rs"]
pub mod reminder;
#[path = "settings.service.rs"]
pub mod settings;
#[path = "space-sync.service.rs"]
pub mod space_sync_service;
#[path = "update-recovery.service.rs"]
pub mod update_recovery;

/// The Bluetooth channel when `ble-gatt` is not compiled in (on macOS, and
/// without `ui-plane`, for example in the CLI): the same name as the real
/// one, so that the other services need no platform branches. It reports
/// that Bluetooth is not supported.
#[cfg(not(all(
    feature = "ui-plane",
    any(target_os = "linux", target_os = "android", target_os = "windows")
)))]
pub mod bluetooth_channel_service {
    use std::sync::Arc;

    use crate::models::Identity;
    use crate::repositories::{ChannelRepository, DeviceRepository};
    use crate::services::channel_service::{
        ChannelKind, ChannelProblem, ChannelService, LinkHandlers,
    };
    use crate::services::event_bus_service::EventBus;

    pub struct BluetoothChannelService {
        channels: Arc<ChannelRepository>,
    }

    impl BluetoothChannelService {
        pub fn new(
            _identity: Identity,
            _devices: Arc<DeviceRepository>,
            channels: Arc<ChannelRepository>,
            _bus: Arc<EventBus>,
        ) -> Arc<Self> {
            Arc::new(Self { channels })
        }

        pub fn set_advertising(&self) {}

        pub fn connect_once_after_switch_on(&self, _peer_id: &str) {}

        pub fn note_refused(&self, _peer_id: &str) {}
    }

    #[async_trait::async_trait]
    impl ChannelService for BluetoothChannelService {
        fn kind(&self) -> ChannelKind {
            ChannelKind::Bluetooth
        }

        fn channels(&self) -> &ChannelRepository {
            &self.channels
        }

        fn set_link_handlers(&self, _handlers: LinkHandlers) {}

        fn available(&self) -> bool {
            false
        }

        /// No adapter on this platform, so there is no radio to be off.
        #[cfg(any(feature = "ui-plane", test))]
        async fn probe(&self) -> bool {
            true
        }

        fn problem(&self) -> Option<ChannelProblem> {
            Some(ChannelProblem::BluetoothNotSupported)
        }
    }
}
