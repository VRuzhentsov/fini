use std::collections::{BTreeMap, BTreeSet};
use std::fs;
#[cfg(unix)]
use std::fs::File;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use loro::{
    Container, ExportMode, Frontiers, LoroDoc, LoroMap, LoroText, LoroValue, ValueOrContainer,
    VersionVector, ID,
};

use super::SpaceDocDataSource;
use crate::models::quest::{energy_name, parse_energy_name, parse_priority_name, priority_name};
use crate::models::{Quest, QuestOccurrence, Space};

/// The lock covers doc edits, imports, file publication, and cache publication.
/// Each tuple holds the doc, metadata, quest cache, day cache, update names,
/// the snapshot bytes used for the last complete read, and unreadable quest ids.
#[allow(
    clippy::type_complexity,
    reason = "Keep the approved per-space cache private to the adapter"
)]
pub struct LoroSpaceDocDataSource {
    root: PathBuf,
    docs: Mutex<
        BTreeMap<
            String,
            (
                LoroDoc,
                Space,
                Vec<Quest>,
                Vec<QuestOccurrence>,
                BTreeSet<PathBuf>,
                Option<Vec<u8>>,
                BTreeSet<String>,
            ),
        >,
    >,
    needs_reload: AtomicBool,
    failed_spaces: Mutex<BTreeSet<String>>,
}

