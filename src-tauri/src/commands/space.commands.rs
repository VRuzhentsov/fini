#![cfg(any(feature = "ui-plane", test))]

use std::sync::Arc;

use tauri::State;

use crate::models::{CreateSpaceInput, Space, UpdateSpaceInput};
use crate::repositories::SpaceRepository;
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
    space_sync: State<Arc<SpaceSyncService>>,
    input: CreateSpaceInput,
) -> Result<Space, String> {
    space_sync.update_local(false, || spaces.create(input))
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_update(
    spaces: State<Arc<SpaceRepository>>,
    space_sync: State<Arc<SpaceSyncService>>,
    id: String,
    input: UpdateSpaceInput,
) -> Result<Space, String> {
    space_sync.update_local(false, || spaces.update(&id, input))
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command]
pub fn space_delete(
    spaces: State<Arc<SpaceRepository>>,
    space_sync: State<Arc<SpaceSyncService>>,
    id: String,
) -> Result<(), String> {
    space_sync.update_local(true, || spaces.delete(&id).map(|_| ()))
}
