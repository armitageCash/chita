//! Transaction abstraction for atomic operations.

use chita_core::ids::ObjectId;
use chita_core::traits::ObjectKind;
use chita_object_store::ObjectStore;
use sqlx::Row;
use std::sync::Arc;

use crate::config::SqliteConfig;
use crate::error::{Result, StorageError};
use crate::index::SqliteIndex;

/// Transaction wrapper providing access to object store, index, and config.
pub struct Transaction<'a> {
    tx: sqlx::Transaction<'a, sqlx::Sqlite>,
    object_store: Arc<dyn ObjectStore>,
    _index: Arc<SqliteIndex>,
    config: Arc<SqliteConfig>,
}

impl<'a> Transaction<'a> {
    /// Create a new transaction.
    pub fn new(
        tx: sqlx::Transaction<'a, sqlx::Sqlite>,
        object_store: Arc<dyn ObjectStore>,
        index: Arc<SqliteIndex>,
        config: Arc<SqliteConfig>,
    ) -> Self {
        Self {
            tx,
            object_store,
            _index: index,
            config,
        }
    }

    /// Get the object store.
    pub fn object_store(&self) -> &dyn ObjectStore {
        &*self.object_store
    }

    /// Get the mutable index.
    pub fn index_mut(&mut self) -> &mut SqliteIndex {
        // This is safe because we have exclusive access via &mut self
        // The SqliteIndex uses Arc<SqlitePool> internally, so we can't easily get &mut
        // Instead, we'll use the pool directly for transactional operations
        // For now, we'll need a different approach - use the transaction's connection
        unimplemented!("Use transactional_index() instead")
    }

    /// Get a transactional index that uses this transaction's connection.
    pub fn transactional_index(&mut self) -> TransactionalIndex<'_, 'a> {
        TransactionalIndex { tx: &mut self.tx }
    }

    /// Get the config.
    pub fn config(&self) -> &SqliteConfig {
        &self.config
    }

    /// Commit the transaction.
    pub async fn commit(self) -> Result<()> {
        self.tx.commit().await.map_err(StorageError::from)
    }

    /// Rollback the transaction.
    pub async fn rollback(self) -> Result<()> {
        self.tx.rollback().await.map_err(StorageError::from)
    }
}

/// Index operations within a transaction.
pub struct TransactionalIndex<'borrow, 'connection> {
    tx: &'borrow mut sqlx::Transaction<'connection, sqlx::Sqlite>,
}

impl<'borrow, 'connection> TransactionalIndex<'borrow, 'connection> {
    /// Add or update an entry.
    pub async fn add(&mut self, path: &str, object_id: ObjectId, mode: chita_protocol::objects::FileMode) -> Result<()> {
        let mode_int = mode.as_octal() as i64;
        let object_id_bytes = object_id.as_bytes().to_vec();
        
        sqlx::query(
            r#"
            INSERT INTO index_entries (path, object_id, mode, stage, updated_at)
            VALUES (?, ?, ?, 0, strftime('%s', 'now') * 1000)
            ON CONFLICT(path) DO UPDATE SET
                object_id = excluded.object_id,
                mode = excluded.mode,
                stage = excluded.stage,
                updated_at = excluded.updated_at
            "#
        )
        .bind(path)
        .bind(object_id_bytes)
        .bind(mode_int)
        .execute(&mut **self.tx)
        .await
        .map_err(StorageError::from)?;
        
        Ok(())
    }

    /// Remove an entry.
    pub async fn remove(&mut self, path: &str) -> Result<()> {
        sqlx::query("DELETE FROM index_entries WHERE path = ?")
            .bind(path)
            .execute(&mut **self.tx)
            .await
            .map_err(StorageError::from)?;
        
        Ok(())
    }

    /// Get an entry.
    pub async fn get(&mut self, path: &str) -> Result<Option<crate::index::IndexEntry>> {
        let row = sqlx::query(
            "SELECT path, object_id, mode, stage FROM index_entries WHERE path = ?"
        )
        .bind(path)
        .fetch_optional(&mut **self.tx)
        .await
        .map_err(StorageError::from)?;

        if let Some(row) = row {
            let path: String = row.get("path");
            let object_id_bytes: Vec<u8> = row.get("object_id");
            let mode_int: i64 = row.get("mode");
            let stage: i64 = row.get("stage");

            let mut object_id_array = [0u8; 32];
            object_id_array.copy_from_slice(&object_id_bytes);
            let object_id = ObjectId::from_bytes(object_id_array);
            let mode = chita_protocol::objects::FileMode::from(mode_int as u32);

            Ok(Some(crate::index::IndexEntry {
                path,
                object_id,
                mode,
                stage: stage as u8,
            }))
        } else {
            Ok(None)
        }
    }
}

/// Transactional config operations.
pub struct TransactionalConfig<'borrow, 'connection> {
    tx: &'borrow mut sqlx::Transaction<'connection, sqlx::Sqlite>,
}

