-- Version 32 DDL from a disposable database upgraded through the normal runner.
-- Keep the retained historical tables until their separate removal migration.
CREATE TABLE channel_kinds (
    code TEXT PRIMARY KEY NOT NULL
);

CREATE TABLE channels (
    device_id     TEXT NOT NULL REFERENCES paired_devices(peer_device_id) ON DELETE CASCADE,
    channel_kind  TEXT NOT NULL REFERENCES channel_kinds(code),
    enabled       BOOLEAN NOT NULL DEFAULT 0,
    is_primary    BOOLEAN NOT NULL DEFAULT 0,
    address       TEXT,
    configured_at TEXT NOT NULL,
    PRIMARY KEY (device_id, channel_kind)
);

CREATE TABLE checklist_activity (
    id               TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    quest_id         TEXT NOT NULL,
    kind             TEXT NOT NULL,
    detail           TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    origin_device_id TEXT
);

CREATE TABLE "focus_history" (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    quest_id TEXT NOT NULL,
    space_id TEXT NOT NULL,
    trigger TEXT NOT NULL CHECK (trigger IN ('manual', 'reminder', 'restore', 'system')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE notification_snoozes (
    reminder_id TEXT PRIMARY KEY NOT NULL,
    fire_at_utc TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE TABLE "pair_space_mappings" (
    peer_device_id TEXT NOT NULL REFERENCES paired_devices(peer_device_id) ON DELETE CASCADE,
    space_id TEXT NOT NULL,
    enabled_at TEXT NOT NULL,
    last_synced_at TEXT,
    end_of_sync_at TEXT,
    PRIMARY KEY (peer_device_id, space_id)
);

CREATE TABLE paired_devices (
    peer_device_id TEXT PRIMARY KEY NOT NULL,
    display_name   TEXT NOT NULL,
    paired_at      TEXT NOT NULL,
    last_seen_at   TEXT,
    pair_state     TEXT NOT NULL DEFAULT 'paired'
, endpoint_id TEXT);

CREATE TABLE peer_control_outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
    peer_device_id TEXT NOT NULL REFERENCES paired_devices(peer_device_id) ON DELETE CASCADE,
    frame_type TEXT NOT NULL,
    subject TEXT NOT NULL,
    frame TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE quest_occurrences (
    quest_id       TEXT NOT NULL REFERENCES quests(id) ON DELETE CASCADE,
    period_key     TEXT NOT NULL,
    status         TEXT CHECK (status IN ('completed', 'abandoned')),
    closed_at      TEXT,
    title          TEXT,
    description    TEXT,
    energy         INTEGER CHECK (energy IN (1, 2, 3)),
    priority       INTEGER CHECK (priority IN (1, 2, 3)),
    due_time       TEXT,
    checklist_base TEXT,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (quest_id, period_key)
);

CREATE TABLE "quests" (
    id                TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    space_id          TEXT NOT NULL DEFAULT '1' REFERENCES spaces(id) ON DELETE SET DEFAULT,
    title             TEXT NOT NULL DEFAULT '',
    description       TEXT,
    status            TEXT NOT NULL DEFAULT 'active',
    due               TEXT,
    due_time          TEXT,
    repeat_rule       TEXT,
    completed_at      TEXT,
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    focus_enter_count INTEGER NOT NULL DEFAULT 0,
    is_checklist      BOOLEAN NOT NULL DEFAULT 0,
    checklist_base    TEXT,
    energy            INTEGER NOT NULL DEFAULT 2 CHECK (energy IN (1, 2, 3)),
    priority          INTEGER NOT NULL DEFAULT 2 CHECK (priority IN (1, 2, 3))
, order_rank TEXT NOT NULL DEFAULT 'a0');

CREATE TABLE "reminders" (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)),2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))),
    quest_id TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('relative', 'absolute')),
    mm_offset INTEGER,
    due_at_utc TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    scheduled_notification_id TEXT
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

CREATE TABLE "spaces" (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (
        lower(hex(randomblob(4))) || '-' ||
        lower(hex(randomblob(2))) || '-' ||
        '4' || substr(lower(hex(randomblob(2))), 2) || '-' ||
        substr('89ab', abs(random()) % 4 + 1, 1) || substr(lower(hex(randomblob(2))), 2) || '-' ||
        lower(hex(randomblob(6)))
    ),
    name TEXT NOT NULL,
    item_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE sync_acks (
    peer_device_id TEXT NOT NULL,
    event_id       TEXT NOT NULL,
    acked_at       TEXT NOT NULL,
    PRIMARY KEY (peer_device_id, event_id)
);

CREATE TABLE sync_outbox (
    event_id         TEXT PRIMARY KEY NOT NULL,
    correlation_id   TEXT NOT NULL,
    origin_device_id TEXT NOT NULL,
    entity_type      TEXT NOT NULL,
    entity_id        TEXT NOT NULL,
    space_id         TEXT NOT NULL,
    op_type          TEXT NOT NULL CHECK (op_type IN ('upsert', 'delete')),
    payload          TEXT,
    updated_at       TEXT NOT NULL,
    created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE sync_seen (
    event_id    TEXT PRIMARY KEY NOT NULL,
    received_at TEXT NOT NULL
);

CREATE TABLE tombstones (
    entity_type TEXT NOT NULL,
    entity_id   TEXT NOT NULL,
    space_id    TEXT NOT NULL,
    deleted_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (entity_type, entity_id)
);

CREATE UNIQUE INDEX channels_one_primary_per_device
    ON channels (device_id) WHERE is_primary = 1;

CREATE INDEX idx_checklist_activity_quest_id ON checklist_activity (quest_id);
CREATE INDEX idx_focus_history_created_at ON focus_history(created_at DESC, quest_id);
CREATE INDEX idx_reminders_due_at_utc ON reminders(due_at_utc);
CREATE INDEX idx_reminders_quest_id ON reminders(quest_id);
CREATE INDEX idx_sync_outbox_created_at ON sync_outbox(created_at);
CREATE INDEX idx_sync_outbox_space_id ON sync_outbox(space_id);
CREATE INDEX idx_tombstones_deleted_at ON tombstones(deleted_at);
CREATE INDEX peer_control_outbox_peer ON peer_control_outbox (peer_device_id);
