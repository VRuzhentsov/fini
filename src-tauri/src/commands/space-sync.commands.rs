//! The Tauri commands of SpaceSyncService.
use crate::commands::ReadyState as State;
use crate::models::channel::ChannelKind;
use crate::services::channel_service::CustomSpaceDescriptor;
use crate::services::space_sync_service::{
    IncomingSpaceMappingUpdate, SpaceMappingApplyResult, SpaceResolutionMode, SpaceSyncComparison,
    SpaceSyncService, SpaceSyncStatus, SyncQueueSummary,
};
use std::sync::Arc;

type SpaceSync<'a> = State<'a, Arc<SpaceSyncService>>;

#[tauri::command(async)]
pub fn space_sync_list_mappings(
    space_sync: SpaceSync,
    peer_device_id: String,
) -> Result<Vec<String>, String> {
    space_sync.list_mappings(&peer_device_id)
}

#[tauri::command(async)]
pub fn space_sync_update_mappings(
    space_sync: SpaceSync,
    peer_device_id: String,
    mapped_space_ids: Vec<String>,
) -> Result<Vec<String>, String> {
    space_sync.update_mappings(&peer_device_id, mapped_space_ids)
}

#[tauri::command(async)]
pub fn space_sync_accept_remote_mappings(
    space_sync: SpaceSync,
    peer_device_id: String,
    mapped_space_ids: Vec<String>,
    custom_spaces: Vec<CustomSpaceDescriptor>,
) -> Result<SpaceMappingApplyResult, String> {
    space_sync.accept_remote_mappings(&peer_device_id, mapped_space_ids, custom_spaces)
}

#[tauri::command(async)]
pub fn space_sync_set_custom_space_mapping(
    space_sync: SpaceSync,
    peer_device_id: String,
    remote_space_id: String,
    remote_space_name: Option<String>,
    resolution_mode: SpaceResolutionMode,
    existing_space_id: Option<String>,
) -> Result<SpaceMappingApplyResult, String> {
    space_sync.set_custom_space_mapping(
        &peer_device_id,
        remote_space_id,
        remote_space_name,
        resolution_mode,
        existing_space_id,
    )
}

#[tauri::command(async)]
pub fn space_sync_take_mapping_updates(space_sync: SpaceSync) -> Vec<IncomingSpaceMappingUpdate> {
    space_sync.take_space_mapping_updates()
}

#[tauri::command(async)]
pub async fn space_sync_compare(space_sync: SpaceSync<'_>) -> Result<SpaceSyncComparison, String> {
    space_sync.record_activity_up();
    let space_sync = space_sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || space_sync.compare())
        .await
        .map_err(|error| format!("comparison failed: {error}"))?
}

#[tauri::command(async)]
pub fn space_sync_status(
    space_sync: SpaceSync,
    peer_device_id: Option<String>,
) -> Result<SpaceSyncStatus, String> {
    space_sync.status(peer_device_id)
}

#[tauri::command(async)]
pub fn space_sync_queue_summary(
    space_sync: SpaceSync,
    peer_device_id: String,
) -> Result<SyncQueueSummary, String> {
    space_sync.queue_summary(peer_device_id)
}

#[tauri::command(async)]
pub fn space_sync_session_channel(
    space_sync: SpaceSync,
    peer_device_id: String,
) -> Option<ChannelKind> {
    space_sync.active_session_channel(&peer_device_id)
}
