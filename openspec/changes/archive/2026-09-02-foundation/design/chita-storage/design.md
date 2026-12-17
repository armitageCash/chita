# Technical Design: chita-storage

## Overview

chita-storage provides the unified storage abstraction layer that combines the object store, SQLite-backed index (staging area), and configuration into a single transactional interface. It manages the SQLite schema (refs, object_index, config, events tables), runs embedded sqlx migrations on `Repository::open`, enforces WAL mode for concurrent access, and provides the `Repository` trait for high-level repository operations.

## Architecture

### Design Principles

1. **Unified Abstraction**: Single `Storage` trait combining object store, index, config, and transactions.
2. **SQLite as Backend**: ACID, embedded, supports migrations, WAL mode for concurrency.
3. **Transactional Semantics**: All mutating operations use `transaction()` — atomic or full rollback.
4. **Migration-First**: Embedded sqlx migrations run automatically on open; versioned schema from day 1.
5. **Concurrent Access**: WAL mode + advisory locks for multi-process safety.
6. **Trait-Based**: `Storage`, `Index`, `Repository` traits enable testing with mocks.

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| SQLite + sqlx | Embedded, zero-config, ACID, migrations, WAL mode, Rust async support |
| WAL mode (journal_mode=WAL) | Concurrent readers + single writer; no blocking reads during writes |
| Embedded migrations (sqlx::migrate!) | Compile-time verified; run automatically; versioned in schema_version table |
| Index as SQLite table | Fast path→ObjectId lookups; ACID with refs/config; supports status queries |
| Transaction trait with callback | Ergonomic; ensures commit/rollback; works with sqlx::Transaction |
| FsStorage as default impl | Combines FsObjectStore + SQLite index + file config; zero external deps |
| Connection pool (sqlx::SqlitePool) | Reuse connections; configurable pool size; handles busy_timeout |

### Module Structure

```
chita-storage/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── storage.rs          // Storage trait, FsStorage implementation
│   ├── index.rs            // Index trait, SqliteIndex implementation
│   ├── transaction.rs      // Transaction trait, SqliteTransaction implementation
│   ├── config.rs           // Config persistence (SQLite + file sync)
│   ├── pool.rs             // SqlitePool wrapper with migration runner
│   ├── migrations/
│   │   ├── mod.rs          // Migration definitions, runner
│   │   ├── 001_initial.sql // Initial schema
│   │   └── ...             // Future migrations
│   ├── repository_trait.rs // Repository trait (high-level operations)
│   ├── error.rs            // StorageError enum
│   └── benchmarks.rs       // Criterion benchmarks (dev-only)
```

### File Organization Details

#### `pool.rs` — SQLite Connection Pool with Migrations

```rust
use sqlx::{SqlitePool, Row, migrate::Migrator};
use std::path::Path;

pub struct SqlitePool {
    pool: SqlitePool,
}

impl SqlitePool {
    pub async fn new(path: &Path) -> Result<Self> {
        let db_path = path.join("storage.db");
        let db_url = format!("sqlite://{}?mode=rwc", db_path.display());
        
        let pool = SqlitePool::connect(&db_url).await?;
        
        // Configure pragmas per connection
        sqlx::query("PRAGMA journal_mode = WAL").execute(&pool).await?;
        sqlx::query("PRAGMA synchronous = NORMAL").execute(&pool).await?;
        sqlx::query("PRAGMA busy_timeout = 5000").execute(&pool).await?;
        sqlx::query("PRAGMA foreign_keys = ON").execute(&pool).await?;
        
        Ok(Self { pool })
    }
    
    pub async fn migrate(&self) -> Result<()> {
        // Run embedded migrations
        MIGRATOR.run(&self.pool).await?;
        Ok(())
    }
    
    pub async fn begin(&self) -> Result<SqliteTransaction> {
        let txn = self.pool.begin().await?;
        Ok(SqliteTransaction { txn: Some(txn) })
    }
    
    pub fn pool(&self) -> &SqlitePool { &self.pool }
}

/// Compile-time verified migrations
static MIGRATOR: Migrator = sqlx::migrate!("migrations");
```

