//! Embedded SQL migrations using sqlx.

use sqlx::Row;
use sqlx::SqlitePool;

use crate::error::{Result, StorageError};

/// Run embedded migrations on the database.
pub async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    // Use sqlx's built-in migration runner
    sqlx::migrate!("./src/migrations")
        .run(pool)
        .await
        .map_err(|e| StorageError::migration_failed(0, format!("Migration failed: {}", e)))?;
    sqlx::query(
        "INSERT OR IGNORE INTO schema_version (version, description) VALUES (1, 'Initial schema')",
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Check if migrations need to be run.
pub async fn needs_migration(pool: &SqlitePool) -> Result<bool> {
    let table = sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'")
        .fetch_optional(pool)
        .await?;
    if table.is_none() {
        return Ok(true);
    }

    let row = sqlx::query("SELECT COUNT(*) as count FROM schema_version")
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("count") == 0)
}

/// Get current migration version.
pub async fn current_version(pool: &SqlitePool) -> Result<u32> {
    let table = sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'")
        .fetch_optional(pool)
        .await?;
    if table.is_none() {
        return Ok(0);
    }

    let row = sqlx::query("SELECT MAX(version) as version FROM schema_version")
        .fetch_optional(pool)
        .await?;
    
    Ok(row.and_then(|r| r.get::<Option<i64>, _>("version")).unwrap_or(0) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::SqlitePool;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_run_migrations_creates_all_tables() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        // Verify all tables exist
        let tables = vec!["schema_version", "refs", "object_index", "config", "events", "index_entries"];
        for table in tables {
            let row = sqlx::query(&format!(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='{}'", 
                table
            ))
            .fetch_optional(pool.pool())
            .await
            .unwrap();
            assert!(row.is_some(), "Table {} should exist", table);
        }
    }

    #[tokio::test]
    async fn test_run_migrations_creates_indexes() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        // Verify indexes exist
        let indexes = vec![
            "idx_refs_object_id",
            "idx_object_index_kind",
            "idx_config_scope",
            "idx_events_type",
            "idx_events_timestamp",
            "idx_index_entries_stage",
        ];
        for index in indexes {
            let row = sqlx::query(&format!(
                "SELECT name FROM sqlite_master WHERE type='index' AND name='{}'", 
                index
            ))
            .fetch_optional(pool.pool())
            .await
            .unwrap();
            assert!(row.is_some(), "Index {} should exist", index);
        }
    }

    #[tokio::test]
    async fn test_migration_is_idempotent() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        // Run migrations twice
        run_migrations(pool.pool()).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        // Should not error
        let version = current_version(pool.pool()).await.unwrap();
        assert_eq!(version, 1);
    }

    #[tokio::test]
    async fn test_schema_version_tracking() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        let version = current_version(pool.pool()).await.unwrap();
        assert_eq!(version, 1);
        
        let row = sqlx::query("SELECT version, description FROM schema_version")
            .fetch_one(pool.pool())
            .await
            .unwrap();
        let v: i64 = row.get("version");
        let desc: Option<String> = row.get("description");
        assert_eq!(v, 1);
        assert!(desc.is_some());
    }

    #[tokio::test]
    async fn test_needs_migration_on_new_db() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        
        let needs = needs_migration(pool.pool()).await.unwrap();
        assert!(needs);
    }

    #[tokio::test]
    async fn test_needs_migration_after_migration() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let pool = SqlitePool::new(&db_path).await.unwrap();
        run_migrations(pool.pool()).await.unwrap();
        
        let needs = needs_migration(pool.pool()).await.unwrap();
        assert!(!needs);
    }
}