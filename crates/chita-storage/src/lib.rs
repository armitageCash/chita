//! chita-storage - Chita distributed VCS crate
//!
//! Storage abstraction layer combining SQLite-backed metadata (refs, object index, config, events)
//! with filesystem-based object store. Provides transactional interface with WAL mode for concurrency.

pub mod config;
pub mod error;
pub mod index;
pub mod migrations;
pub mod pool;
pub mod repository_trait;
pub mod storage;
pub mod transaction;
pub mod traits;

// Re-export key types
pub use config::SqliteConfig;
pub use error::{Result, StorageError};
pub use index::{IndexEntry, IndexOps, SqliteIndex, StatusResult, WorktreeChange, WorktreeScanner};
pub use migrations::{current_version, needs_migration, run_migrations};
pub use pool::SqlitePool;
pub use repository_trait::{FsRepository, Repository};
pub use storage::FsStorage;
pub use transaction::{Transaction, TransactionalConfig, TransactionalIndex};
pub use traits::{Index, Storage};

#[cfg(test)]
mod integration_tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use chita_core::ids::ObjectId;
    use chita_core::traits::ObjectKind;
    use chita_protocol::objects::FileMode;
    use sqlx::Row;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_full_storage_workflow() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        // Create storage
        let storage = FsStorage::create(temp_dir.path(), config).await.unwrap();
        
        // Put object
        let id = storage.object_store().put(ObjectKind::Blob, b"hello world").await.unwrap();
        
        // Add to index
        storage.index().add("hello.txt", id, FileMode::Regular).await.unwrap();
        
        // Verify
        let entry = storage.index().get("hello.txt").await.unwrap().unwrap();
        assert_eq!(entry.object_id, id);
        
        // Transaction
        let new_id = ObjectId::from_bytes([0x42; 32]);
        storage.transaction(|tx| Box::pin(async move {
            tx.transactional_index().add("tx_file.txt", new_id, FileMode::Executable).await?;
            tx.config_mut().set("user.name", "Test").await?;
            Ok(())
        })).await.unwrap();
        
        // Verify transaction persisted
        let entry = storage.index().get("tx_file.txt").await.unwrap().unwrap();
        assert_eq!(entry.object_id, new_id);
        assert_eq!(entry.mode, FileMode::Executable);
        
        let name = storage.config_store().get("user.name").await.unwrap();
        assert_eq!(name, "Test");
    }

    #[tokio::test]
    async fn test_repository_workflow() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        // Init repository
        let repo = FsRepository::init(temp_dir.path(), config).await.unwrap();
        
        // Use storage
        let storage = repo.storage();
        let id = storage.object_store().put(ObjectKind::Blob, b"repo test").await.unwrap();
        storage.index().add("repo_file.txt", id, FileMode::Regular).await.unwrap();
        
        // Open repository
        let repo2 = FsRepository::open(temp_dir.path()).await.unwrap();
        let storage2 = repo2.storage();
        
        // Verify data persisted
        let entry = storage2.index().get("repo_file.txt").await.unwrap().unwrap();
        assert_eq!(entry.object_id, id);
    }

    #[tokio::test]
    async fn test_migration_version_tracking() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        let version = current_version(pool.pool()).await.unwrap();
        assert_eq!(version, 1);
        
        // Run again - should be idempotent
        run_migrations(pool.pool()).await.unwrap();
        let version = current_version(pool.pool()).await.unwrap();
        assert_eq!(version, 1);
    }

    #[tokio::test]
    async fn test_wal_mode_enabled() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        let row = sqlx::query("PRAGMA journal_mode")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let journal_mode: String = row.get(0);
        assert_eq!(journal_mode, "wal");
    }

    #[tokio::test]
    async fn test_pool_supports_10_connections() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        let mut handles = Vec::new();
        for _ in 0..10 {
            let p = pool.clone();
            handles.push(tokio::spawn(async move {
                sqlx::query("SELECT 1").execute(p.pool()).await.unwrap();
            }));
        }
        
        for handle in handles {
            handle.await.unwrap();
        }
    }
}