#### `migrations/001_initial.sql` — Initial Schema

```sql
-- Schema version tracking
CREATE TABLE schema_version (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

-- Refs: ref_name -> object_id (symbolic refs have NULL object_id, target in symbolic_target)
CREATE TABLE refs (
    ref_name TEXT PRIMARY KEY,
    object_id BLOB,           -- 32 bytes, NULL for symbolic refs
    symbolic_target TEXT,     -- target ref name for symbolic refs
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    is_symbolic BOOLEAN NOT NULL DEFAULT 0
);

CREATE INDEX idx_refs_symbolic ON refs(symbolic_target) WHERE is_symbolic = 1;

-- Object index: tracks all objects for GC, verification, stats
CREATE TABLE object_index (
    object_id BLOB PRIMARY KEY,  -- 32 bytes
    kind INTEGER NOT NULL,       -- 0=Commit, 1=Tree, 2=Blob, 3=Tag
    size INTEGER NOT NULL,       -- uncompressed size
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX idx_object_index_kind ON object_index(kind);

-- Config: key-value store (global + repo-local merged at runtime)
CREATE TABLE config (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    scope TEXT NOT NULL DEFAULT 'local',  -- 'global' or 'local'
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

-- Events: for future event sourcing (chita-events)
CREATE TABLE events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_type TEXT NOT NULL,
    payload BLOB NOT NULL,  -- CBOR serialized
    timestamp INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX idx_events_type ON events(event_type);
CREATE INDEX idx_events_timestamp ON events(timestamp);

-- Insert initial schema version
INSERT INTO schema_version (version) VALUES (1);
```

#### `migrations/mod.rs` — Migration Definitions

```rust
use sqlx::migrate::Migration;

pub const MIGRATIONS: &[Migration] = &[
    Migration::new(1, include_str!("001_initial.sql")),
    // Migration 2: add column, index, etc.
    // Migration { version: 2, ... },
];

pub async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    for migration in MIGRATIONS {
        let current = get_current_version(pool).await?;
        if migration.version > current {
            migration.up_sql.execute(pool).await?;
            set_version(pool, migration.version).await?;
        }
    }
    Ok(())
}

async fn get_current_version(pool: &SqlitePool) -> Result<u32> {
    let row = sqlx::query("SELECT version FROM schema_version ORDER BY version DESC LIMIT 1")
        .fetch_optional(pool).await?;
    Ok(row.map(|r| r.get::<i64, _>("version") as u32).unwrap_or(0))
}

async fn set_version(pool: &SqlitePool, version: u32) -> Result<()> {
    sqlx::query("INSERT OR REPLACE INTO schema_version (version) VALUES (?)")
        .bind(version as i64)
        .execute(pool).await?;
    Ok(())
}
```

#### `index.rs` — SQLite Index Implementation

