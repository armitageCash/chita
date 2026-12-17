//! Storage traits re-exported and extended.

use chita_core::traits::ObjectStore;
use chita_core::config::ChitaConfig;
use chita_core::ids::ObjectId;
use crate::error::Result;

use crate::index::{IndexEntry, StatusResult, WorktreeScanner};
use std::future::Future;
use std::pin::Pin;

/// Extended Index trait for staging area operations.
#[async_trait::async_trait]
pub trait Index: Send + Sync {
    /// Add or update an entry in the index.
    async fn add(&self, path: &str, object_id: ObjectId, mode: chita_protocol::objects::FileMode) -> Result<()>;
    
    /// Remove an entry from the index.
    async fn remove(&self, path: &str) -> Result<()>;
    
    /// Get an entry by path.
    async fn get(&self, path: &str) -> Result<Option<IndexEntry>>;
    
    /// List all index entries.
    async fn list(&self) -> Result<Vec<IndexEntry>>;
    
    /// Clear all index entries.
    async fn clear(&self) -> Result<()>;
    
    /// Compute status by comparing index with working tree.
    async fn status(&self, worktree: &dyn WorktreeScanner) -> Result<StatusResult>;
}

/// Extended Storage trait combining object store, index, and config.
#[async_trait::async_trait]
pub trait Storage: Send + Sync {
    /// Get the object store.
    fn object_store(&self) -> &dyn ObjectStore;
    
    /// Get the index.
    fn index(&self) -> &dyn Index;
    
    /// Get the configuration.
    fn config(&self) -> ChitaConfig;
    
    /// Execute a transaction atomically.
    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a> FnOnce(
                &'a mut crate::transaction::Transaction<'_>,
            ) -> Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>
            + Send,
        T: Send,
        Self: Sized;
}

/// Re-export core traits
pub use chita_core::traits::{ObjectKind, ObjectStore as CoreObjectStore};