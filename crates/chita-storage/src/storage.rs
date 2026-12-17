//! FsStorage implementation combining FsObjectStore, SqlitePool, SqliteIndex, and ChitaConfig.

use chita_core::config::ChitaConfig;
use chita_core::error::ChitaError;
use chita_core::traits::{
    Index as CoreIndex, ObjectStore, Transaction as CoreTransaction, TransactionOp,
};
use chita_object_store::fs::FsObjectStore;
use std::path::Path;
use std::sync::Arc;

use crate::config::SqliteConfig;
use crate::error::{Result, StorageError};
use crate::index::SqliteIndex;
use crate::migrations;
use crate::pool::SqlitePool as ChitaSqlitePool;
use crate::transaction::Transaction;
use crate::traits::Storage as LocalStorage;

/// Filesystem-backed storage implementation.
pub struct FsStorage {
    object_store: Arc<FsObjectStore>,
    pool: Arc<ChitaSqlitePool>,
    index: Arc<SqliteIndex>,
    config: Arc<SqliteConfig>,
    config_cache: parking_lot::RwLock<ChitaConfig>,
}

impl FsStorage {
    /// Open an existing storage.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let db_path = path.join("storage.db");
        let objects_path = path.join("objects");
        
        let pool = ChitaSqlitePool::new(&db_path).await?;
        migrations::run_migrations(pool.pool()).await?;
        
        let pool_arc = Arc::new(pool);
        let object_store = Arc::new(FsObjectStore::new(&objects_path));
        let index = Arc::new(SqliteIndex::new(pool_arc.clone()));
        let config = Arc::new(SqliteConfig::new(pool_arc.clone()));
        
        let config_cache = parking_lot::RwLock::new(config.load().await?);
        
        Ok(Self {
            object_store,
            pool: pool_arc,
            index,
            config,
            config_cache,
        })
    }

    /// Create a new storage.
    pub async fn create(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> {
        let path = path.as_ref();
        let db_path = path.join("storage.db");
        let objects_path = path.join("objects");
        
        // Create directories
        tokio::fs::create_dir_all(&objects_path).await
            .map_err(|e| StorageError::io(objects_path.display().to_string(), e))?;
        
        let pool = ChitaSqlitePool::new(&db_path).await?;
        migrations::run_migrations(pool.pool()).await?;
        
        let pool_arc = Arc::new(pool);
        let object_store = Arc::new(FsObjectStore::new(&objects_path));
        let index = Arc::new(SqliteIndex::new(pool_arc.clone()));
        let config_store = Arc::new(SqliteConfig::new(pool_arc.clone()));
        
        // Save initial config
        config_store.save(&config).await?;
        
        let config_cache = parking_lot::RwLock::new(config);
        
        Ok(Self {
            object_store,
            pool: pool_arc,
            index,
            config: config_store,
            config_cache,
        })
    }

    /// Get the storage path.
    pub fn path(&self) -> &Path {
        self.pool.path().unwrap_or(Path::new(".")).parent().unwrap_or(Path::new("."))
    }

    pub fn config_store(&self) -> &SqliteConfig {
        &self.config
    }

    pub fn index_handle(&self) -> Arc<SqliteIndex> {
        self.index.clone()
    }

    /// Get an object and its kind (concrete FS-backed lookup).
    pub async fn get_object_with_kind(
        &self,
        id: &chita_core::ids::ObjectId,
    ) -> chita_core::error::Result<Option<(chita_core::traits::ObjectKind, Vec<u8>)>> {
        self.object_store.get_with_kind(id).await
    }
}

#[async_trait::async_trait]
impl chita_core::traits::Storage for FsStorage {
    fn object_store(&self) -> &dyn ObjectStore {
        &*self.object_store
    }

    fn index(&self) -> &dyn CoreIndex {
        &*self.index
    }

    fn config(&self) -> ChitaConfig {
        self.config_cache.read().clone()
    }

    async fn transaction<T, F, Fut>(&self, f: F) -> chita_core::error::Result<T>
    where
        F: FnOnce(&mut CoreTransaction) -> Fut + Send,
        Fut: std::future::Future<Output = chita_core::error::Result<T>> + Send,
        T: Send,
    {
        let mut commands = CoreTransaction::new();
        let value = f(&mut commands).await?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ChitaError::storage_error(error.to_string()))?;