impl LoroSpaceDocDataSource {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let source = Self {
            root: data_dir.join("spaces"),
            docs: Mutex::new(BTreeMap::new()),
            needs_reload: AtomicBool::new(false),
            failed_spaces: Mutex::new(BTreeSet::new()),
        };
        {
            let mut docs = source.docs.lock().map_err(|e| e.to_string())?;
            source.read_docs(&mut docs)?;
        }
        Ok(source)
    }

    #[allow(
        clippy::type_complexity,
        reason = "The lock owns the private per-space cache"
    )]
    fn docs(
        &self,
    ) -> Result<
        MutexGuard<
            '_,
            BTreeMap<
                String,
                (
                    LoroDoc,
                    Space,
                    Vec<Quest>,
                    Vec<QuestOccurrence>,
                    BTreeSet<PathBuf>,
                    Option<Vec<u8>>,
                    BTreeSet<String>,
                ),
            >,
        >,
        String,
    > {
        let mut docs = self.docs.lock().map_err(|e| e.to_string())?;
        let mut failed = self.failed_spaces.lock().map_err(|e| e.to_string())?;
        for id in failed.iter() {
            // A failed write must be read from disk, without a cache fallback.
            docs.insert(id.clone(), self.read_space(id)?);
        }
        failed.clear();
        if self.needs_reload.load(Ordering::Acquire) {
            self.read_docs(&mut docs)?;
            self.needs_reload.store(false, Ordering::Release);
        }
        Ok(docs)
    }

    fn space_path(&self, id: &str) -> Result<PathBuf, String> {
        let mut parts = Path::new(id).components();
        if id.is_empty()
            || id.contains('\\')
            || !matches!(parts.next(), Some(Component::Normal(_)))
            || parts.next().is_some()
        {
            return Err(format!("invalid space id: {id:?}"));
        }
        let path = self.root.join(id);
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(format!("space folder is a symbolic link: {id}"));
        }
        Ok(path)
    }

    fn space_ids(&self) -> Result<BTreeSet<String>, String> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
            Err(e) => return Err(e.to_string()),
        };
        let mut ids = BTreeSet::new();
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                let Ok(id) = entry.file_name().into_string() else {
                    log::error!(
                        "cannot read space folder {:?}: space id is not UTF-8",
                        entry.path()
                    );
                    continue;
                };
                ids.insert(id);
            }
        }
        Ok(ids)
    }

    #[allow(
        clippy::type_complexity,
        reason = "The cache has no public storage type"
    )]
    fn read_docs(
        &self,
        docs: &mut BTreeMap<
            String,
            (
                LoroDoc,
                Space,
                Vec<Quest>,
                Vec<QuestOccurrence>,
                BTreeSet<PathBuf>,
                Option<Vec<u8>>,
                BTreeSet<String>,
            ),
        >,
    ) -> Result<(), String> {
        let mut next = BTreeMap::new();
        for id in self.space_ids()? {
            match self.read_space(&id) {
                Ok(entry) => {
                    next.insert(id, entry);
                }
                Err(error) => {
                    log::error!("cannot read space {id}: {error}; files are unchanged");
                    if let Some(entry) = docs.remove(&id) {
                        next.insert(id, entry);
                    }
                }
            }
        }
        *docs = next;
        Ok(())
    }

    fn read_snapshot(path: &Path) -> Result<Option<Vec<u8>>, String> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn update_names(path: &Path) -> Result<BTreeSet<PathBuf>, String> {
        let entries = match fs::read_dir(path.join("updates")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
            Err(e) => return Err(e.to_string()),
        };
        let mut names = BTreeSet::new();
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_file()
                && entry.path().extension().is_some_and(|s| s == "bin")
            {
                names.insert(entry.path());
            }
        }
        Ok(names)
    }

    #[allow(
        clippy::type_complexity,
        reason = "One complete read publishes the doc and both caches together"
    )]
    fn read_space(
        &self,
        id: &str,
    ) -> Result<
        (
            LoroDoc,
            Space,
            Vec<Quest>,
            Vec<QuestOccurrence>,
            BTreeSet<PathBuf>,
            Option<Vec<u8>>,
            BTreeSet<String>,
        ),
        String,
    > {
        let path = self.space_path(id)?;
        loop {
            let snapshot = Self::read_snapshot(&path.join("snapshot.bin"))?;
            let names = Self::update_names(&path)?;
            let mut updates = Vec::new();
            let mut retry = false;
            for name in &names {
                match fs::read(name) {
                    Ok(bytes) => updates.push(bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        retry = true;
                        break;
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
            let after = Self::read_snapshot(&path.join("snapshot.bin"))?;
            if retry || snapshot != after {
                continue;
            }
            if !path.is_dir() {
                return Err(format!("space folder is absent: {id}"));
            }
            let doc = LoroDoc::new();
            if let Some(bytes) = &snapshot {
                doc.import(bytes).map_err(|e| e.to_string())?;
            }
            doc.import_batch(&updates).map_err(|e| e.to_string())?;
            let (space, quests, occurrences, unreadable) = Self::read_cache(&doc, id, false)?;
            return Ok((doc, space, quests, occurrences, names, snapshot, unreadable));
        }
    }

    #[allow(
        clippy::type_complexity,
        reason = "Read the typed caches and unreadable quest ids together"
    )]
    fn read_cache(
        doc: &LoroDoc,
        id: &str,
        strict: bool,
    ) -> Result<(Space, Vec<Quest>, Vec<QuestOccurrence>, BTreeSet<String>), String> {
        let meta = doc.get_map("meta");
        let space = Space {
            id: id.into(),
            name: Self::text(&meta, "name")?,
            item_order: 0,
            created_at: Self::text(&meta, "created_at")?,
        };
        let mut quests = Vec::new();
        let mut errors = Vec::new();
        let mut unreadable = BTreeSet::new();
        doc.get_map("quests").for_each(|key, value| {
            match Self::map(value).and_then(|map| Self::read_quest(&map, id, key)) {
                Ok(quest) => quests.push(quest),
                Err(error) => {
                    unreadable.insert(key.to_owned());
                    errors.push(format!("cannot read quest {key}: {error}"));
                    log::error!(
                        "cannot read quest {key} in space {id}: {error}; stored data is unchanged"
                    );
                }
            }
        });
        let mut occurrences = Vec::new();
        doc.get_map("occurrences").for_each(|key, value| {
            match Self::map(value).and_then(|map| Self::read_occurrence(&map, key)) {
                Ok(day) => occurrences.push(day),
                Err(error) => {
                    if let Some((quest_id, _)) = key.rsplit_once('/').filter(|(id, _)| !id.is_empty()) {
                        unreadable.insert(quest_id.to_owned());
                    } else {
                        // The day cannot be assigned safely to one quest.
                        unreadable.extend(quests.iter().map(|quest| quest.id.clone()));
                    }
                    errors.push(format!("cannot read occurrence {key}: {error}"));
                    log::error!("cannot read occurrence {key} in space {id}: {error}; stored data is unchanged");
                }
            }
        });
        if strict && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        quests.retain(|quest| !unreadable.contains(&quest.id));
        occurrences.retain(|day| !unreadable.contains(&day.quest_id));
        Ok((space, quests, occurrences, unreadable))
    }

    fn map(value: ValueOrContainer) -> Result<LoroMap, String> {
        match value {
            ValueOrContainer::Container(Container::Map(map)) => Ok(map),
            _ => Err("expected a Loro map".into()),
        }
    }

    fn optional_text(map: &LoroMap, key: &str) -> Result<Option<String>, String> {
        match map.get(key) {
            None | Some(ValueOrContainer::Value(LoroValue::Null)) => Ok(None),
            Some(ValueOrContainer::Value(LoroValue::String(value))) => Ok(Some(value.to_string())),
            Some(ValueOrContainer::Container(Container::Text(text))) => Ok(Some(text.to_string())),
            _ => Err(format!("expected text or null: {key}")),
        }
    }

    fn text(map: &LoroMap, key: &str) -> Result<String, String> {
        Self::optional_text(map, key)?.ok_or_else(|| format!("missing text: {key}"))
    }

    fn write_optional(map: &LoroMap, key: &str, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(value) => map.insert(key, value),
            None => map.insert(key, LoroValue::Null),
        }
        .map_err(|e| e.to_string())
    }

    fn write_description(map: &LoroMap, value: Option<&str>) -> Result<(), String> {
        match value {
            None => map
                .insert("description", LoroValue::Null)
                .map_err(|e| e.to_string()),
            Some(value) => {
                let text = match map.get("description") {
                    Some(ValueOrContainer::Container(Container::Text(text))) => text,
                    None | Some(ValueOrContainer::Value(LoroValue::Null)) => map
                        .insert_container("description", LoroText::new())
                        .map_err(|e| e.to_string())?,
                    _ => return Err("expected a description text child".into()),
                };
                text.update(value, Default::default())
                    .map_err(|e| e.to_string())
            }
        }
    }

    fn read_quest(map: &LoroMap, space: &str, id: &str) -> Result<Quest, String> {
        let description = Self::optional_text(map, "description")?;
        let deleted_at = Self::optional_text(map, "deleted_at")?;
        let moved_to = Self::optional_text(map, "moved_to")?;
        if moved_to
            .as_ref()
            .is_some_and(|target| target.is_empty() || target == id)
            || (moved_to.is_some() && deleted_at.is_none())
        {
            return Err("invalid moved quest deletion record".into());
        }
        Ok(Quest {
            id: id.into(),
            space_id: space.into(),
            title: Self::text(map, "title")?,
            is_checklist: !crate::models::checklist::parse(
                description.as_deref().unwrap_or_default(),
            )
            .is_empty(),
            description,
            status: Self::text(map, "status")?,
            energy: parse_energy_name(&Self::text(map, "energy")?).ok_or("invalid quest energy")?,
            priority: parse_priority_name(&Self::text(map, "priority")?)
                .ok_or("invalid quest priority")?,
            due: Self::optional_text(map, "due")?,
            due_time: Self::optional_text(map, "due_time")?,
            repeat_rule: Self::optional_text(map, "repeat_rule")?,
            completed_at: Self::optional_text(map, "completed_at")?,
            order_rank: Self::text(map, "order_rank")?,
            focus_enter_count: 0,
            created_at: Self::text(map, "created_at")?,
            updated_at: Self::text(map, "updated_at")?,
            deleted_at,
            moved_to,
        })
    }

    fn write_quest(map: &LoroMap, quest: &Quest) -> Result<(), String> {
        for (key, value) in [
            ("title", quest.title.as_str()),
            ("status", quest.status.as_str()),
            ("energy", energy_name(quest.energy)),
            ("priority", priority_name(quest.priority)),
            ("order_rank", quest.order_rank.as_str()),
            ("created_at", quest.created_at.as_str()),
            ("updated_at", quest.updated_at.as_str()),
        ] {
            map.insert(key, value).map_err(|e| e.to_string())?;
        }
        for (key, value) in [
            ("due", quest.due.as_deref()),
            ("due_time", quest.due_time.as_deref()),
            ("repeat_rule", quest.repeat_rule.as_deref()),
            ("completed_at", quest.completed_at.as_deref()),
            ("deleted_at", quest.deleted_at.as_deref()),
            ("moved_to", quest.moved_to.as_deref()),
        ] {
            Self::write_optional(map, key, value)?;
        }
        Self::write_description(map, quest.description.as_deref())
    }

    fn read_occurrence(map: &LoroMap, key: &str) -> Result<QuestOccurrence, String> {
        let (quest_id, period_key) = key
            .rsplit_once('/')
            .filter(|(quest_id, period_key)| !quest_id.is_empty() && !period_key.is_empty())
            .ok_or("invalid occurrence key")?;
        Ok(QuestOccurrence {
            quest_id: quest_id.into(),
            period_key: period_key.into(),
            status: Self::optional_text(map, "status")?,
            closed_at: Self::optional_text(map, "closed_at")?,
            title: Self::optional_text(map, "title")?,
            description: Self::optional_text(map, "description")?,
            energy: Self::optional_text(map, "energy")?
                .map(|s| parse_energy_name(&s).ok_or("invalid occurrence energy"))
                .transpose()?,
            priority: Self::optional_text(map, "priority")?
                .map(|s| parse_priority_name(&s).ok_or("invalid occurrence priority"))
                .transpose()?,
            due_time: Self::optional_text(map, "due_time")?,
            created_at: Self::text(map, "created_at")?,
            updated_at: Self::text(map, "updated_at")?,
        })
    }

    fn write_occurrence(map: &LoroMap, day: &QuestOccurrence) -> Result<(), String> {
        for (key, value) in [
            ("status", day.status.as_deref()),
            ("closed_at", day.closed_at.as_deref()),
            ("title", day.title.as_deref()),
            ("energy", day.energy.map(energy_name)),
            ("priority", day.priority.map(priority_name)),
            ("due_time", day.due_time.as_deref()),
        ] {
            Self::write_optional(map, key, value)?;
        }
        Self::write_description(map, day.description.as_deref())?;
        map.insert("created_at", day.created_at.as_str())
            .map_err(|e| e.to_string())?;
        map.insert("updated_at", day.updated_at.as_str())
            .map_err(|e| e.to_string())
    }

    fn write_file(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
        let parent = path.parent().ok_or("missing file parent")?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        if replace {
            file.persist(path)
        } else {
            file.persist_noclobber(path)
        }
        .map_err(|e| e.to_string())?;
        Self::sync_directory(parent)
    }

    fn sync_directory(path: &Path) -> Result<(), String> {
        #[cfg(unix)]
        File::open(path)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }

    fn write_update(&self, id: &str, doc: &LoroDoc, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = self.space_path(id)?;
        fs::create_dir_all(path.join("updates")).map_err(|e| e.to_string())?;
        Self::sync_directory(&path)?;
        Self::sync_directory(&self.root)?;
        if let Some(parent) = self.root.parent() {
            Self::sync_directory(parent)?;
        }
        let prefix = format!("{}-", doc.peer_id());
        let n = Self::update_names(&path)?
            .iter()
            .filter_map(|p| {
                p.file_stem()?
                    .to_str()?
                    .strip_prefix(&prefix)?
                    .parse::<u64>()
                    .ok()
            })
            .max()
            .unwrap_or(0)
            + 1;
        let target = path.join("updates").join(format!("{prefix}{n}.bin"));
        Self::write_file(&target, bytes, false)?;
        Ok(target)
    }

    fn update_doc(
        &self,
        id: &str,
        quest_id: Option<&str>,
        work: impl FnOnce(&LoroDoc) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut docs = self.docs()?;
        if let Some(quest_id) = quest_id {
            if docs.values().any(|entry| entry.6.contains(quest_id)) {
                return Err(format!("cannot write unreadable quest: {quest_id}"));
            }
        }
        let entry = docs
            .get_mut(id)
            .ok_or_else(|| format!("space not found: {id}"))?;
        let result = (|| {
            let before = entry.0.oplog_vv();
            work(&entry.0)?;
            // Different messages keep saved edits separate, including after import.
            // A merge interval alone does not prevent imported changes from merging.
            entry
                .0
                .set_next_commit_message(&uuid::Uuid::new_v4().to_string());
            entry.0.commit();
            if before != entry.0.oplog_vv() {
                let bytes = entry
                    .0
                    .export(ExportMode::updates(&before))
                    .map_err(|e| e.to_string())?;
                let name = self.write_update(id, &entry.0, &bytes)?;
                entry.4.insert(name);
            }
            let (space, quests, days, unreadable) = Self::read_cache(&entry.0, id, false)?;
            entry.1 = space;
            entry.2 = quests;
            entry.3 = days;
            entry.6 = unreadable;
            Ok(())
        })();
        if result.is_err() {
            docs.remove(id);
            self.failed_spaces
                .lock()
                .map_err(|e| e.to_string())?
                .insert(id.into());
            self.needs_reload.store(true, Ordering::Release);
        }
        result
    }

    #[allow(
        clippy::type_complexity,
        reason = "Snapshot publication uses the private per-space cache"
    )]
    fn write_snapshot(
        &self,
        space_id: &str,
        entry: &mut (
            LoroDoc,
            Space,
            Vec<Quest>,
            Vec<QuestOccurrence>,
            BTreeSet<PathBuf>,
            Option<Vec<u8>>,
            BTreeSet<String>,
        ),
    ) -> Result<(), String> {
        let path = self.space_path(space_id)?;
        let bytes = entry
            .0
            .export(ExportMode::Snapshot)
            .map_err(|e| e.to_string())?;
        // A pending-export error is not an empty pending queue.
        let has_pending = entry
            .0
            .export_pending_updates()
            .map_err(|e| e.to_string())?
            .is_some();
        Self::write_file(&path.join("snapshot.bin"), &bytes, true)?;
        entry.5 = Some(bytes);
        if !has_pending {
            for name in &entry.4 {
                match fs::remove_file(name) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
            if path.join("updates").exists() {
                Self::sync_directory(&path.join("updates"))?;
            }
            entry.4.clear();
        }
        Ok(())
    }

    fn selected_quest<'a>(quests: impl Iterator<Item = &'a Quest>, id: &str) -> Option<&'a Quest> {
        quests.filter(|q| q.id == id).min_by(|a, b| {
            (
                a.moved_to.is_none(),
                a.deleted_at.is_some(),
                a.space_id.as_bytes(),
            )
                .cmp(&(
                    b.moved_to.is_none(),
                    b.deleted_at.is_some(),
                    b.space_id.as_bytes(),
                ))
        })
    }

    fn field_value(quest: &Quest, field: &str) -> Result<Option<String>, String> {
        Ok(match field {
            "title" => Some(quest.title.clone()),
            "description" => quest.description.clone(),
            "status" => Some(quest.status.clone()),
            "energy" => Some(energy_name(quest.energy).into()),
            "priority" => Some(priority_name(quest.priority).into()),
            "due" => quest.due.clone(),
            "due_time" => quest.due_time.clone(),
            "repeat_rule" => quest.repeat_rule.clone(),
            "completed_at" => quest.completed_at.clone(),
            "deleted_at" => quest.deleted_at.clone(),
            "order_rank" => Some(quest.order_rank.clone()),
            "created_at" => Some(quest.created_at.clone()),
            "updated_at" => Some(quest.updated_at.clone()),
            _ => return Err(format!("unknown quest field: {field}")),
        })
    }
}

