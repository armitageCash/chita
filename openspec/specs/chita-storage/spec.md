# Spec: chita-storage

## Overview

chita-storage provides the unified storage abstraction layer that combines the object store, SQLite-backed index (staging area), and configuration into a single transactional interface. It manages the SQLite schema (refs, object_index, config, events tables), runs embedded sqlx migrations on Repository::open, enforces WAL mode for concurrent access, and provides the Repository trait for high-level repository operations.

## Requirements

### Functional

- REQ-STOR-001: The system MUST define SQLite schema with tables: refs (ref_name TEXT PRIMARY KEY, object_id BLOB NOT NULL, updated_at INTEGER), object_index (object_id BLOB PRIMARY KEY, kind INTEGER NOT NULL, size INTEGER NOT NULL, created_at INTEGER), config (key TEXT PRIMARY KEY, value TEXT NOT NULL), events (id INTEGER PRIMARY KEY, event_type TEXT, payload BLOB, timestamp INTEGER).
- REQ-STOR-002: The system MUST run embedded sqlx migrations automatically on Storage::open with version tracking in a schema_version table.
- REQ-STOR-003: The system MUST enable SQLite WAL mode (PRAGMA journal_mode=WAL) for concurrent read/write access.
- REQ-STOR-004: The system MUST set PRAGMA synchronous=NORMAL and PRAGMA busy_timeout=5000 for durability/performance balance.
- REQ-STOR-005: The system MUST provide Storage trait with methods: object_store() -> &dyn ObjectStore, index() -> &dyn Index, config() -> &ChitaConfig, transaction<T>(f: impl FnOnce(&mut Transaction) -> Result<T>) -> Result<T>.
- REQ-STOR-006: The system MUST define Index trait for staging area with methods: add(path, object_id, mode) -> Result<()>, remove(path) -> Result<()>, get(path) -> Option<IndexEntry>, list() -> Vec<IndexEntry>, clear() -> Result<()>, status(working_tree) -> StatusResult.
- REQ-STOR-007: The system MUST define IndexEntry struct with path (String), object_id (ObjectId), mode (FileMode), stage (u8: 0=normal, 1=added, 2=conflict).
- REQ-STOR-008: The system MUST define StatusResult with staged (Vec<IndexEntry>), unstaged (Vec<WorktreeChange>), untracked (Vec<String>).
- REQ-STOR-009: The system MUST define WorktreeChange enum: Modified { path, old_oid, new_oid }, Deleted { path, old_oid }, TypeChange { path, old_mode, new_mode }.
- REQ-STOR-010: The system MUST provide FsStorage implementation combining FsObjectStore, SQLite index, and file-based config.
- REQ-STOR-011: The system MUST support concurrent readers and single writer via SQLite WAL + advisory locks.
- REQ-STOR-012: The system MUST provide Repository trait with methods: init(path, config) -> Result<Repository>, open(path) -> Result<Repository>, path() -> &Path, config() -> &ChitaConfig.

### Non-Functional

- NFR-STOR-001: SQLite connection pool MUST support at least 10 concurrent connections.
- NFR-STOR-002: Migration MUST be idempotent and run in <100ms on existing databases.
- NFR-STOR-003: Index add/remove operations MUST complete in <10ms for typical repositories (<10k entries).
- NFR-STOR-004: Status computation MUST complete in <500ms for 10k files.
- NFR-STOR-005: All database operations MUST use parameterized queries (no string interpolation).

## Scenarios (Given/When/Then)

### Scenario: Storage opens and runs migrations
**Given** a repository path with no existing .chita/storage.db
**When** calling FsStorage::open(path)
**Then** storage.db created with all 4 tables + schema_version
**And** WAL mode enabled (verified by PRAGMA journal_mode)
**And** schema_version = current migration version

### Scenario: Storage opens existing database
**Given** a repository with storage.db at migration version 2 (current is 3)
**When** calling FsStorage::open(path)
**Then** migration 3 runs automatically
**And** schema_version updated to 3
**And** no data loss in refs, object_index, config tables

### Scenario: Transaction provides atomicity
**Given** a Storage with object_store and index
**When** transaction executes: put object, add to index, update config
**And** an error occurs after put but before index add
**Then** transaction rolls back: object not persisted, index unchanged, config unchanged

### Scenario: Concurrent reads during write
**Given** Storage with WAL mode enabled
**When** Thread A starts long-running transaction (write)
**And** Thread B calls index.list() concurrently
**Then** Thread B returns immediately with consistent snapshot (no blocking)