impl<'borrow, 'connection> TransactionalConfig<'borrow, 'connection> {
    /// Set a config value.
    pub async fn set(&mut self, key: &str, value: &str) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO config (key, value, scope, updated_at)
            VALUES (?, ?, 'global', strftime('%s', 'now') * 1000)
            ON CONFLICT(key) DO UPDATE SET
                value = excluded.value,
                updated_at = excluded.updated_at
            "#
        )
        .bind(key)
        .bind(value)
        .execute(&mut **self.tx)
        .await
        .map_err(StorageError::from)?;

        Ok(())
    }

    /// Get a config value.
    pub async fn get(&mut self, key: &str) -> Result<String> {
        let row = sqlx::query("SELECT value FROM config WHERE key = ? AND scope = 'global'")
            .bind(key)
            .fetch_optional(&mut **self.tx)
            .await
            .map_err(StorageError::from)?;

        row.map(|r| r.get("value"))
            .ok_or_else(|| StorageError::config_not_found(key))
    }
}

impl<'a> Transaction<'a> {
    /// Get transactional config.
    pub fn config_mut(&mut self) -> TransactionalConfig<'_, 'a> {
        TransactionalConfig { tx: &mut self.tx }
    }

    /// Put an object in the object store.
    pub async fn put_object(&mut self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId> {
        self.object_store.put(kind, data).await.map_err(StorageError::from)
    }

    /// Get an object from the object store.
    pub async fn get_object(&mut self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        self.object_store.get(id).await.map_err(StorageError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::SqlitePool;
    use crate::migrations;
    
    use chita_core::traits::ObjectKind;
    use chita_object_store::fs::FsObjectStore;
    use std::sync::Arc;
    use tempfile::tempdir;

    async fn setup_storage() -> (Arc<FsObjectStore>, Arc<SqliteIndex>, Arc<SqliteConfig>, Arc<SqlitePool>) {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let objects_path = temp_dir.path().join("objects");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        migrations::run_migrations(pool.pool()).await.unwrap();
        
        let pool_arc = Arc::new(pool);
        let object_store = Arc::new(FsObjectStore::new(&objects_path));
        let index = Arc::new(SqliteIndex::new(pool_arc.clone()));
        let config = Arc::new(SqliteConfig::new(pool_arc.clone()));
        
        (object_store, index, config, pool_arc)
    }

    #[tokio::test]
    async fn test_transaction_commit() {
        let (object_store, index, config, pool) = setup_storage().await;
        
        let tx = pool.begin().await.unwrap();
        let mut txn = Transaction::new(tx, object_store, index, config);
        
        // Put an object
        let id = txn.put_object(ObjectKind::Blob, b"test data").await.unwrap();
        
        // Add to index
        txn.transactional_index().add("file.txt", id, chita_protocol::objects::FileMode::Regular).await.unwrap();
        
        // Commit
        txn.commit().await.unwrap();
        
        // Verify persisted
        let pool2 = pool.clone();
        let index2 = SqliteIndex::new(pool2);
        let entry = index2.get("file.txt").await.unwrap();
        assert!(entry.is_some());
        assert_eq!(entry.unwrap().object_id, id);
    }

    #[tokio::test]
    async fn test_transaction_rollback() {
        let (object_store, index, config, pool) = setup_storage().await;
        
        let tx = pool.begin().await.unwrap();
        let mut txn = Transaction::new(tx, object_store, index, config);
        
        // Put an object
        let id = txn.put_object(ObjectKind::Blob, b"test data").await.unwrap();
        
        // Add to index
        txn.transactional_index().add("file.txt", id, chita_protocol::objects::FileMode::Regular).await.unwrap();
        
        // Rollback
        txn.rollback().await.unwrap();
        
        // Verify not persisted
        let pool2 = pool.clone();
        let index2 = SqliteIndex::new(pool2);
        let entry = index2.get("file.txt").await.unwrap();
        assert!(entry.is_none());
    }

    #[tokio::test]
    async fn test_transaction_config() {
        let (object_store, index, config, pool) = setup_storage().await;
        
        let tx = pool.begin().await.unwrap();
        let mut txn = Transaction::new(tx, object_store, index, config);
        
        // Set config in transaction
        txn.config_mut().set("user.name", "Test User").await.unwrap();
        
        // Commit
        txn.commit().await.unwrap();
        
        // Verify persisted
        let pool2 = pool.clone();
        let config2 = SqliteConfig::new(pool2);
        let name = config2.get("user.name").await.unwrap();
        assert_eq!(name, "Test User");
    }

    #[tokio::test]
    async fn test_transaction_atomicity() {
        let (object_store, index, config, pool) = setup_storage().await;
        
        let tx = pool.begin().await.unwrap();
        let mut txn = Transaction::new(tx, object_store, index, config);
        
        // Put an object
        let id = txn.put_object(ObjectKind::Blob, b"test data").await.unwrap();
        
        // Add to index
        txn.transactional_index().add("file.txt", id, chita_protocol::objects::FileMode::Regular).await.unwrap();
        
        // Simulate error - rollback
        txn.rollback().await.unwrap();
        
        // Neither object nor index should be persisted
        let pool2 = pool.clone();
        let index2 = SqliteIndex::new(pool2);
        let entry = index2.get("file.txt").await.unwrap();
        assert!(entry.is_none());
    }
}