impl SpaceDocDataSource for LoroSpaceDocDataSource {
    fn list_spaces(&self) -> Result<Vec<Space>, String> {
        Ok(self.docs()?.values().map(|e| e.1.clone()).collect())
    }

    fn list_quests(&self, space_id: &str) -> Result<Vec<Quest>, String> {
        let docs = self.docs()?;
        let unreadable: BTreeSet<_> = docs
            .values()
            .flat_map(|entry| entry.6.iter().cloned())
            .collect();
        Ok(docs
            .get(space_id)
            .ok_or_else(|| format!("space not found: {space_id}"))?
            .2
            .iter()
            .filter(|quest| !unreadable.contains(&quest.id))
            .cloned()
            .collect())
    }

    fn list_occurrences(&self, space_id: &str) -> Result<Vec<QuestOccurrence>, String> {
        let docs = self.docs()?;
        let unreadable: BTreeSet<_> = docs
            .values()
            .flat_map(|entry| entry.6.iter().cloned())
            .collect();
        Ok(docs
            .get(space_id)
            .ok_or_else(|| format!("space not found: {space_id}"))?
            .3
            .iter()
            .filter(|day| !unreadable.contains(&day.quest_id))
            .cloned()
            .collect())
    }

    fn get_quest(&self, id: &str) -> Result<Option<Quest>, String> {
        let docs = self.docs()?;
        if docs.values().any(|entry| entry.6.contains(id)) {
            return Err(format!("cannot read unreadable quest: {id}"));
        }
        Ok(Self::selected_quest(docs.values().flat_map(|e| e.2.iter()), id).cloned())
    }