```rust
use chita_core::{ObjectId, FileMode};
use chita_storage::{Index, IndexEntry, WorktreeChange, StatusResult, WorktreeScanner};
use sqlx::SqliteConnection;

pub struct SqliteIndex {
    pool: SqlitePool,
}

impl SqliteIndex {
    pub fn new(pool: SqlitePool) -> Self { Self { pool } }
}

#[async_trait]
impl Index for SqliteIndex {
    async fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()> {
        let mut conn = self.pool.acquire().await?;
        sqlx::query(
            "INSERT OR REPLACE INTO index_entries (path, object_id, mode, stage, updated_at) 
             VALUES (?, ?, ?, 0, strftime('%s', 'now'))"
        )
        .bind(path)
        .bind(object_id.as_bytes())
        .bind(mode as i32)
        .execute(&mut conn).await?;
        Ok(())
    }
    
    async fn remove(&self, path: &str) -> Result<()> {
        let mut conn = self.pool.acquire().await?;
        sqlx::query("DELETE FROM index_entries WHERE path = ?")
            .bind(path)
            .execute(&mut conn).await?;
        Ok(())
    }
    
    async fn get(&self, path: &str) -> Result<Option<IndexEntry>> {
        let mut conn = self.pool.acquire().await?;
        let row = sqlx::query("SELECT path, object_id, mode, stage FROM index_entries WHERE path = ?")
            .bind(path)
            .fetch_optional(&mut conn).await?;
        
        row.map(|r| Ok(IndexEntry {
            path: r.get("path"),
            object_id: ObjectId(r.get::<Vec<u8>, _>("object_id").try_into()?),
            mode: FileMode::from_i32(r.get("mode"))?,
            stage: r.get("stage"),
        })).transpose()
    }
    
    async fn list(&self) -> Result<Vec<IndexEntry>> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query("SELECT path, object_id, mode, stage FROM index_entries ORDER BY path")
            .fetch_all(&mut conn).await?;
        
        rows.into_iter().map(|r| Ok(IndexEntry {
            path: r.get("path"),
            object_id: ObjectId(r.get::<Vec<u8>, _>("object_id").try_into()?),
            mode: FileMode::from_i32(r.get("mode"))?,
            stage: r.get("stage"),
        })).collect()
    }
    
    async fn clear(&self) -> Result<()> {
        let mut conn = self.pool.acquire().await?;
        sqlx::query("DELETE FROM index_entries").execute(&mut conn).await?;
        Ok(())
    }
    
    async fn status(&self, worktree: &WorktreeScanner) -> Result<StatusResult> {
        // Single query: LEFT JOIN index_entries with HEAD tree (via refs)
        // This is the critical path for performance
        let mut conn = self.pool.acquire().await?;
        
        // Get HEAD tree entries
        let head_tree = self.get_head_tree(&mut conn).await?;
        let head_map: HashMap<_, _> = head_tree.into_iter().map(|e| (e.path, e.object_id)).collect();
        
        // Get index entries
        let index_rows = sqlx::query("SELECT path, object_id, mode, stage FROM index_entries")
            .fetch_all(&mut conn).await?;
        
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let index_map: HashMap<_, _> = index_rows.iter().map(|r| {
            let path: String = r.get("path");
            (path, r)
        }).collect();
        
        for row in index_rows {
            let path: String = row.get("path");
            let oid: ObjectId = ObjectId(row.get::<Vec<u8>, _>("object_id").try_into()?);
            let mode: FileMode = FileMode::from_i32(row.get("mode"))?;
            let stage: u8 = row.get("stage");
            
            let entry = IndexEntry { path: path.clone(), object_id: oid, mode, stage };
            
            if stage == 0 {
                let head_oid = head_map.get(&path);
                let worktree_oid = worktree.file_hash(&path).await?;
                
                match (head_oid, worktree_oid) {
                    (Some(h), Some(w)) if h != &oid && w != &oid => staged.push(entry),
                    (Some(h), Some(w)) if h != &oid && w == &oid => staged.push(entry),
                    (Some(h), Some(w)) if h == &oid && w != &oid => {
                        unstaged.push(WorktreeChange::Modified { path, old_oid: *h, new_oid: w });
                    }
                    (Some(h), None) if h == &oid => {
                        unstaged.push(WorktreeChange::Deleted { path, old_oid: *h });
                    }
                    _ => {}
                }
            } else if stage == 2 {
                // Conflict entry
                staged.push(entry);
            }
        }
        
        // Untracked
        let mut untracked = Vec::new();
        for path in worktree.all_files().await? {
            if !index_map.contains_key(&path) && !head_map.contains_key(&path) {
                untracked.push(path);
            }
        }
        
        Ok(StatusResult { staged, unstaged, untracked })
    }
}
```

#### `transaction.rs` — Transaction Abstraction

