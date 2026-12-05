use super::{DbDataSource, LocalWrite};
use crate::models::{Channel, ChannelKind};
use crate::services::db::utc_now;
use std::sync::Arc;

#[derive(Clone)]
pub struct ChannelRepository {
    db: Arc<dyn DbDataSource>,
}
impl ChannelRepository {
    pub fn new(db: Arc<dyn DbDataSource>) -> Self {
        Self { db }
    }
    pub fn find(&self, id: &str, kind: ChannelKind) -> Option<Channel> {
        self.db
            .read(|db| {
                Ok(db.list_channels()?.into_iter().find(|row| {
                    row.device_id == id && ChannelKind::from_code(&row.channel_kind) == Some(kind)
                }))
            })
            .ok()
            .flatten()
    }
    pub fn is_enabled(&self, id: &str, kind: ChannelKind) -> bool {
        self.find(id, kind).is_some_and(|row| row.enabled)
    }
    pub fn update(
        &self,
        id: &str,
        kind: ChannelKind,
        enabled: bool,
        address: Option<&str>,
    ) -> Result<(), String> {
        self.db.write_transaction(|db| {
            let mut row = db
                .list_channels()?
                .into_iter()
                .find(|row| {
                    row.device_id == id && ChannelKind::from_code(&row.channel_kind) == Some(kind)
                })
                .unwrap_or_else(|| Channel {
                    device_id: id.to_string(),
                    channel_kind: kind.code().to_string(),
                    enabled,
                    is_primary: false,
                    address: None,
                    configured_at: utc_now(),
                });
            row.enabled = enabled;
            if !enabled {
                row.is_primary = false;
            }
            if let Some(address) = address {
                row.address = Some(address.to_string());
            }
            db.write(LocalWrite::Channel(row))
        })
    }
    pub fn set_primary(&self, id: &str, kind: Option<ChannelKind>) -> Result<(), String> {
        self.db.write_transaction(|db| {
            let rows = db
                .list_channels()?
                .into_iter()
                .filter(|row| row.device_id == id)
                .collect::<Vec<_>>();
            for mut row in rows.iter().cloned() {
                row.is_primary = false;
                db.write(LocalWrite::Channel(row))?;
            }
            if let Some(kind) = kind {
                if let Some(mut row) = rows
                    .into_iter()
                    .find(|row| ChannelKind::from_code(&row.channel_kind) == Some(kind))
                {
                    if !row.enabled {
                        return Err("a switched off channel cannot be primary".to_string());
                    }
                    row.is_primary = true;
                    db.write(LocalWrite::Channel(row))?;
                }
            }
            Ok(())
        })
    }
    pub fn primary_kind(&self, id: &str) -> Option<ChannelKind> {
        self.db
            .read(|db| {
                Ok(db
                    .list_channels()?
                    .into_iter()
                    .find(|row| row.device_id == id && row.is_primary)
                    .and_then(|row| ChannelKind::from_code(&row.channel_kind)))
            })
            .ok()
            .flatten()
    }
    pub fn record_address(&self, id: &str, kind: ChannelKind, address: &str) {
        let _ = self.db.write_transaction(|db| {
            if let Some(mut row) = db.list_channels()?.into_iter().find(|row| {
                row.device_id == id
                    && row.enabled
                    && ChannelKind::from_code(&row.channel_kind) == Some(kind)
            }) {
                row.address = Some(address.to_string());
                db.write(LocalWrite::Channel(row))?;
            }
            Ok(())
        });
    }
    pub fn enabled_channel_peers(&self, kind: ChannelKind) -> Vec<String> {
        self.db
            .read(|db| {
                Ok(db
                    .list_channels()?
                    .into_iter()
                    .filter(|row| {
                        row.enabled && ChannelKind::from_code(&row.channel_kind) == Some(kind)
                    })
                    .map(|row| row.device_id)
                    .collect())
            })
            .unwrap_or_default()
    }
}