    fn create_space(&self, space: &Space) -> Result<(), String> {
        let mut docs = self.docs()?;
        let path = self.space_path(&space.id)?;
        if docs.contains_key(&space.id) || path.exists() {
            return Err(format!("space already exists: {}", space.id));
        }
        let result = (|| {
            let doc = LoroDoc::new();
            doc.get_map("meta")
                .insert("name", space.name.as_str())
                .map_err(|e| e.to_string())?;
            doc.get_map("meta")
                .insert("created_at", space.created_at.as_str())
                .map_err(|e| e.to_string())?;
            doc.commit();
            let bytes = doc
                .export(ExportMode::Snapshot)
                .map_err(|e| e.to_string())?;
            fs::create_dir_all(path.join("updates")).map_err(|e| e.to_string())?;
            Self::sync_directory(&path)?;
            Self::sync_directory(&self.root)?;
            if let Some(parent) = self.root.parent() {
                Self::sync_directory(parent)?;
            }
            Self::write_file(&path.join("snapshot.bin"), &bytes, true)?;
            docs.insert(
                space.id.clone(),
                (
                    doc,
                    space.clone(),
                    Vec::new(),
                    Vec::new(),
                    BTreeSet::new(),
                    Some(bytes),
                    BTreeSet::new(),
                ),
            );
            Ok(())
        })();
        if result.is_err() {
            self.needs_reload.store(true, Ordering::Release);
        }
        result
    }

