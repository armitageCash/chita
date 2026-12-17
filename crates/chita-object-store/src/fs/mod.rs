//! Filesystem-backed object store implementation.

pub mod layout;
pub mod atomic;

use std::path::PathBuf;
use chita_core::ids::ObjectId;
use chita_core::traits::ObjectKind;
use chita_core::error::{ChitaError, Result};

/// Filesystem-backed object store with sharded directory layout.
pub struct FsObjectStore {
    root: PathBuf,
}

impl FsObjectStore {
    /// Create a new FsObjectStore at the given root path.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Get the root path of the object store.
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    /// Get an object and its kind by ID.
    pub async fn get_with_kind(&self, id: &ObjectId) -> Result<Option<(ObjectKind, Vec<u8>)>> {
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = layout::object_path(&self.root, kind, id);
            if path.exists() {
                let data = tokio::fs::read(&path).await.map_err(ChitaError::Io)?;
                return Ok(Some((kind, data)));
            }
        }
        Ok(None)
    }
}

#[async_trait::async_trait]
impl chita_core::traits::ObjectStore for FsObjectStore {
    async fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId> {
        let id = crate::compute_object_id(kind, data);
        let path = layout::object_path(&self.root, kind, &id);
        
        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(ChitaError::Io)?;
        }
        
        // Atomic write: write to temp file then rename
        atomic::write_atomic(&path, data).await?;
        
        Ok(id)
    }

    async fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        // We need to search all kind directories for the object
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = layout::object_path(&self.root, kind, id);
            if path.exists() {
                let data = tokio::fs::read(&path).await.map_err(ChitaError::Io)?;
                return Ok(Some(data));
            }
        }
        Ok(None)
    }

    async fn has(&self, id: &ObjectId) -> Result<bool> {
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = layout::object_path(&self.root, kind, id);
            if path.exists() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn delete(&self, id: &ObjectId) -> Result<()> {
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = layout::object_path(&self.root, kind, id);
            if path.exists() {
                std::fs::remove_file(&path).map_err(ChitaError::Io)?;
                return Ok(());
            }
        }
        Ok(())
    }

    async fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>> {
        let mut results = Vec::new();
        let prefix_str = std::str::from_utf8(prefix).map_err(|_| ChitaError::InvalidObject("Invalid UTF-8 prefix".to_string()))?;
        
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let kind_dir = self.root.join(kind.as_str());
            if !kind_dir.exists() {
                continue;
            }
            
            // Walk the sharded directories
            let mut entries = tokio::fs::read_dir(&kind_dir).await.map_err(ChitaError::Io)?;
            while let Some(entry) = entries.next_entry().await.map_err(ChitaError::Io)? {
                let path = entry.path();
                if path.is_dir() {
                    let mut sub_entries = tokio::fs::read_dir(&path).await.map_err(ChitaError::Io)?;
                    while let Some(sub_entry) = sub_entries.next_entry().await.map_err(ChitaError::Io)? {
                        let file_name = sub_entry.file_name();
                        let file_name_str = file_name.to_string_lossy();
                        
                        // Check if the full ID (shard + rest) matches prefix
                        let full_id = format!("{}{}", path.file_name().unwrap().to_string_lossy(), file_name_str);
                        if full_id.starts_with(&prefix_str) {
                            if let Ok(id) = ObjectId::from_hex(&full_id) {
                                results.push(id);
                            }
                        }
                    }
                }
            }
        }
        
        results.sort();
        results.dedup();
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::traits::{ObjectKind, ObjectStore};
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_fs_object_store_put_get() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        let data = b"hello world";
        let id = store.put(ObjectKind::Blob, data).await.unwrap();
        
        let retrieved = store.get(&id).await.unwrap();
        assert_eq!(retrieved, Some(data.to_vec()));
    }

    #[tokio::test]
    async fn test_fs_object_store_has() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        let data = b"test data";
        let id = store.put(ObjectKind::Blob, data).await.unwrap();
        
        assert!(store.has(&id).await.unwrap());
        
        // Non-existent object
        let fake_id = ObjectId::from_bytes([0x42; 32]);
        assert!(!store.has(&fake_id).await.unwrap());
    }

    #[tokio::test]
    async fn test_fs_object_store_delete() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        let data = b"delete me";
        let id = store.put(ObjectKind::Blob, data).await.unwrap();
        
        assert!(store.has(&id).await.unwrap());
        store.delete(&id).await.unwrap();
        assert!(!store.has(&id).await.unwrap());
    }

    #[tokio::test]
    async fn test_fs_object_store_sharded_layout() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        // Put an object and verify it's in the right sharded location
        let data = b"sharded test";
        let id = store.put(ObjectKind::Blob, data).await.unwrap();
        let id_hex = id.to_hex();
        
        // Check the file exists at the expected sharded path
        let expected_path = temp_dir.path()
            .join("blob")
            .join(&id_hex[..2])
            .join(&id_hex[2..]);
        
        assert!(expected_path.exists(), "Object should be at sharded path: {:?}", expected_path);
    }

    #[tokio::test]
    async fn test_fs_object_store_list_prefix() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        // Add some objects
        let data1 = b"object 1";
        let data2 = b"object 2";
        let data3 = b"object 3";
        
        let id1 = store.put(ObjectKind::Blob, data1).await.unwrap();
        let _id2 = store.put(ObjectKind::Blob, data2).await.unwrap();
        let id3 = store.put(ObjectKind::Tree, data3).await.unwrap(); // Different kind
        
        // List with prefix matching first two chars of id1
        let id_hex = id1.to_hex();
        let prefix = &id_hex.as_bytes()[..2];
        let results = store.list(prefix).await.unwrap();
        
        // Should find id1 (and maybe id2 if they share prefix)
        assert!(results.contains(&id1));
        
        // Should not contain tree object
        assert!(!results.contains(&id3));
    }

    #[tokio::test]
    async fn test_fs_object_store_different_kinds_same_data() {
        let temp_dir = tempdir().unwrap();
        let store = FsObjectStore::new(temp_dir.path());
        
        let data = b"same content";
        
        let blob_id = store.put(ObjectKind::Blob, data).await.unwrap();
        let commit_id = store.put(ObjectKind::Commit, data).await.unwrap();
        
        // Should have different IDs due to domain separation
        assert_ne!(blob_id, commit_id);
        
        // Both should be retrievable
        assert_eq!(store.get(&blob_id).await.unwrap(), Some(data.to_vec()));
        assert_eq!(store.get(&commit_id).await.unwrap(), Some(data.to_vec()));
    }
}