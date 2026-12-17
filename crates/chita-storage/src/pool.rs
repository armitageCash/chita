//! SQLite connection pool with WAL mode configuration.

use std::path::{Path, PathBuf};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool as SqlxSqlitePool;

use crate::error::{Result, StorageError};

/// SQLite connection pool configured for Chita storage.
#[derive(Clone)]
pub struct SqlitePool {
    pool: SqlxSqlitePool,
    path: PathBuf,
}

impl SqlitePool {
    /// Create a new SQLite pool with WAL mode and optimized pragmas.
    pub async fn new(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| StorageError::io(parent.display().to_string(), e))?;
        }

        let connect_options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_millis(5000))
            .pragma("foreign_keys", "ON")
            .pragma("temp_store", "MEMORY")
            .pragma("mmap_size", "268435456"); // 256MB

        let pool = SqlitePoolOptions::new()
            .max_connections(10)
            .connect_with(connect_options)
            .await?;

        Ok(Self { pool, path })
    }

    /// Get the underlying sqlx pool.
    pub fn pool(&self) -> &SqlxSqlitePool {
        &self.pool
    }

    /// Run embedded migrations.
    pub async fn migrate(&self) -> Result<()> {
        crate::migrations::run_migrations(&self.pool).await
    }

    /// Begin a new transaction.
    pub async fn begin(&self) -> Result<sqlx::Transaction<'_, sqlx::Sqlite>> {
        self.pool.begin().await.map_err(StorageError::from)
    }

    /// Execute a simple query to verify connection.
    pub async fn ping(&self) -> Result<()> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Get the database path.
    pub fn path(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use sqlx::Row;

    #[tokio::test]
    async fn test_pool_creates_database_with_wal_mode() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        // Verify WAL mode is enabled
        let row = sqlx::query("PRAGMA journal_mode")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let journal_mode: String = row.get(0);
        assert_eq!(journal_mode, "wal");
    }

    #[tokio::test]
    async fn test_pool_pragmas_are_set() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        // Check synchronous = NORMAL
        let row = sqlx::query("PRAGMA synchronous")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let synchronous: i32 = row.get(0);
        assert_eq!(synchronous, 1); // NORMAL = 1
        
        // Check busy_timeout = 5000
        let row = sqlx::query("PRAGMA busy_timeout")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let busy_timeout: i32 = row.get(0);
        assert_eq!(busy_timeout, 5000);
        
        // Check foreign_keys = ON
        let row = sqlx::query("PRAGMA foreign_keys")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let foreign_keys: i32 = row.get(0);
        assert_eq!(foreign_keys, 1);
    }

    #[tokio::test]
    async fn test_pool_max_connections() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        // Pool should support at least 10 concurrent connections
        let mut handles = Vec::new();
        for _ in 0..10 {
            let p = pool.clone();
            handles.push(tokio::spawn(async move {
                p.ping().await.unwrap();
            }));
        }
        
        for handle in handles {
            handle.await.unwrap();
        }
    }

    #[tokio::test]
    async fn test_pool_begin_transaction() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("CREATE TABLE test (id INTEGER PRIMARY KEY)")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn test_pool_creates_parent_directories() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("subdir").join("nested").join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        assert!(db_path.exists());
        
        pool.ping().await.unwrap();
    }
}