```rust
use chita_core::{ObjectStore, ChitaConfig, ChitaError};
use chita_storage::{Index, Transaction as StorageTransaction};
use sqlx::Transaction as SqlxTransaction;

pub struct SqliteTransaction<'a> {
    txn: SqlxTransaction<'a, sqlx::Sqlite>,
    object_store: &'a dyn ObjectStore,
    config: &'a ChitaConfig,
}

impl<'a> SqliteTransaction<'a> {
    pub fn new(txn: SqlxTransaction<'a, sqlx::Sqlite>, object_store: &'a dyn ObjectStore, config: &'a ChitaConfig) -> Self {
        Self { txn, object_store, config }
    }
}

#[async_trait]
impl<'a> StorageTransaction for SqliteTransaction<'a> {
    fn object_store(&self) -> &dyn ObjectStore { self.object_store }
    
    fn index(&self) -> &dyn Index {
        // Return SqliteIndex backed by this transaction
        SqliteIndex::from_transaction(&mut self.txn)
    }
    
    fn config(&self) -> &ChitaConfig { self.config }
    
    async fn commit(self) -> Result<()> {
        self.txn.commit().await?;
        Ok(())
    }
    
    async fn rollback(self) -> Result<()> {
        self.txn.rollback().await?;
        Ok(())
    }
}
```

#### `storage.rs` — FsStorage Implementation

```rust
use chita_core::{ObjectStore, ChitaConfig, ChitaError};
use chita_object_store::FsObjectStore;
use chita_storage::{Storage, Index, Transaction, SqlitePool};
use std::sync::Arc;

pub struct FsStorage {
    path: PathBuf,
    pool: SqlitePool,
    object_store: Arc<FsObjectStore>,
    config: ChitaConfig,
}

impl FsStorage {
    pub async fn create(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let pool = SqlitePool::new(&path).await?;
        pool.migrate().await?;
        
        let object_store = Arc::new(FsObjectStore::new(path.join(".chita/objects"))?);
        
        // Write initial config
        let mut txn = pool.begin().await?;
        txn.config().set_all(&config)?;
        txn.commit().await?;
        
        Ok(Self { path, pool, object_store, config })
    }
    
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let pool = SqlitePool::new(&path).await?;
        pool.migrate().await?;
        
        let object_store = Arc::new(FsObjectStore::new(path.join(".chita/objects"))?);
        let config = load_config_from_db(&pool).await?;
        
        Ok(Self { path, pool, object_store, config })
    }
}

#[async_trait]
impl Storage for FsStorage {
    fn object_store(&self) -> &dyn ObjectStore { &self.object_store }
    
    fn index(&self) -> &dyn Index {
        // Return SqliteIndex with pool reference
        SqliteIndex::new(self.pool.clone())
    }
    
    fn config(&self) -> &ChitaConfig { &self.config }
    
    async fn transaction<T>(&self, f: impl FnOnce(&mut dyn Transaction) -> Result<T> + Send) -> Result<T> {
        let mut txn = self.pool.begin().await?;
        let mut storage_txn = SqliteTransaction::new(&mut txn, &self.object_store, &self.config);
        let result = f(&mut storage_txn).await;
        
        match result {
            Ok(v) => { txn.commit().await?; Ok(v) }
            Err(e) => { txn.rollback().await?; Err(e) }
        }
    }
}
```

#### `config.rs` — Config Persistence

```rust
use chita_core::ChitaConfig;
use sqlx::SqliteConnection;

pub async fn load_config_from_db(pool: &SqlitePool) -> Result<ChitaConfig> {
    let mut conn = pool.acquire().await?;
    let rows = sqlx::query("SELECT key, value FROM config WHERE scope = 'local'")
        .fetch_all(&mut conn).await?;
    
    let mut config = ChitaConfig::default();
    for row in rows {
        let key: String = row.get("key");
        let value: String = row.get("value");
        config.set_key(&key, &value)?;
    }
    Ok(config)
}

pub async fn save_config_to_db(pool: &SqlitePool, config: &ChitaConfig) -> Result<()> {
    let mut conn = pool.acquire().await?;
    let mut txn = conn.begin().await?;
    
    for (key, value) in config.to_key_values() {
        sqlx::query("INSERT OR REPLACE INTO config (key, value, scope, updated_at) VALUES (?, ?, 'local', strftime('%s', 'now'))")
            .bind(&key)
            .bind(&value)
            .execute(&mut txn).await?;
    }
    
    txn.commit().await?;
    Ok(())
}
```