### Scenario: Index status computes correctly
**Given** working tree with: tracked file A (modified), tracked file B (deleted), untracked file C
**And** index has entries for A and B at HEAD commit
**When** calling index.status(working_tree)
**Then** staged: empty (unless added)
**And** unstaged: Modified(A), Deleted(B)
**And** untracked: [C]

### Scenario: Ref updates persisted atomically
**Given** transaction updating refs/heads/main from commit_a to commit_b
**When** transaction commits
**Then** refs table updated atomically
**And** concurrent readers see either old or new ref, never partial

## Data Models

```rust
pub struct IndexEntry {
    path: String,           // Relative to repo root, UTF-8
    object_id: ObjectId,
    mode: FileMode,         // Regular, Executable, Symlink
    stage: u8,              // 0=normal, 1=added, 2=conflict
}

pub enum WorktreeChange {
    Modified { path: String, old_oid: ObjectId, new_oid: ObjectId },
    Deleted { path: String, old_oid: ObjectId },
    TypeChange { path: String, old_mode: FileMode, new_mode: FileMode },
}

pub struct StatusResult {
    staged: Vec<IndexEntry>,
    unstaged: Vec<WorktreeChange>,
    untracked: Vec<String>,
}

pub trait Index: Send + Sync {
    fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()>;
    fn remove(&self, path: &str) -> Result<()>;
    fn get(&self, path: &str) -> Result<Option<IndexEntry>>;
    fn list(&self) -> Result<Vec<IndexEntry>>;
    fn clear(&self) -> Result<()>;
    fn status(&self, worktree: &WorktreeScanner) -> Result<StatusResult>;
}

pub trait Storage: Send + Sync {
    fn object_store(&self) -> &dyn ObjectStore;
    fn index(&self) -> &dyn Index;
    fn config(&self) -> &ChitaConfig;
    fn transaction<T>(&self, f: impl FnOnce(&mut Transaction) -> Result<T>) -> Result<T>;
}

pub struct Transaction<'a> {
    // Internal: sqlx::Transaction<'a, Sqlite>
    // Provides access to object_store, index, config within transaction
}

pub trait Repository: Send + Sync {
    fn init(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> where Self: Sized;
    fn open(path: impl AsRef<Path>) -> Result<Self> where Self: Sized;
    fn path(&self) -> &Path;
    fn config(&self) -> &ChitaConfig;
    fn storage(&self) -> &dyn Storage;
}
```

## API / Interface

```rust
// SQLite connection pool
pub struct SqlitePool {
    pool: sqlx::SqlitePool,
}

impl SqlitePool {
    pub fn new(path: &Path) -> Result<Self>;
    pub fn migrate(&self) -> Result<()>;
    pub fn begin(&self) -> Result<Transaction>;
}

// Migration system
pub struct Migration {
    version: u32,
    up_sql: &'static str,
    down_sql: Option<&'static str>,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration { version: 1, up_sql: include_str!("migrations/001_initial.sql"), down_sql: None },
    // ... additional migrations
];

// FsStorage constructor
pub struct FsStorage;
impl FsStorage {
    pub fn open(path: impl AsRef<Path>) -> Result<Self>;
    pub fn create(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self>;
}
```

## Error Cases

| Error | Trigger | Handling |
|-------|---------|----------|
| StorageError::MigrationFailed | SQL migration error | Wrap with migration version, rollback if down_sql exists |
| StorageError::DatabaseLocked | SQLite busy_timeout exceeded | Retry with backoff, return DatabaseLocked after timeout |
| StorageError::ConstraintViolation | Unique constraint on refs/object_index | Return ConstraintViolation with constraint name |
| StorageError::Io | Filesystem I/O error | Wrap with path context |
| StorageError::ConfigNotFound | Config key not in database | Return ConfigNotFound(key) |

## Acceptance Criteria

- [ ] REQ-STOR-001 to REQ-STOR-012: All schema, traits, and implementations defined
- [ ] NFR-STOR-001: Connection pool handles 10 concurrent connections (load test)
- [ ] NFR-STOR-002: Migration benchmark <100ms on 100MB database
- [ ] NFR-STOR-003: Index add/remove <10ms for 10k entries (benchmark)
- [ ] NFR-STOR-004: Status computation <500ms for 10k files (benchmark)
- [ ] NFR-STOR-005: SQL injection test — all queries use parameterized bindings
- [ ] Integration test: concurrent read/write with WAL mode (no deadlocks, no corruption)
- [ ] Integration test: migration up/down idempotency
- [ ] Property test: transaction atomicity under random failure injection