//! Configuration storage in SQLite.

use chita_core::config::ChitaConfig;
use sqlx::Row;
use std::sync::Arc;

use crate::error::{Result, StorageError};
use crate::pool::SqlitePool;

/// SQLite-backed configuration storage.
pub struct SqliteConfig {
    pool: Arc<SqlitePool>,
}

impl SqliteConfig {
    /// Create a new SqliteConfig.
    pub fn new(pool: Arc<SqlitePool>) -> Self {
        Self { pool }
    }

    /// Load configuration from database.
    pub async fn load(&self) -> Result<ChitaConfig> {
        let rows = sqlx::query("SELECT key, value FROM config WHERE scope = 'global'")
            .fetch_all(self.pool.pool())
            .await
            .map_err(StorageError::from)?;

        if rows.is_empty() {
            return Ok(ChitaConfig::default());
        }

        let mut config_value = toml::Value::try_from(ChitaConfig::default())
            .map_err(|e| StorageError::Other(anyhow::anyhow!("Failed to create default config: {}", e)))?;
        for row in rows {
            let key: String = row.get("key");
            let serialized_value: String = row.get("value");
            let value = toml::from_str::<toml::Table>(&format!("value = {}", serialized_value))
                .ok()
                .and_then(|mut table| table.remove("value"))
                .unwrap_or_else(|| toml::Value::String(serialized_value));
            Self::insert_toml_path(&mut config_value, &key, value);
        }

        ChitaConfig::from_toml(&toml::to_string(&config_value)
            .map_err(|e| StorageError::Other(anyhow::anyhow!("Failed to serialize config: {}", e)))?)
            .map_err(|e| StorageError::Other(anyhow::anyhow!("Failed to parse config: {}", e)))
    }

    fn insert_toml_path(root: &mut toml::Value, path: &str, value: toml::Value) {
        fn insert(value: &mut toml::Value, segments: &[&str], incoming: toml::Value) {
            let Some((segment, rest)) = segments.split_first() else {
                *value = incoming;
                return;
            };

            if let Ok(index) = segment.parse::<usize>() {
                if !value.is_array() {
                    *value = toml::Value::Array(Vec::new());
                }
                let array = value.as_array_mut().expect("value was converted to an array");
                array.resize_with(index + 1, || toml::Value::String(String::new()));
                insert(&mut array[index], rest, incoming);
                return;
            }

            if !value.is_table() {
                *value = toml::Value::Table(toml::map::Map::new());
            }
            let table = value.as_table_mut().expect("value was converted to a table");
            let child = table.entry((*segment).to_string()).or_insert_with(|| {
                if rest.first().and_then(|next| next.parse::<usize>().ok()).is_some() {
                    toml::Value::Array(Vec::new())
                } else {
                    toml::Value::Table(toml::map::Map::new())
                }
            });
            insert(child, rest, incoming);
        }

        insert(root, &path.split('.').collect::<Vec<_>>(), value);
    }

    /// Save configuration to database.
    pub async fn save(&self, config: &ChitaConfig) -> Result<()> {
        let toml_value = toml::Value::try_from(config).map_err(|e| {
            StorageError::Other(anyhow::anyhow!("Failed to serialize config: {}", e))
        })?;

        let mut tx = self.pool.begin().await.map_err(StorageError::from)?;

        // Delete existing global config
        sqlx::query("DELETE FROM config WHERE scope = 'global'")
            .execute(&mut *tx)
            .await
            .map_err(StorageError::from)?;

        // Insert new config values
        let mut values = Vec::new();
        Self::flatten_toml_values(&toml_value, "", &mut values);
        for (key, value) in values {
            sqlx::query(
                "INSERT INTO config (key, value, scope, updated_at) VALUES (?, ?, 'global', strftime('%s', 'now') * 1000)"
            )
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await
            .map_err(StorageError::from)?;
        }

        tx.commit().await.map_err(StorageError::from)?;
        Ok(())
    }

    fn flatten_toml_values(value: &toml::Value, prefix: &str, values: &mut Vec<(String, String)>) {
        match value {
            toml::Value::Table(table) => {
                for (key, val) in table {
                    let full_key = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{}.{}", prefix, key)
                    };
                    Self::flatten_toml_values(val, &full_key, values);
                }
            }
            toml::Value::Array(arr) => {
                for (i, val) in arr.iter().enumerate() {
                    let full_key = format!("{}.{}", prefix, i);
                    Self::flatten_toml_values(val, &full_key, values);
                }
            }
            _ => {
                values.push((prefix.to_string(), value.to_string()));
            }
        }
    }

    /// Get a single config value by key.
    pub async fn get(&self, key: &str) -> Result<String> {
        let row = sqlx::query("SELECT value FROM config WHERE key = ? AND scope = 'global'")
            .bind(key)
            .fetch_optional(self.pool.pool())
            .await
            .map_err(StorageError::from)?;

        row.map(|r| r.get("value"))
            .ok_or_else(|| StorageError::config_not_found(key))
    }

    /// Set a single config value.
    pub async fn set(&self, key: &str, value: &str) -> Result<()> {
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
        .execute(self.pool.pool())
        .await
        .map_err(StorageError::from)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::SqlitePool;
    use crate::migrations;
    use chita_core::config::ChitaConfig;
    use std::sync::Arc;
    use tempfile::tempdir;

    async fn setup_config() -> SqliteConfig {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let pool = SqlitePool::new(&db_path).await.unwrap();
        migrations::run_migrations(pool.pool()).await.unwrap();
        SqliteConfig::new(Arc::new(pool))
    }

    #[tokio::test]
    async fn test_config_load_default_when_empty() {
        let config_store = setup_config().await;
        
        let config = config_store.load().await.unwrap();
        assert_eq!(config.core.repository_format_version, 1);
        assert_eq!(config.core.object_format_version, 1);
    }

    #[tokio::test]
    async fn test_config_save_and_load() {
        let config_store = setup_config().await;
        
        let mut config = ChitaConfig::default();
        config.core.repository_format_version = 2;
        config.user.name = "Test User".to_string();
        config.user.email = "test@example.com".to_string();
        
        config_store.save(&config).await.unwrap();
        
        let loaded = config_store.load().await.unwrap();
        assert_eq!(loaded.core.repository_format_version, 2);
        assert_eq!(loaded.user.name, "Test User");
        assert_eq!(loaded.user.email, "test@example.com");
    }

    #[tokio::test]
    async fn test_config_get_set() {
        let config_store = setup_config().await;
        
        config_store.set("user.name", "John Doe").await.unwrap();
        config_store.set("user.email", "john@example.com").await.unwrap();
        
        let name = config_store.get("user.name").await.unwrap();
        assert_eq!(name, "John Doe");
        
        let email = config_store.get("user.email").await.unwrap();
        assert_eq!(email, "john@example.com");
    }

    #[tokio::test]
    async fn test_config_get_not_found() {
        let config_store = setup_config().await;
        
        let result = config_store.get("nonexistent.key").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), StorageError::ConfigNotFound { .. }));
    }

    #[tokio::test]
    async fn test_config_nested_values() {
        let config_store = setup_config().await;
        
        let mut config = ChitaConfig::default();
        config.network.listen_addr = Some("127.0.0.1:8080".to_string());
        config.network.bootstrap_peers = vec!["peer1".to_string(), "peer2".to_string()];
        
        config_store.save(&config).await.unwrap();
        
        let loaded = config_store.load().await.unwrap();
        assert_eq!(loaded.network.listen_addr, Some("127.0.0.1:8080".to_string()));
        assert_eq!(loaded.network.bootstrap_peers, vec!["peer1", "peer2"]);
    }
}