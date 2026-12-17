//! Atomic file write operations.

use std::path::Path;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use chita_core::error::{ChitaError, Result};

/// Write data atomically by writing to a temporary file then renaming.
pub async fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let temp_path = path.with_extension("tmp");
    
    // Write to temp file
    let mut file = fs::File::create(&temp_path).await.map_err(ChitaError::Io)?;
    file.write_all(data).await.map_err(ChitaError::Io)?;
    file.flush().await.map_err(ChitaError::Io)?;
    file.sync_all().await.map_err(ChitaError::Io)?;
    
    // Atomic rename
    fs::rename(&temp_path, path).await.map_err(ChitaError::Io)?;
    
    Ok(())
}

/// Write data atomically using a provided temp file name.
pub async fn write_atomic_with_temp(path: &Path, temp_path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::File::create(temp_path).await.map_err(ChitaError::Io)?;
    file.write_all(data).await.map_err(ChitaError::Io)?;
    file.flush().await.map_err(ChitaError::Io)?;
    file.sync_all().await.map_err(ChitaError::Io)?;
    
    fs::rename(temp_path, path).await.map_err(ChitaError::Io)?;
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_write_atomic() {
        let temp_dir = tempdir().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        
        write_atomic(&file_path, b"hello world").await.unwrap();
        
        let content = std::fs::read(&file_path).unwrap();
        assert_eq!(content, b"hello world");
    }

    #[tokio::test]
    async fn test_write_atomic_overwrite() {
        let temp_dir = tempdir().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        
        write_atomic(&file_path, b"first").await.unwrap();
        write_atomic(&file_path, b"second").await.unwrap();
        
        let content = std::fs::read(&file_path).unwrap();
        assert_eq!(content, b"second");
    }

    #[tokio::test]
    async fn test_write_atomic_creates_parent_dirs() {
        let temp_dir = tempdir().unwrap();
        let file_path = temp_dir.path().join("subdir").join("test.txt");
        
        // This should fail because parent doesn't exist
        let result = write_atomic(&file_path, b"test").await;
        assert!(result.is_err());
    }
}