#### `error.rs` — StorageError

```rust
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("migration failed (version {version}): {message}")]
    MigrationFailed { version: u32, message: String },
    
    #[error("database locked: {0}")]
    DatabaseLocked(String),
    
    #[error("constraint violation: {constraint}")]
    ConstraintViolation { constraint: String },
    
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("config not found: {0}")]
    ConfigNotFound(String),
    
    #[error("SQL error: {0}")]
    Sql(#[from] sqlx::Error),
}
```

## Key Algorithms and Data Structures

### SQLite Schema Design

```
refs table:
  ref_name (PK)     | object_id (32B) | symbolic_target | is_symbolic | updated_at
  ----------------------------------------------------------------
  refs/heads/main   | <commit_id>     | NULL            | 0           | timestamp
  HEAD              | NULL            | refs/heads/main | 1           | timestamp

object_index table:
  object_id (PK, 32B) | kind (0-3) | size | created_at
  ---------------------------------------------------

config table:
  key (PK) | value | scope ('global'|'local') | updated_at
  -------------------------------------------------------
  user.name | Alice | local | timestamp

events table:
  id (PK) | event_type | payload (CBOR) | timestamp
  -----------------------------------------------
```

### Transaction Flow

```
Repository operation (e.g., commit):
1. Storage::transaction(|txn| async move {
2.   // All operations use txn
3.   let oid = txn.object_store().put(kind, data)?;
4.   txn.index().add(path, oid, mode)?;
5.   txn.config().set("key", "value")?;
6.   // On success: txn.commit()
7.   // On error: txn.rollback() (automatic via ? operator)
8. })
```

### Concurrent Access with WAL

```
Process A (Writer)                    Process B (Reader)
┌─────────────────────┐               ┌─────────────────────┐
│ BEGIN TRANSACTION   │               │ SELECT * FROM refs  │
│ WRITE to refs       │               │ → sees OLD value    │
│ WRITE to index      │               │                     │
│ COMMIT              │──────────────▶│ (after commit)      │
└─────────────────────┘               │ SELECT * FROM refs  │
                                      │ → sees NEW value    │
                                      └─────────────────────┘
```

## Integration Points

### Upstream Dependencies

| Crate | Used For |
|-------|----------|
| chita-core | ChitaConfig, ChitaError, ObjectStore trait, ObjectId, ObjectKind |
| chita-object-store | FsObjectStore, RocksDbObjectStore (feature-gated) |
| sqlx | SQLite async pool, migrations, transactions |
| rusqlite | Sync fallback for CLI (optional) |

### Downstream

- `chita-repository`: Uses `Storage` trait for all operations
- `chita-cli`: Uses `FsStorage::open/create` for repository access

### Dependency Graph

```
chita-core, chita-object-store, sqlx
    ↑
chita-storage
    ↑
chita-repository, chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_pool_creation` | Pool created with WAL mode, pragmas set |
| `test_migration_runs_on_open` | New DB gets schema_version=1; existing DB migrates |
| `test_migration_idempotent` | Running migrate twice succeeds |
| `test_transaction_commit` | Put object + add index + update config → all persist |
| `test_transaction_rollback` | Error after put → object not persisted, index unchanged |
| `test_concurrent_read_write` | Writer in transaction; reader sees consistent snapshot |
| `test_index_add_remove_list` | Index CRUD operations |
| `test_index_status_computation` | Status matches three-way comparison logic |
| `test_config_persistence` | Config saved to DB, loaded correctly |
| `test_ref_operations` | Create, delete, update, resolve refs |

### Property Tests (proptest)

