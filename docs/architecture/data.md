# Data

The storage and data ownership rules for the Loro implementation. Repository
composition and SQLite access are in [`db.md`](../db.md). Model and storage
conversion rules are in [`code-design.md`](code-design.md#objects-own-their-state-and-their-behavior).
These rules describe the implementation contract, not completed runtime checks.

## Local-first boundary

Fini is local-first. The main app stores and processes data on the device.
The main app has no cloud database or cloud backend. Device-to-device sync
preserves local data ownership.

## Data ownership

1. Loro is the source of truth for spaces and quests. All other data belongs to the device and is not shared: reminders, snoozes, focus history, settings, pairs, channels, mappings. It leaves the device only through a backup export and import.
2. An operation that changes both writes Loro first (commit, then the update file), then the device rows in one SQLite transaction, in the same repository operation.
3. A device row whose quest is not in the loaded Loro cache stays. It is not shown or scheduled. A read does not delete device rows: another process can have written a newer quest that this cache has not loaded. Explicit deletion and purge own cleanup. There is no scan or repair job. (Pat Helland, "Life beyond Distributed Transactions", CIDR 2007: alternate indices out of step; ElectricSQL compensations.)

A soft-deleted quest is still stored. Keep its reminders, focus history and day
marks until purge. Cancel notifications and snoozes when the selected identity
is deleted or absent. A surviving selected live copy remains eligible for its
reminders. Keep device rows while any stored copy of that quest id remains in
any space, including a deleted copy.
Unavailable document data is not proof that a quest was deleted. Keep local
rows when a read cannot find the quest; cancel its notifications without
deleting those rows. There is no outbox or cross-store transaction.

## Per-document storage

```text
<data dir>/
  fini.db                         device data and local space membership/order
  spaces/
    <space-id>/
      snapshot.bin                full Loro snapshot, with history
      updates/
        <peer-id>-<n>.bin          durable updates
```

The data directory is the parent of the resolved database path, including a
`FINI_DB_PATH` override. Independent databases need separate parent directories.
Each document instance keeps Loro's new random peer id at each app or CLI start.
No stored peer id or writer file lock is required.

`LoroSpaceDocDataSource` owns the loaded documents, files and per-space model
cache. It keeps all space documents loaded while the app runs. Each document
holds `quests`, `occurrences` and `meta` maps. Quest and day maps are mergeable;
`description` is a child `LoroText`. The cache is rebuilt after commit or import.

Publish update files through a temporary file, disk flush and atomic rename.
Return success only after durable storage. On failure, reload durable state
before the next operation. Only the app writes full snapshots. Keep update
bytes with pending dependencies; a snapshot does not contain those operations.
The CLI writes updates but does not sync. The app compares update filenames
every second and sends imported changes through the same domain-event path.

## Spaces

`SpaceRepository` combines shared space metadata from Loro with local SQLite
membership and `item_order`. A space name and `created_at` belong to its space
doc. Membership and display order belong to this device. Space lists include
only local rows with a loaded document; reads keep rows whose document is absent.

Built-in space ids are `1`, `2` and `3`. They can be renamed but cannot be
deleted. A new custom space gets a UUID. A peer or backup can create a space
with its existing id. Sync and backup mapping use ids, not display names.
Settings owns the space-management UI. Pair mappings are described in
[`communication.md`](communication.md).

## Moves, copies, and local space deletion

A move to another space creates a new quest id in the destination. Copy its
day marks with the new id, and remap the moving device's reminders and Focus
history. Keep the source id as a deletion record for sync, with a reference
to the destination id. Hide this moved-away source from Recently deleted;
it is not a separate quest that the user can restore. Cancel old scheduled
notifications and schedule the destination's eligible reminders.

For other copies, select one copy per quest id before applying any read filter. Prefer a live
copy; among copies with the same live/deleted state, choose the bytewise-smallest
`space_id`. Read day marks and field history from that copy. Keep other values;
selection is not a repair write or a cross-space transaction.

A space delete removes its document and quests on this device only. It stops
local mappings and removes local membership. Other devices keep their copies.
Quests do not move to Personal. An absent space folder is not enough for a
read to remove its local row or mappings. Explicit space deletion owns
these writes. Other I/O errors remain errors.

## Backups

[`backup.service.rs`](../../src-tauri/src/services/backup.service.rs) owns
portable backup export, archive validation, conflict comparison and import.
A backup is a local ZIP file, not a clone of the live database.

### Archive contents

Current exports use `fini-backup` format 4:

```text
backup.zip
  manifest.json
  fini-backup.sqlite
  spaces/
    <selected-space-id>/
      snapshot.bin
```

Each selected space has one full Loro snapshot, with history. It includes
stored quests, soft-deleted quests, moved-away deletion records and occurrence
marks. Export fails if a document has unreadable records or pending dependency
updates that its snapshot would omit.

The backup SQLite database holds the selected space rows, reminders, focus
history and notification snoozes. Reminder and focus rows belong to quest ids
in the selected snapshots. Snoozes belong to those reminders. Export clears
`scheduled_notification_id`; operating-system notification ids are not portable.
These rows remain device data after import; SpaceSync does not share them.
Settings, device identity, pairs, channels and space-sync mappings are excluded.

The manifest records the format, app version, export time, domains, space ids
and names, and counts. Format 4 counts are raw snapshot record counts: spaces,
quests and occurrence marks. They include deletion records and repeated quest
ids across space documents. They are not counts of quests shown in the UI.
Inspection and archive validation use these same raw counts.

Import also accepts format 3 archives with only `manifest.json` and
`fini-backup.sqlite`. It reads their historical quest and occurrence tables
from an extracted copy, separately from live database migrations.
Other format versions are rejected. Validation rejects unsafe or duplicate ZIP
entries, missing or undeclared files, invalid snapshots, and mismatched manifest
counts or spaces. It also checks that local rows refer to archived quests and
that snoozes refer to archived reminders. Archive inspection uses isolated
documents; it does not open the live database.

### Import and write boundaries

Import first validates the archive and compares it with local data. Built-in
spaces and existing custom ids map to the same ids. For each missing custom
space, the caller chooses `create_new` or `use_existing`. `create_new` keeps the
backup id; `use_existing` assigns incoming quests to an existing local space.
This is backup import mapping, not an operation that combines local spaces.

Quest and occurrence conflicts each require a `local` or `backup` choice.
Import selects one archived record per quest id. A moved-away deletion record
has priority; otherwise it prefers a live copy, then the bytewise-smallest
`space_id`. It imports occurrence marks only from that selected record's space.
Import keeps moved-away deletion records and rejects an attempt to restore a
moved quest id from an older backup.

Import writes values as new document edits through repositories; it does not
replace live documents with archived snapshots. New spaces and document edits
become durable before the final transaction for reminders, focus history and
snoozes. Only that final device-data write is one SQLite transaction. There is
no archive-wide transaction or rollback across Loro and SQLite. A later failure
can leave earlier durable writes in place.

Local backup rows are written only for quest ids accepted from the backup.
Focus space references follow the import mapping. Existing local notification
ids stay local. The import result counts all incoming spaces, not only newly
created spaces. Its quest and occurrence counts exclude moved-away deletion
records and their marks, and reflect import choices rather than raw archive
counts. An occurrence choice is separate from its quest choice.

The CLI exports explicit `--space-id` selections or `--all-spaces`. CLI import
creates missing custom spaces with their backup ids. It fails on conflicts
unless `--force` selects backup values. The Settings flow uses native document
pickers, space mapping and item conflict choices.

## Cutover

The data migration imports the old synced SQLite rows into space documents.
Keep the old tables unchanged and unused for one release. Drop them in a
separate next-release change. Old backups use their own historical SQLite reader;
a downgrade after cutover is not supported.
