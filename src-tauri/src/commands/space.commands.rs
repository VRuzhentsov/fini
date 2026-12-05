#![cfg(any(feature = "ui-plane", test))]

use std::sync::Arc;

use tauri::State;

use crate::models::{CreateSpaceInput, Space, UpdateSpaceInput};
use crate::repositories::{ReminderRepository, SpaceDocDataSource, SpaceRepository};
use crate::services::event_bus_service::EventBus;
use crate::services::space_sync_service::SpaceSyncService;

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_list(spaces: State<Arc<SpaceRepository>>) -> Result<Vec<Space>, String> {
    spaces.list()
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_create(
    spaces: State<Arc<SpaceRepository>>,
    docs: State<Arc<dyn SpaceDocDataSource>>,
    reminders: State<Arc<ReminderRepository>>,
    space_sync: State<Arc<SpaceSyncService>>,
    bus: State<Arc<EventBus>>,
    input: CreateSpaceInput,
) -> Result<Space, String> {
    update_space(
        &spaces,
        docs.inner().as_ref(),
        &reminders,
        &space_sync,
        &bus,
        false,
        || spaces.create(input),
    )
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_update(
    spaces: State<Arc<SpaceRepository>>,
    docs: State<Arc<dyn SpaceDocDataSource>>,
    reminders: State<Arc<ReminderRepository>>,
    space_sync: State<Arc<SpaceSyncService>>,
    bus: State<Arc<EventBus>>,
    id: String,
    input: UpdateSpaceInput,
) -> Result<Space, String> {
    update_space(
        &spaces,
        docs.inner().as_ref(),
        &reminders,
        &space_sync,
        &bus,
        false,
        || spaces.update(&id, input),
    )
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_delete(
    spaces: State<Arc<SpaceRepository>>,
    docs: State<Arc<dyn SpaceDocDataSource>>,
    reminders: State<Arc<ReminderRepository>>,
    space_sync: State<Arc<SpaceSyncService>>,
    bus: State<Arc<EventBus>>,
    id: String,
) -> Result<(), String> {
    update_space(
        &spaces,
        docs.inner().as_ref(),
        &reminders,
        &space_sync,
        &bus,
        true,
        || spaces.delete(&id).map(|_| ()),
    )
}

fn update_space<T>(
    spaces: &SpaceRepository,
    docs: &dyn SpaceDocDataSource,
    reminders: &ReminderRepository,
    space_sync: &SpaceSyncService,
    bus: &EventBus,
    space_deleted: bool,
    write: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let _ = (spaces, docs, reminders, bus);
    space_sync.update_local(space_deleted, write)
}