        for operation in commands.into_operations() {
            match operation {
                TransactionOp::PutObject { kind, data, id } => {
                    let stored_id = self
                        .object_store
                        .put(kind, &data)
                        .await?;
                    if stored_id != id {
                        return Err(ChitaError::invalid_object(
                            "object identifier does not match stored content",
                        ));
                    }
                }
                TransactionOp::DeleteObject { id } => {
                    self.object_store.delete(&id).await?;
                }
                TransactionOp::SetRef { name, target } => {
                    sqlx::query(
                        "INSERT INTO refs (ref_name, object_id, symbolic, symbolic_target) VALUES (?, ?, 0, NULL) ON CONFLICT(ref_name) DO UPDATE SET object_id = excluded.object_id, symbolic = 0, symbolic_target = NULL, updated_at = strftime('%s', 'now') * 1000",
                    )
                    .bind(name)
                    .bind(target.as_bytes().to_vec())
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| ChitaError::storage_error(error.to_string()))?;
                }
                TransactionOp::DeleteRef { name } => {
                    sqlx::query("DELETE FROM refs WHERE ref_name = ?")
                        .bind(name)
                        .execute(&mut *tx)
                        .await
                        .map_err(|error| ChitaError::storage_error(error.to_string()))?;
                }
                TransactionOp::SetSymbolicRef { name, target } => {
                    sqlx::query(
                        "INSERT INTO refs (ref_name, object_id, symbolic, symbolic_target) VALUES (?, NULL, 1, ?) ON CONFLICT(ref_name) DO UPDATE SET object_id = NULL, symbolic = 1, symbolic_target = excluded.symbolic_target, updated_at = strftime('%s', 'now') * 1000",
                    )
                    .bind(name)
                    .bind(target)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| ChitaError::storage_error(error.to_string()))?;
                }
            }
        }

        tx.commit()
            .await
            .map_err(|error| ChitaError::storage_error(error.to_string()))?;
        Ok(value)
    }
}

#[async_trait::async_trait]
impl LocalStorage for FsStorage {
    fn object_store(&self) -> &dyn ObjectStore {
        &*self.object_store
    }

    fn index(&self) -> &dyn crate::traits::Index {
        &*self.index
    }

    fn config(&self) -> ChitaConfig {
        self.config_cache.read().clone()
    }

    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a> FnOnce(
                &'a mut Transaction<'_>,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>,
            > + Send,
        T: Send,
    {
        let tx = self.pool.begin().await?;
        let mut transaction = Transaction::new(
            tx,
            self.object_store.clone(),
            self.index.clone(),
            self.config.clone(),
        );

        match f(&mut transaction).await {
            Ok(value) => {
                transaction.commit().await?;
                let new_config = self.config.load().await?;
                *self.config_cache.write() = new_config;
                Ok(value)
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use chita_core::ids::ObjectId;
    use chita_core::traits::ObjectKind;
    use chita_protocol::objects::FileMode;
    use tempfile::tempdir;

    async fn setup_storage() -> FsStorage {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        FsStorage::create(temp_dir.path(), config).await.unwrap()
    }

    #[tokio::test]
    async fn test_fs_storage_create() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let _storage = FsStorage::create(temp_dir.path(), config).await.unwrap();
        
        // Verify database and objects dir exist
        assert!(temp_dir.path().join("storage.db").exists());
        assert!(temp_dir.path().join("objects").exists());
    }

    #[tokio::test]
    async fn test_fs_storage_open() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        FsStorage::create(temp_dir.path(), config).await.unwrap();
        let storage = FsStorage::open(temp_dir.path()).await.unwrap();
        
        assert!(storage.path().exists());
    }

    #[tokio::test]
    async fn test_fs_storage_object_store() {
        let storage = setup_storage().await;
        
        let id = storage.object_store().put(ObjectKind::Blob, b"test data").await.unwrap();
        let data = storage.object_store().get(&id).await.unwrap();
        
        assert_eq!(data, Some(b"test data".to_vec()));
    }

    #[tokio::test]
    async fn test_fs_storage_index() {
        let storage = setup_storage().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        storage.index().add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        let entry = storage.index().get("file.txt").await.unwrap().unwrap();
        assert_eq!(entry.path, "file.txt");
        assert_eq!(entry.object_id, oid);
    }

    #[tokio::test]
    async fn test_fs_storage_config() {
        let storage = setup_storage().await;
        
        let config = storage.config();
        assert_eq!(config.core.repository_format_version, 1);
    }

    #[tokio::test]
    async fn test_fs_storage_transaction() {
        let storage = setup_storage().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        storage.transaction(|tx| Box::pin(async move {
            tx.put_object(ObjectKind::Blob, b"transaction test").await?;
            tx.transactional_index().add("tx_file.txt", oid, FileMode::Regular).await?;
            tx.config_mut().set("test.key", "value").await?;
            Ok(())
        })).await.unwrap();
        
        // Verify all persisted
        let entry = storage.index().get("tx_file.txt").await.unwrap();
        assert!(entry.is_some());
        
        let value = storage.config_store().get("test.key").await.unwrap();
        assert_eq!(value, "value");
    }

    #[tokio::test]
    async fn test_fs_storage_transaction_rollback() {
        let storage = setup_storage().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        let result = storage.transaction(|tx| Box::pin(async move {
            tx.put_object(ObjectKind::Blob, b"should rollback").await?;
            tx.transactional_index().add("rollback_file.txt", oid, FileMode::Regular).await?;
            Err::<(), _>(StorageError::Other(anyhow::anyhow!("intentional error")))
        })).await;
        
        assert!(result.is_err());
        
        // Verify nothing persisted
        let entry = storage.index().get("rollback_file.txt").await.unwrap();
        assert!(entry.is_none());
    }

    #[tokio::test]
    async fn test_fs_storage_concurrent_reads() {
        let storage = setup_storage().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        storage.index().add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        // Multiple concurrent reads
        let mut handles = Vec::new();
        for _ in 0..10 {
            let s = storage.index.clone();
            handles.push(tokio::spawn(async move {
                s.get("file.txt").await.unwrap()
            }));
        }
        
        for handle in handles {
            let entry = handle.await.unwrap();
            assert!(entry.is_some());
        }
    }
}