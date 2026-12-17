//! Storage error types.

use chita_core::error::ChitaError;
use thiserror::Error;

/// Result type for storage operations.
pub type Result<T> = std::result::Result<T, StorageError>;

/// Errors that can occur during storage operations.
#[derive(Debug, Error)]
pub enum StorageError {
    /// Migration failed to apply or rollback.
    #[error("Migration {version} failed: {source}")]
    MigrationFailed {
        version: u32,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Database is locked (busy_timeout exceeded).
    #[error("Database locked: {0}")]
    DatabaseLocked(String),

    /// Unique constraint violation.
    #[error("Constraint violation on {constraint}: {details}")]
    ConstraintViolation {
        constraint: String,
        details: String,
    },

    /// I/O error with path context.
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    /// Configuration key not found in database.
    #[error("Config not found: {key}")]
    ConfigNotFound { key: String },

    /// SQL error from sqlx.
    #[error("SQL error: {0}")]
    Sql(#[from] sqlx::Error),

    /// Chita core error.
    #[error("Core error: {0}")]
    Core(#[from] ChitaError),

    /// Generic anyhow error.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl StorageError {
    /// Create a MigrationFailed error with version and message.
    pub fn migration_failed(version: u32, msg: impl Into<String>) -> Self {
        Self::MigrationFailed {
            version,
            source: Box::new(std::io::Error::other(msg.into())),
        }
    }

    /// Create a DatabaseLocked error.
    pub fn database_locked(msg: impl Into<String>) -> Self {
        Self::DatabaseLocked(msg.into())
    }

    /// Create a ConstraintViolation error.
    pub fn constraint_violation(constraint: impl Into<String>, details: impl Into<String>) -> Self {
        Self::ConstraintViolation {
            constraint: constraint.into(),
            details: details.into(),
        }
    }

    /// Create an Io error with path context.
    pub fn io(path: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    /// Create a ConfigNotFound error.
    pub fn config_not_found(key: impl Into<String>) -> Self {
        Self::ConfigNotFound { key: key.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_storage_error_migration_failed() {
        let err = StorageError::migration_failed(1, "test error");
        assert!(err.to_string().contains("Migration 1 failed"));
    }

    #[test]
    fn test_storage_error_database_locked() {
        let err = StorageError::database_locked("timeout");
        assert!(err.to_string().contains("Database locked"));
    }

    #[test]
    fn test_storage_error_constraint_violation() {
        let err = StorageError::constraint_violation("unique_refs", "duplicate ref");
        assert!(err.to_string().contains("Constraint violation"));
    }

    #[test]
    fn test_storage_error_io() {
        let err = StorageError::io("/path/to/file", std::io::Error::new(std::io::ErrorKind::NotFound, "not found"));
        assert!(err.to_string().contains("I/O error"));
    }

    #[test]
    fn test_storage_error_config_not_found() {
        let err = StorageError::config_not_found("user.name");
        assert!(err.to_string().contains("Config not found"));
    }
}