    fn update_space(&self, space: &Space) -> Result<(), String> {
        self.update_doc(&space.id, None, |doc| {
            doc.get_map("meta")
                .insert("name", space.name.as_str())
                .map_err(|e| e.to_string())?;
            doc.get_map("meta")
                .insert("created_at", space.created_at.as_str())
                .map_err(|e| e.to_string())
        })
    }

    fn delete_space(&self, space_id: &str) -> Result<(), String> {
        let mut docs = self.docs()?;
        if let Some(entry) = docs.get(space_id) {
            Self::read_cache(&entry.0, space_id, true)?;
        }
        let path = self.space_path(space_id)?;
        if path.exists() && !docs.contains_key(space_id) {
            return Err(format!("cannot delete unreadable space: {space_id}"));
        }
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                self.needs_reload.store(true, Ordering::Release);
                return Err(e.to_string());
            }
        }
        if self.root.exists() {
            if let Err(error) = Self::sync_directory(&self.root) {
                self.needs_reload.store(true, Ordering::Release);
                return Err(error);
            }
        }
        docs.remove(space_id);
        Ok(())
    }

    fn write_quest(&self, space_id: &str, quest: &Quest) -> Result<(), String> {
        if quest.space_id != space_id {
            return Err("quest space id does not match".into());
        }
        self.update_doc(space_id, Some(&quest.id), |doc| {
            Self::write_quest(
                &doc.get_map("quests")
                    .ensure_mergeable_map(&quest.id)
                    .map_err(|e| e.to_string())?,
                quest,
            )
        })
    }

    fn delete_quest(&self, space_id: &str, quest_id: &str) -> Result<(), String> {
        self.update_doc(space_id, Some(quest_id), |doc| {
            doc.get_map("quests")
                .delete(quest_id)
                .map_err(|e| e.to_string())?;
            let marks = doc.get_map("occurrences");
            let prefix = format!("{quest_id}/");
            let mut keys = Vec::new();
            marks.for_each(|key, _| {
                if key.starts_with(&prefix) {
                    keys.push(key.to_owned());
                }
            });
            for key in keys {
                marks.delete(&key).map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    fn write_occurrence(&self, space_id: &str, occurrence: &QuestOccurrence) -> Result<(), String> {
        self.update_doc(space_id, Some(&occurrence.quest_id), |doc| {
            if doc.get_map("quests").get(&occurrence.quest_id).is_none() {
                return Err("occurrence quest not found".into());
            }
            Self::write_occurrence(
                &doc.get_map("occurrences")
                    .ensure_mergeable_map(&format!(
                        "{}/{}",
                        occurrence.quest_id, occurrence.period_key
                    ))
                    .map_err(|e| e.to_string())?,
                occurrence,
            )
        })
    }

    fn delete_occurrence(
        &self,
        space_id: &str,
        quest_id: &str,
        period_key: &str,
    ) -> Result<(), String> {
        self.update_doc(space_id, Some(quest_id), |doc| {
            doc.get_map("occurrences")
                .delete(&format!("{quest_id}/{period_key}"))
                .map_err(|e| e.to_string())
        })
    }

    fn version_vector(&self, space_id: &str) -> Result<Vec<u8>, String> {
        Ok(self
            .docs()?
            .get(space_id)
            .ok_or("space not found")?
            .0
            .oplog_vv()
            .encode())
    }

    fn compare_version_vector(&self, space_id: &str, peer: &[u8]) -> Result<bool, String> {
        let peer = VersionVector::decode(peer).map_err(|e| e.to_string())?;
        Ok(self
            .docs()?
            .get(space_id)
            .ok_or("space not found")?
            .0
            .oplog_vv()
            == peer)
    }

    fn export_updates(&self, space_id: &str, peer: &[u8]) -> Result<Vec<u8>, String> {
        let peer = VersionVector::decode(peer).map_err(|e| e.to_string())?;
        let docs = self.docs()?;
        let doc = &docs.get(space_id).ok_or("space not found")?.0;
        if peer.includes_vv(&doc.oplog_vv()) {
            return Ok(Vec::new());
        }
        doc.export(ExportMode::updates(&peer))
            .map_err(|e| e.to_string())
    }

    fn import_updates(&self, space_id: &str, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        let mut docs = self.docs()?;
        let entry = docs.get_mut(space_id).ok_or("space not found")?;
        let result = (|| {
            let before = entry.0.oplog_vv();
            let state = entry.0.state_vv();
            let pending = entry
                .0
                .export_pending_updates()
                .map_err(|e| e.to_string())?;
            entry.0.import(bytes).map_err(|e| e.to_string())?;
            let next_pending = entry
                .0
                .export_pending_updates()
                .map_err(|e| e.to_string())?;
            let state_changed = state != entry.0.state_vv();
            if before == entry.0.oplog_vv() && !state_changed && pending == next_pending {
                return Ok(());
            }
            let name = self.write_update(space_id, &entry.0, bytes)?;
            entry.4.insert(name);
            if state_changed {
                let (space, quests, days, unreadable) =
                    Self::read_cache(&entry.0, space_id, false)?;
                entry.1 = space;
                entry.2 = quests;
                entry.3 = days;
                entry.6 = unreadable;
            }
            Ok(())
        })();
        if result.is_err() {
            docs.remove(space_id);
            self.failed_spaces
                .lock()
                .map_err(|e| e.to_string())?
                .insert(space_id.into());
            self.needs_reload.store(true, Ordering::Release);
        }
        result
    }

    fn export_snapshot(&self, space_id: &str) -> Result<Vec<u8>, String> {
        let docs = self.docs()?;
        let doc = &docs.get(space_id).ok_or("space not found")?.0;
        Self::read_cache(doc, space_id, true)?;
        if doc
            .export_pending_updates()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err("space has pending dependency updates; backup is incomplete".into());
        }
        doc.export(ExportMode::Snapshot).map_err(|e| e.to_string())
    }

    fn import_snapshot(
        &self,
        space_id: &str,
        bytes: &[u8],
    ) -> Result<(Space, Vec<Quest>, Vec<QuestOccurrence>), String> {
        self.space_path(space_id)?;
        let doc = LoroDoc::new();
        doc.import(bytes).map_err(|e| e.to_string())?;
        if doc
            .export_pending_updates()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err("archive snapshot is incomplete".into());
        }
        Self::read_cache(&doc, space_id, true)
            .map(|(space, quests, occurrences, _)| (space, quests, occurrences))
    }

    fn compare_update_files(&self) -> Result<Vec<String>, String> {
        let mut docs = self.docs()?;
        let ids = self.space_ids()?;
        let removed: Vec<_> = docs
            .keys()
            .filter(|id| !ids.contains(*id))
            .cloned()
            .collect();
        let mut changed = removed.clone();
        let mut next_docs = Vec::new();
        for id in ids {
            let result = (|| -> Result<_, String> {
                let path = self.space_path(&id)?;
                let names = Self::update_names(&path)?;
                let snapshot = Self::read_snapshot(&path.join("snapshot.bin"))?;
                if docs.get(&id).is_some_and(|entry| {
                    entry.4 == names && entry.5 == snapshot && names.len() < 500
                }) {
                    return Ok(None);
                }
                let mut next = self.read_space(&id)?;
                let is_changed = docs
                    .get(&id)
                    .is_none_or(|old| old.0.oplog_vv() != next.0.oplog_vv() || old.1 != next.1);
                // Only the app calls this comparison. The CLI never compacts.
                if next.4.len() >= 500 {
                    self.write_snapshot(&id, &mut next)?;
                }
                Ok(Some((next, is_changed)))
            })();
            match result {
                Ok(Some((next, is_changed))) => {
                    next_docs.push((id.clone(), next));
                    if is_changed {
                        changed.push(id);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    log::error!("cannot read space {id}: {error}; keep its last complete cache");
                }
            }
        }
        // Publish healthy changes without removing a cache whose read failed.
        for id in removed {
            docs.remove(&id);
        }
        for (id, next) in next_docs {
            docs.insert(id, next);
        }
        changed.sort();
        changed.dedup();
        Ok(changed)
    }

    fn export_snapshot_file(&self, space_id: &str) -> Result<(), String> {
        let mut docs = self.docs()?;
        // Only compact the files imported by this cache. Importing new files
        // here would consume changes without returning their ids to the caller.
        let entry = docs.get_mut(space_id).ok_or("space not found")?;
        let result = self.write_snapshot(space_id, entry);
        if result.is_err() {
            self.needs_reload.store(true, Ordering::Release);
        }
        result
    }

    fn list_history(&self, quest_id: &str, field: &str) -> Result<Vec<Quest>, String> {
        let docs = self.docs()?;
        if docs.values().any(|entry| entry.6.contains(quest_id)) {
            return Err(format!("cannot read unreadable quest: {quest_id}"));
        }
        let Some(selected) = Self::selected_quest(docs.values().flat_map(|e| e.2.iter()), quest_id)
        else {
            return Ok(Vec::new());
        };
        let current = Self::field_value(selected, field)?;
        let doc = &docs.get(&selected.space_id).ok_or("space not found")?.0;
        // A new document has its own state. A LoroDoc clone shares live state.
        let history = LoroDoc::new();
        history
            .import(
                &doc.export(ExportMode::Snapshot)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        let mut points = Vec::new();
        for (&peer, &end) in doc.oplog_vv().iter() {
            let mut counter = 0;
            while counter < end {
                let change = doc
                    .try_get_change(ID::new(peer, counter))
                    .map_err(|e| e.to_string())?
                    .ok_or("space history change is missing")?;
                // Only complete changes contain saved field values. Text operations
                // inside a change can contain partial inserts and deletes.
                counter = change.id.counter + change.len as i32;
                points.push((
                    change.lamport + change.len as u32 - 1,
                    ID::new(peer, counter - 1),
                ));
            }
        }
        points.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.peer.cmp(&a.1.peer))
                .then_with(|| b.1.counter.cmp(&a.1.counter))
        });
        let mut seen = BTreeSet::from([current]);
        let mut values = Vec::new();
        for (_, id) in points {
            // A branch frontier exposes concurrent values that lost at the tip.
            history
                .checkout(&Frontiers::from_id(id))
                .map_err(|e| e.to_string())?;
            let Some(value) = history.get_map("quests").get(quest_id) else {
                continue;
            };
            let map = Self::map(value)?;
            // A frontier inside the first field writes may not hold a full quest.
            let Ok(quest) = Self::read_quest(&map, &selected.space_id, quest_id) else {
                continue;
            };
            if seen.insert(Self::field_value(&quest, field)?) {
                values.push(quest);
            }
            if values.len() == 10 {
                break;
            }
        }
        Ok(values)
    }
}
