-- The repositories now own links to quests and spaces in Loro.
-- These temporary tables are renamed in this transaction; none remain.
CREATE TABLE reminders__new (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    quest_id TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('relative', 'absolute')),
    mm_offset INTEGER,
    due_at_utc TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    scheduled_notification_id TEXT
);
INSERT INTO reminders__new SELECT id, quest_id, type, mm_offset, due_at_utc, created_at, scheduled_notification_id FROM reminders;
DROP TABLE reminders;
ALTER TABLE reminders__new RENAME TO reminders;
CREATE INDEX idx_reminders_quest_id ON reminders(quest_id);
CREATE INDEX idx_reminders_due_at_utc ON reminders(due_at_utc);

CREATE TABLE focus_history__new (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    quest_id TEXT NOT NULL,
    space_id TEXT NOT NULL,
    trigger TEXT NOT NULL CHECK (trigger IN ('manual', 'reminder', 'restore', 'system')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
INSERT INTO focus_history__new SELECT id, quest_id, space_id, trigger, created_at FROM focus_history;
DROP TABLE focus_history;
ALTER TABLE focus_history__new RENAME TO focus_history;
CREATE INDEX idx_focus_history_created_at ON focus_history(created_at DESC, quest_id);

CREATE TABLE pair_space_mappings__new (
    peer_device_id TEXT NOT NULL REFERENCES paired_devices(peer_device_id) ON DELETE CASCADE,
    space_id TEXT NOT NULL,
    enabled_at TEXT NOT NULL,
    last_synced_at TEXT,
    end_of_sync_at TEXT,
    PRIMARY KEY (peer_device_id, space_id)
);
INSERT INTO pair_space_mappings__new SELECT peer_device_id, space_id, enabled_at, last_synced_at, end_of_sync_at FROM pair_space_mappings;
DROP TABLE pair_space_mappings;
ALTER TABLE pair_space_mappings__new RENAME TO pair_space_mappings;
