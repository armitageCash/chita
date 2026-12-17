-- Migration 001: Initial schema
-- Creates the core tables for Chita storage

-- Schema version tracking
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000),
    description TEXT
);

-- Refs table: stores references (branches, tags, etc.)
CREATE TABLE IF NOT EXISTS refs (
    ref_name TEXT PRIMARY KEY,
    object_id BLOB,
    symbolic INTEGER NOT NULL DEFAULT 0,
    symbolic_target TEXT,
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000)
);

-- Object index: stores metadata for all objects
CREATE TABLE IF NOT EXISTS object_index (
    object_id BLOB PRIMARY KEY,
    kind INTEGER NOT NULL,  -- 0=Commit, 1=Tree, 2=Blob, 3=Tag
    size INTEGER NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000)
);

-- Config table: key-value configuration storage
CREATE TABLE IF NOT EXISTS config (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    scope TEXT NOT NULL DEFAULT 'global',
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000)
);

-- Events table: for audit log / event sourcing
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_type TEXT NOT NULL,
    payload BLOB NOT NULL,
    timestamp INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000)
);

-- Index entries table: staging area for working tree
CREATE TABLE IF NOT EXISTS index_entries (
    path TEXT PRIMARY KEY,
    object_id BLOB NOT NULL,
    mode INTEGER NOT NULL,
    stage INTEGER NOT NULL DEFAULT 0,  -- 0=normal, 1=added, 2=conflict
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000)
);

-- Indexes for performance
CREATE INDEX IF NOT EXISTS idx_refs_object_id ON refs(object_id);
CREATE INDEX IF NOT EXISTS idx_object_index_kind ON object_index(kind);
CREATE INDEX IF NOT EXISTS idx_config_scope ON config(scope);
CREATE INDEX IF NOT EXISTS idx_events_type ON events(event_type);
CREATE INDEX IF NOT EXISTS idx_events_timestamp ON events(timestamp);
CREATE INDEX IF NOT EXISTS idx_index_entries_stage ON index_entries(stage);