use super::{DbDataSource, LocalWrite};
use crate::models::{Device, Identity};
use crate::services::db::utc_now;
use serde::Deserialize;
use std::{path::Path, sync::Arc};

pub enum DeviceFilter<'a> {
    Id(&'a str),
    PinnedKey(&'a str),
}
impl<'a> From<&'a str> for DeviceFilter<'a> {
    fn from(id: &'a str) -> Self {
        Self::Id(id)
    }
}
impl<'a> From<&'a String> for DeviceFilter<'a> {
    fn from(id: &'a String) -> Self {
        Self::Id(id)
    }
}

#[derive(Clone)]
pub struct DeviceRepository {
    db: Arc<dyn DbDataSource>,
}

impl DeviceRepository {
    pub fn new(db: Arc<dyn DbDataSource>) -> Self {
        Self { db }
    }

    pub fn update_identity(&self, app_data_dir: &Path) -> Result<Identity, String> {
        #[derive(Deserialize)]
        struct FileIdentity {
            device_id: String,
        }
        let old_path = app_data_dir.join("device_identity.json");
        let identity = self.db.write_transaction(|db| {
            let device_id = db
                .find_setting("device.id")?
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    std::fs::read_to_string(&old_path)
                        .ok()
                        .and_then(|raw| serde_json::from_str::<FileIdentity>(&raw).ok())
                        .map(|file| file.device_id)
                        .filter(|id| !id.trim().is_empty())
                })
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let old_name = db.find_setting("device.name")?;
            let hostname = std::env::var("HOSTNAME")
                .or_else(|_| std::env::var("COMPUTERNAME"))
                .ok()
                .filter(|name| !name.trim().is_empty())
                .or(old_name)
                .unwrap_or_else(|| {
                    format!("fini-{}", device_id.chars().take(8).collect::<String>())
                });
            let secret_key = db
                .find_setting("device.secret_key")?
                .and_then(|hex| hex.parse::<iroh::SecretKey>().ok())
                .unwrap_or_else(iroh::SecretKey::generate);
            let hex = secret_key
                .to_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            db.write(LocalWrite::Setting(
                "device.id".to_string(),
                device_id.clone(),
            ))?;
            db.write(LocalWrite::Setting(
                "device.name".to_string(),
                hostname.clone(),
            ))?;
            db.write(LocalWrite::Setting("device.secret_key".to_string(), hex))?;
            Ok(Identity {
                device_id,
                hostname,
                endpoint_id: secret_key.public().to_string(),
                secret_key,
            })
        })?;
        if old_path.exists() {
            std::fs::remove_file(old_path).map_err(|error| error.to_string())?;
        }
        Ok(identity)
    }

    pub fn list(&self) -> Result<Vec<Device>, String> {
        self.db.read(|db| db.list_devices())
    }
    pub fn find<'a>(&self, filter: impl Into<DeviceFilter<'a>>) -> Result<Option<Device>, String> {
        let filter = filter.into();
        self.db.read(|db| {
            Ok(db.list_devices()?.into_iter().find(|row| match filter {
                DeviceFilter::Id(id) => row.peer_device_id == id,
                DeviceFilter::PinnedKey(key) => row.endpoint_id.as_deref() == Some(key),
            }))
        })
    }
    pub fn is_paired(&self, id: &str) -> bool {
        self.find(id).ok().flatten().is_some()
    }
    pub fn ids(&self) -> Vec<String> {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .map(|row| row.peer_device_id)
            .collect()
    }
    pub fn update(&self, id: &str, name: &str, key: Option<&str>) -> Result<Device, String> {
        self.db.write_transaction(|db| {
            let now = utc_now();
            let mut row = db
                .list_devices()?
                .into_iter()
                .find(|row| row.peer_device_id == id)
                .unwrap_or_else(|| Device {
                    peer_device_id: id.to_string(),
                    display_name: name.to_string(),
                    paired_at: now.clone(),
                    last_seen_at: None,
                    pair_state: "paired".to_string(),
                    endpoint_id: None,
                });
            row.display_name = name.to_string();
            row.last_seen_at = Some(now);
            if let Some(key) = key {
                row.endpoint_id = Some(key.to_string());
            }
            db.write(LocalWrite::Device(row.clone()))?;
            Ok(row)
        })
    }
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.db
            .write_transaction(|db| db.write(LocalWrite::DeleteDevice(id.to_string())))
    }
    pub fn set_last_seen(&self, id: &str, at: &str) -> Result<(), String> {
        self.db.write_transaction(|db| {
            if let Some(mut row) = db
                .list_devices()?
                .into_iter()
                .find(|row| row.peer_device_id == id)
            {
                row.last_seen_at = Some(at.to_string());
                db.write(LocalWrite::Device(row))?;
            }
            Ok(())
        })
    }
    pub fn pinned_key(&self, id: &str) -> Option<String> {
        self.find(id).ok().flatten().and_then(|row| row.endpoint_id)
    }
    pub fn has_pinned_key(&self, id: &str, key: Option<&str>) -> bool {
        key.is_some() && self.pinned_key(id).as_deref() == key
    }
}