```rust
proptest! {
    #[test]
    fn prop_transaction_atomicity(operations in prop::collection::vec(any::<StorageOp>(), 1..20)) {
        let storage = FsStorage::create(tempdir(), default_config()).await?;
        // Execute operations in transaction, randomly fail at some point
        // Verify final state matches only committed prefix
    }
    
    #[test]
    fn prop_index_status_consistency(files in prop::collection::vec(any::<(String, Vec<u8>)>, 0..100)) {
        // Setup repo with files at HEAD
        // Modify some, delete some, add new
        // Compute status via Index::status
        // Verify matches manual three-way comparison
    }
    
    #[test]
    fn prop_migration_up_down(pool in any::<SqlitePool>()) {
        // Run migrations up to latest
        // Run down migrations (if down_sql exists)
        // Verify schema_version returns to 0
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/storage.rs
c.bench_function("pool_creation", |b| {
    b.iter(|| SqlitePool::new(tempdir()))
});

c.bench_function("migration_empty_db", |b| {
    let pool = SqlitePool::new(tempdir()).await.unwrap();
    b.iter(|| pool.migrate())
});

c.bench_function("index_add_10k", |b| {
    let index = SqliteIndex::new(pool.clone());
    let entries: Vec<_> = (0..10000).map(|i| (format!("file{}.txt", i), ObjectId::random())).collect();
    b.iter(|| {
        for (path, oid) in &entries {
            index.add(path, *oid, FileMode::Regular).await.unwrap();
        }
    })
});

c.bench_function("status_10k_files", |b| {
    let index = setup_index_with_10k_entries();
    let worktree = setup_worktree_with_changes();
    b.iter(|| index.status(&worktree).await)
});

c.bench_function("transaction_commit_100_ops", |b| {
    let storage = FsStorage::open(tempdir()).await.unwrap();
    b.iter(|| {
        storage.transaction(|txn| {
            for i in 0..100 {
                txn.index().add(&format!("file{}.txt", i), ObjectId::random(), FileMode::Regular).await?;
            }
            Ok(())
        }).await
    })
});
```

**Targets**:
- Pool creation + migration: < 100ms
- Index add/remove: < 10ms for 10k entries
- Status computation: < 500ms for 10k files
- Transaction (100 ops): < 50ms

### Integration Tests

- `tests/storage_lifecycle.rs`: create → open → migrate → use
- `tests/concurrent_access.rs`: Multiple threads/processes reading/writing
- `tests/migration_upgrade.rs`: Old schema → new schema (simulate version upgrades)
- `tests/transaction_stress.rs`: Random operations with random failures

### Fuzz Tests

- `fuzz/sql_injection.rs`: Verify all queries use parameterized bindings

## Performance Considerations

### Connection Pool

- Default pool size: 10 connections (configurable)
- `busy_timeout=5000` handles contention gracefully
- `synchronous=NORMAL` balances durability/performance

### Index Performance

- `index_entries` table: PK on `path` → O(log n) lookups
- `status()` uses single query with application-side join
- Consider materialized view for `status` if needed

### Migration Performance

- Migrations run once per process lifetime (on `Storage::open`)
- `schema_version` table avoids re-running
- Down migrations optional (for dev/testing only)

## Migration/Compatibility Notes

### Schema Versioning

- `schema_version` table tracks current version
- Migrations are additive only (no destructive changes in up_sql)
- Down migrations provided for development rollback

### Config Precedence

1. Default values (hardcoded)
2. Global config (`~/.chita/config.toml` → `config` table with scope='global')
3. Repo-local config (`.chita/config.toml` → `config` table with scope='local')
4. CLI flags (highest precedence)

### Backward Compatibility

- New columns: ADD COLUMN with DEFAULT
- New tables: CREATE TABLE IF NOT EXISTS
- Never drop columns/tables in up migrations

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| SQL injection | Low | Critical | All queries use parameterized bindings; sqlx compile-time checks |
| Migration failure mid-way | Low | High | Transactions wrap each migration; down_sql for rollback |
| WAL mode corruption | Very Low | Critical | SQLite WAL is battle-tested; `PRAGMA integrity_check` on open |
| Connection pool exhaustion | Medium | High | Configurable pool size; `busy_timeout`; monitor in production |
| Config merge complexity | Medium | Medium | Clear precedence rules; test all combinations |
| Large database performance | Medium | Medium | Indexes on all query paths; `ANALYZE` periodically |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-storage`*