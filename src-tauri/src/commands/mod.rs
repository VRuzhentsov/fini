//! The Tauri commands: the UI's RPC into the services (ADR-0010 D17). The
//! commands of each service are in one file.

#[path = "channel.commands.rs"]
pub mod channel_commands;
#[path = "device.commands.rs"]
pub mod device_commands;
#[cfg(any(feature = "ui-plane", test))]
#[path = "quest.commands.rs"]
pub mod quest_commands;
#[path = "space.commands.rs"]
pub mod space_commands;
#[path = "space-sync.commands.rs"]
pub mod space_sync_commands;

/// A command argument that admits domain calls only after core publication.
pub struct ReadyState<'a, T: Send + Sync + 'static>(tauri::State<'a, T>);

impl<'a, T: Send + Sync + 'static> ReadyState<'a, T> {
    pub fn inner(&self) -> &'a T {
        self.0.inner()
    }
}

impl<T: Send + Sync + 'static> std::ops::Deref for ReadyState<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0.inner()
    }
}

impl<'r, 'de: 'r, T: Send + Sync + 'static, R: tauri::Runtime> tauri::ipc::CommandArg<'de, R>
    for ReadyState<'r, T>
{
    fn from_command(
        command: tauri::ipc::CommandItem<'de, R>,
    ) -> Result<Self, tauri::ipc::InvokeError> {
        let owner = command
            .message
            .state_ref()
            .try_get::<crate::CoreStartup>()
            .ok_or_else(|| tauri::ipc::InvokeError::from("core startup is not registered"))?;
        owner
            .check_running()
            .map_err(tauri::ipc::InvokeError::from)?;
        let status = owner.snapshot();
        if status.state != crate::StartupState::Ready {
            return Err(tauri::ipc::InvokeError::from(
                status
                    .error
                    .unwrap_or_else(|| "core startup is loading".into()),
            ));
        }
        <tauri::State<'r, T> as tauri::ipc::CommandArg<'de, R>>::from_command(command).map(Self)
    }
}
