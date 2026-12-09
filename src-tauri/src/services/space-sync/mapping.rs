use std::collections::BTreeSet;

use super::UnresolvedCustomSpace;
use crate::models::Space;
use crate::repositories::{
    DeviceRepository, QuestRepository, SpaceDocDataSource, SpaceMappingRepository, SpaceRepository,
};
use crate::services::channel_service::CustomSpaceDescriptor;
use crate::services::db::utc_now;

pub(super) fn normalized_space_ids(ids: Vec<String>) -> Vec<String> {
    ids.into_iter()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn is_builtin_space_id(id: &str) -> bool {
    matches!(id, "1" | "2" | "3")
}

pub(super) fn placeholder_space_name(id: &str) -> String {
    format!("Shared {}", id.chars().take(8).collect::<String>())
}

pub(super) fn custom_space_descriptors(
    spaces: &SpaceRepository,
    ids: &[String],
) -> Result<Vec<CustomSpaceDescriptor>, String> {
    Ok(spaces
        .list()?
        .into_iter()
        .filter(|space| ids.contains(&space.id) && !is_builtin_space_id(&space.id))
        .map(|space| CustomSpaceDescriptor {
            space_id: space.id,
            name: space.name,
        })
        .collect())
}

pub(super) fn set_mappings(
    devices: &DeviceRepository,
    spaces: &SpaceRepository,
    mappings: &SpaceMappingRepository,
    peer: &str,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    if !devices.is_paired(peer) {
        return Err("paired device not found".to_string());
    }
    let desired = normalized_space_ids(ids);
    let existing = spaces.list()?;
    for id in &desired {
        if !existing.iter().any(|space| &space.id == id) {
            return Err(format!("unknown space id: {id}"));
        }
    }
    let current = mappings.active(peer)?;
    let removed = current
        .iter()
        .filter(|id| !desired.contains(id))
        .cloned()
        .collect::<Vec<_>>();
    let added = desired
        .iter()
        .filter(|id| !current.contains(id))
        .cloned()
        .collect::<Vec<_>>();
    mappings.stop(peer, &removed, &utc_now())?;
    mappings.start(peer, &added)?;
    mappings.active(peer)
}

pub(super) fn create_space(
    _docs: &dyn SpaceDocDataSource,
    spaces: &SpaceRepository,
    id: &str,
    name: &str,
) -> Result<(), String> {
    let rows = spaces.list()?;
    if rows.iter().any(|space| space.id == id) {
        return Ok(());
    }
    spaces.create_space(&Space {
        id: id.to_string(),
        name: name.to_string(),
        item_order: rows.iter().map(|space| space.item_order).max().unwrap_or(0) + 1,
        created_at: utc_now(),
    })
}

pub(super) fn move_space(
    docs: &dyn SpaceDocDataSource,
    spaces: &SpaceRepository,
    quests: &QuestRepository,
    mappings: &SpaceMappingRepository,
    from: &str,
    to: &str,
    name: Option<&str>,
) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    if is_builtin_space_id(from) {
        return Err("cannot move a built-in space to a custom space".to_string());
    }
    let local = spaces.get(from)?;
    create_space(docs, spaces, to, name.unwrap_or(&local.name))?;
    quests.move_space_quests(from, to)?;
    mappings.move_space(from, to)?;
    spaces.delete(from)?;
    Ok(())
}

pub(super) fn partition_remote_mapped_spaces(
    spaces: &SpaceRepository,
    ids: Vec<String>,
    custom: Vec<CustomSpaceDescriptor>,
) -> Result<(Vec<String>, Vec<UnresolvedCustomSpace>), String> {
    let existing = spaces.list()?;
    let mut resolved = Vec::new();
    let mut unresolved = Vec::new();
    for id in normalized_space_ids(ids) {
        if existing.iter().any(|space| space.id == id) {
            resolved.push(id);
        } else if is_builtin_space_id(&id) {
            // Built-in identities are already created at migration. A locally
            // removed one needs the same durable repository path as a custom one.
            let name = match id.as_str() {
                "1" => "Personal",
                "2" => "Family",
                _ => "Work",
            };
            let order = existing
                .iter()
                .map(|space| space.item_order)
                .max()
                .unwrap_or(0)
                + 1;
            spaces.create_space(&Space {
                id: id.clone(),
                name: name.to_string(),
                item_order: order,
                created_at: utc_now(),
            })?;
            resolved.push(id);
        } else {
            let name = custom
                .iter()
                .find(|space| space.space_id == id)
                .map(|space| space.name.clone())
                .unwrap_or_else(|| placeholder_space_name(&id));
            unresolved.push(UnresolvedCustomSpace { space_id: id, name });
        }
    }
    Ok((resolved, unresolved))
}
