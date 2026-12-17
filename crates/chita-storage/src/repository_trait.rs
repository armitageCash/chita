//! Repository trait and implementation.

use chita_core::config::ChitaConfig;
use std::path::Path;

use crate::error::Result;
use crate::storage::FsStorage;
use crate::traits::Storage as StorageTrait;

/// Repository trait for high-level repository operations.
pub trait Repository: Send + Sync {
    /// Initialize a new repository.
    fn init(path: impl AsRef<Path> + Send, config: ChitaConfig) -> impl std::future::Future<Output = Result<Self>> + Send where Self: Sized;
    
    /// Open an existing repository.
    fn open(path: impl AsRef<Path> + Send) -> impl std::future::Future<Output = Result<Self>> + Send where Self: Sized;
    
    /// Get the repository path.
    fn path(&self) -> &Path;
    
    /// Get the repository configuration.
    fn config(&self) -> ChitaConfig;
    
    /// Get the storage.
    fn storage(&self) -> &dyn crate::traits::Storage;
}

/// Concrete repository implementation using FsStorage.
pub struct FsRepository {
    storage: FsStorage,
    path: std::path::PathBuf,
}

impl FsRepository {
    /// Create a new FsRepository.
    pub async fn new(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let storage = FsStorage::create(&path, config).await?;
        Ok(Self { storage, path })
    }
    
    /// Open an existing FsRepository.
    pub async fn open_existing(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let storage = FsStorage::open(&path).await?;
        Ok(Self { storage, path })
    }
}

impl Repository for FsRepository {
    async fn init(path: impl AsRef<Path> + Send, config: ChitaConfig) -> Result<Self> {
        Self::new(path, config).await
    }
    
    async fn open(path: impl AsRef<Path> + Send) -> Result<Self> {
        Self::open_existing(path).await
    }
    
    fn path(&self) -> &Path {
        &self.path
    }
    
    fn config(&self) -> ChitaConfig {
        self.storage.config()
    }
    
    fn storage(&self) -> &dyn crate::traits::Storage {
        &self.storage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_repository_init() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let repo = FsRepository::init(temp_dir.path(), config).await.unwrap();
        
        assert_eq!(repo.path(), temp_dir.path());
        assert_eq!(repo.config().core.repository_format_version, 1);
    }

    #[tokio::test]
    async fn test_repository_open() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        FsRepository::init(temp_dir.path(), config).await.unwrap();
        let repo = FsRepository::open(temp_dir.path()).await.unwrap();
        
        assert_eq!(repo.path(), temp_dir.path());
    }

    #[tokio::test]
    async fn test_repository_storage_access() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let repo = FsRepository::init(temp_dir.path(), config).await.unwrap();
        
        let storage = repo.storage();
        let _ = storage.object_store();
        let _ = storage.index();
        let _ = storage.config();
    }
}