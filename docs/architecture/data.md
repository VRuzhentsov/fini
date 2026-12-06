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
3. A device row whose quest is not in Loro (for example after a stop between the two writes) stays. It is never shown or scheduled: device data is read only through a quest that exists in Loro. The code that next reads the device data of that quest and finds no quest deletes the row. There is no scan and no repair job. (Pat Helland, "Life beyond Distributed Transactions", CIDR 2007: alternate indices out of step; ElectricSQL compensations.)

A soft-deleted quest is still stored. Keep its reminders, focus history and day
marks until purge. Cancel notifications and snoozes when the selected identity
is deleted or absent. A surviving selected live copy remains eligible for its
reminders. Keep device rows while any stored copy of that quest id remains in
any space, including a deleted copy.
The existing reads remove orphan rows; `reconciler::run` gets no new job.
There is no outbox or cross-store transaction.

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

## Copies and local space deletion

Select one copy per quest id before applying any read filter. Prefer a live
copy; among copies with the same live/deleted state, choose the bytewise-smallest
`space_id`. Read day marks and field history from that copy. Keep other values;
selection is not a repair write or a cross-space transaction.

A space delete removes its document and quests on this device only. It stops
local mappings and removes local membership. Other devices keep their copies.
Quests do not move to Personal. A retained local row with an absent space folder
finishes mapping and row removal on the next space read. Other I/O errors remain
errors. Quest-owned rows use the lazy cleanup above.

## Cutover

The data migration imports the old synced SQLite rows into space documents.
Keep the old tables unchanged and unused for one release. Drop them in a
separate next-release change. Old backups use their own historical SQLite reader;
a downgrade after cutover is not supported.
