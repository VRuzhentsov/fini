#![cfg(any(feature = "ui-plane", test))]

use std::sync::Arc;

use crate::commands::ReadyState as State;

use crate::models::{CreateSpaceInput, Space, UpdateSpaceInput};
use crate::repositories::{SpaceRepository, SpaceStatus};

#[tauri::command(async)]
pub async fn space_status(
    spaces: State<'_, Arc<SpaceRepository>>,
) -> Result<Vec<SpaceStatus>, String> {
    let spaces = spaces.inner().clone();
    tauri::async_runtime::spawn_blocking(move || spaces.status())
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command(async)]
pub async fn space_start(
    spaces: State<'_, Arc<SpaceRepository>>,
    space_id: String,
) -> Result<(), String> {
    let spaces = spaces.inner().clone();
    tauri::async_runtime::spawn_blocking(move || spaces.start(&space_id))
        .await
        .map_err(|error| error.to_string())?
}
use crate::services::space_sync_service::SpaceSyncService;

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn space_list(spaces: State<'_, Arc<SpaceRepository>>) -> Result<Vec<Space>, String> {
    let spaces = spaces.inner().clone();
    tauri::async_runtime::spawn_blocking(move || spaces.list())
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn space_create(
    spaces: State<'_, Arc<SpaceRepository>>,
    space_sync: State<'_, Arc<SpaceSyncService>>,
    input: CreateSpaceInput,
) -> Result<Space, String> {
    let spaces = spaces.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || space_sync.create_local_space(&spaces, input))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn space_update(
    spaces: State<'_, Arc<SpaceRepository>>,
    space_sync: State<'_, Arc<SpaceSyncService>>,
    id: String,
    input: UpdateSpaceInput,
) -> Result<Space, String> {
    let spaces = spaces.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        space_sync.update_local_selected(std::slice::from_ref(&id), || spaces.update(&id, input))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(feature = "ui-plane", test))]
#[tauri::command(async)]
pub async fn space_delete(
    spaces: State<'_, Arc<SpaceRepository>>,
    space_sync: State<'_, Arc<SpaceSyncService>>,
    id: String,
) -> Result<(), String> {
    let spaces = spaces.inner().clone();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        space_sync.update_local(true, || spaces.delete(&id).map(|_| ()))
    })
    .await
    .map_err(|error| error.to_string())?
}
