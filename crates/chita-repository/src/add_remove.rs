//! Add and remove operations for staging files.

use chita_core::ids::BlobId;
use chita_core::traits::{ObjectKind, Storage};
use chita_protocol::objects::FileMode;
use chita_storage::index::IndexOps;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;
use walkdir::WalkDir;

use crate::chitaignore::ChitaIgnore;
use crate::error::{RepositoryError, Result};

/// Options for add operation.
#[derive(Clone, Debug, Default)]
pub struct AddOptions {
    /// Recursively add directories
    pub recursive: bool,
    /// Update only existing index entries
    pub update: bool,
    /// Add all modified/deleted files
    pub all: bool,
}

/// Options for remove operation.
#[derive(Clone, Debug, Default)]
pub struct RemoveOptions {
    /// Recursively remove directories
    pub recursive: bool,
    /// Remove from index only (keep file in worktree)
    pub cached: bool,
}

/// Add files to the index.
pub async fn add_files(
    storage: Arc<dyn Storage>,
    index: Arc<dyn IndexOps>,
    repository_root: &Path,
    paths: &[PathBuf],
    options: AddOptions,
) -> Result<()> {
    if options.all {
        // Add all modified and deleted files
        add_all(storage, index, repository_root).await?;
        return Ok(());
    }

    let ignore = ChitaIgnore::load(repository_root)?;
    let tracked_paths: std::collections::HashSet<String> = index
        .list()
        .await?
        .into_iter()
        .map(|e| e.path)
        .collect();

    for path in paths {
        add_path(
            storage.clone(),
            index.clone(),
            repository_root,
            path,
            options.recursive,
            options.update,
            &ignore,
            &tracked_paths,
            true,
        )
        .await?;
    }

    Ok(())
}

/// Add a single path (file or directory).
async fn add_path(
    storage: Arc<dyn Storage>,
    index: Arc<dyn IndexOps>,
    repository_root: &Path,
    path: &Path,
    recursive: bool,
    update: bool,
    ignore: &ChitaIgnore,
    tracked_paths: &std::collections::HashSet<String>,
    explicit: bool,
) -> Result<()> {
    let path_str = path.to_string_lossy().to_string();

    if path.is_dir() {
        if !recursive {
            return Err(RepositoryError::InvalidObject {
                details: format!("'{}' is a directory (use -r for recursive)", path_str),
            });
        }

        let relative_dir = path.strip_prefix(repository_root).map_err(|_| {
            RepositoryError::InvalidObject {
                details: format!("Path '{}' is outside repository", path_str),
            }
        })?;
        if !relative_dir.as_os_str().is_empty()
            && ignore.is_ignored(relative_dir, true)
            && explicit
        {
            return Err(RepositoryError::InvalidObject {
                details: format!(
                    "path '{}' is ignored by {} (use a more specific path if intended)",
                    relative_dir.to_string_lossy().replace('\\', "/"),
                    ChitaIgnore::FILE_NAME
                ),
            });
        }

        // Walk directory recursively, pruning ignored directories.
        let walker = WalkDir::new(path).into_iter().filter_entry(|entry| {
            let entry_path = entry.path();
            if entry_path
                .components()
                .any(|component| component.as_os_str() == ".chita")
            {
                return false;
            }
            if entry_path == path {
                return true;
            }
            let Ok(relative) = entry_path.strip_prefix(repository_root) else {
                return true;
            };
            if relative.as_os_str().is_empty() {
                return true;
            }
            if entry.file_type().is_dir() {
                if ignore.is_ignored(relative, true) {
                    let rel = relative.to_string_lossy().replace('\\', "/");
                    let prefix = format!("{rel}/");
                    let has_tracked_inside = tracked_paths.iter().any(|p| p.starts_with(&prefix));
                    return has_tracked_inside;
                }
            }
            true
        });

        for entry in walker {
            let entry = entry.map_err(|e| RepositoryError::Io {
                details: e.to_string(),
            })?;
            let entry_path = entry.path();

            if entry_path.is_dir() {
                continue;
            }

            if entry_path.is_file() {
                let relative = entry_path.strip_prefix(repository_root).map_err(|_| {
                    RepositoryError::InvalidObject {
                        details: format!("Path '{}' is outside repository", path_str),
                    }
                })?;
                if relative.as_os_str().is_empty() {
                    continue;
                }
                let rel = relative.to_string_lossy().replace('\\', "/");
                if ignore.is_ignored(relative, false) && !tracked_paths.contains(&rel) {
                    // Silently skip ignored untracked files discovered during directory walk.
                    continue;
                }
                add_file(
                    storage.clone(),
                    index.clone(),
                    repository_root,
                    relative,
                )
                .await?;
            }
        }
    } else if path.is_file() {
        // Get relative path from repo root
        let relative = path.strip_prefix(repository_root).map_err(|_| {
            RepositoryError::InvalidObject {
                details: format!("Path '{}' is outside repository", path_str),
            }
        })?;

        if explicit && ignore.is_ignored(relative, false) {
            let tracked = index.get(relative.to_string_lossy().replace('\\', "/").as_str()).await?.is_some();
            if !tracked {
                return Err(RepositoryError::InvalidObject {
                    details: format!(
                        "path '{}' is ignored by {}",
                        relative.to_string_lossy().replace('\\', "/"),
                        ChitaIgnore::FILE_NAME
                    ),
                });
            }
        }

        add_file(storage, index, repository_root, relative).await?;
    } else {
        // File doesn't exist - could be a deletion
        if update {
            // In update mode, remove from index if file is deleted
            let relative = path.strip_prefix(repository_root).map_err(|_| {
                RepositoryError::InvalidObject {
                    details: format!("Path '{}' is outside repository", path_str),
                }
            })?;
            index
                .remove(relative.to_string_lossy().as_ref())
                .await?;
        } else {
            return Err(RepositoryError::Io {
                details: format!("Path '{}' does not exist", path_str),
            });
        }
    }

    Ok(())
}

/// Add a single file to the index.
async fn add_file(
    storage: Arc<dyn Storage>,
    index: Arc<dyn IndexOps>,
    repository_root: &Path,
    relative_path: &Path,
) -> Result<()> {
    let path_str = relative_path.to_string_lossy().replace('\\', "/");
    
    // Read file content
    let full_path = repository_root.join(relative_path);
    let content = fs::read(&full_path).await
        .map_err(|e| RepositoryError::Io { details: format!("Failed to read '{}': {}", path_str, e) })?;
    
    // Compute BlobId
    let blob_id = BlobId::from_data(&content);
    
    // Store blob in object store
    storage.object_store().put(ObjectKind::Blob, &content).await?;
    
    // Determine file mode
    let metadata = fs::metadata(&full_path).await
        .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
    
    let mode = if metadata.permissions().readonly() {
        FileMode::Regular
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.mode() & 0o111 != 0 {
                FileMode::Executable
            } else {
                FileMode::Regular
            }
        }
        #[cfg(not(unix))]
        {
            FileMode::Regular
        }
    };
    
    // Add to index (stage=0 for normal add)
    index.add(&path_str, blob_id.into(), mode).await?;
    
    Ok(())
}

/// Add all modified and deleted files.
async fn add_all(
    storage: Arc<dyn Storage>,
    index: Arc<dyn IndexOps>,
    repository_root: &Path,
) -> Result<()> {
    // Get all index entries
    let entries = index.list().await?;
    
    for entry in entries {
        let full_path = repository_root.join(&entry.path);
        
        if full_path.exists() {
            // File exists - check if modified
            let content = fs::read(&full_path).await
                .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
            let blob_id = BlobId::from_data(&content);
            
            if blob_id != BlobId::from(entry.object_id) {
                // Modified - re-add
                add_file(storage.clone(), index.clone(), repository_root, Path::new(&entry.path)).await?;
            }
        } else {
            // File deleted - remove from index
            index.remove(&entry.path).await?;
        }
    }
    
    Ok(())
}

/// Remove files from the index.
pub async fn remove_files(
    index: Arc<dyn IndexOps>,
    paths: &[PathBuf],
    options: RemoveOptions,
) -> Result<()> {
    for path in paths {
        remove_path(index.clone(), path, options.recursive).await?;
    }
    
    Ok(())
}

/// Remove a single path from index.
async fn remove_path(
    index: Arc<dyn IndexOps>,
    path: &Path,
    recursive: bool,
) -> Result<()> {
    let path_str = path.to_string_lossy().replace('\\', "/");
    
    // Check if path exists in index
    let entries = index.list().await?;
    
    if recursive {
        // Remove all entries under this path prefix
        let prefix = if path_str.ends_with('/') {
            path_str.clone()
        } else {
            format!("{}/", path_str)
        };
        
        let mut removed = false;
        for entry in entries {
            if entry.path == path_str || entry.path.starts_with(&prefix) {
                index.remove(&entry.path).await?;
                removed = true;
            }
        }
        
        if !removed {
            return Err(RepositoryError::InvalidObject { 
                details: format!("Path '{}' not in index", path_str) 
            });
        }
    } else {
        // Remove exact path
        let exists = entries.iter().any(|e| e.path == path_str);
        if !exists {
            return Err(RepositoryError::InvalidObject { 
                details: format!("Path '{}' not in index", path_str) 
            });
        }
        
        index.remove(&path_str).await?;
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    
    use chita_core::traits::Storage;
    use chita_protocol::objects::FileMode;
    use chita_storage::FsStorage;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio::fs;
    
    async fn setup_repo() -> (tempfile::TempDir, Arc<FsStorage>, Arc<dyn IndexOps>, PathBuf) {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        let repo_path = temp_dir.path().to_path_buf();
        let storage = Arc::new(
            FsStorage::create(repo_path.join(".chita"), config)
                .await
                .unwrap(),
        );
        let index: Arc<dyn IndexOps> = storage.index_handle();
        (temp_dir, storage, index, repo_path)
    }
    
    #[tokio::test]
    async fn test_add_single_file() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Create a file
        let file_path = repo_path.join("test.txt");
        fs::write(&file_path, b"hello world").await.unwrap();
        
        // Add to index
        add_files(storage.clone(), index.clone(), &repo_path, &[file_path], AddOptions::default()).await.unwrap();
        
        // Verify in index
        let entry = index.get("test.txt").await.unwrap().unwrap();
        assert_eq!(entry.path, "test.txt");
        assert_eq!(entry.mode, FileMode::Regular);
        assert_eq!(entry.stage, 0);
    }
    
    #[tokio::test]
    async fn test_add_computes_correct_blob_id() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Create a file with known content
        let content = b"test content for blob";
        let file_path = repo_path.join("test.txt");
        fs::write(&file_path, content).await.unwrap();
        
        // Expected blob ID
        let expected_blob_id = BlobId::from_data(content);
        
        add_files(storage.clone(), index.clone(), &repo_path, &[file_path], AddOptions::default()).await.unwrap();
        
        let entry = index.get("test.txt").await.unwrap().unwrap();
        assert_eq!(entry.object_id, expected_blob_id.into());
        let stored = storage.object_store().get(&entry.object_id).await.unwrap().unwrap();
        assert_eq!(stored, content);
    }
    
    #[tokio::test]
    async fn test_add_recursive_directory() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Create directory structure
        fs::create_dir_all(repo_path.join("dir/subdir")).await.unwrap();
        fs::write(repo_path.join("dir/file1.txt"), b"file1").await.unwrap();
        fs::write(repo_path.join("dir/subdir/file2.txt"), b"file2").await.unwrap();
        fs::write(repo_path.join("dir/subdir/file3.txt"), b"file3").await.unwrap();
        
        // Add directory recursively
        add_files(
            storage.clone(), 
            index.clone(), 
            &repo_path,
            &[repo_path.join("dir")], 
            AddOptions { recursive: true, ..Default::default() }
        ).await.unwrap();
        
        // Verify all files added
        let entries = index.list().await.unwrap();
        assert_eq!(entries.len(), 3);
        
        let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
        assert!(paths.contains(&"dir/file1.txt".to_string()));
        assert!(paths.contains(&"dir/subdir/file2.txt".to_string()));
        assert!(paths.contains(&"dir/subdir/file3.txt".to_string()));
    }
    
    #[tokio::test]
    async fn test_add_directory_without_recursive_fails() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        fs::create_dir(repo_path.join("dir")).await.unwrap();
        
        let result = add_files(
            storage.clone(), 
            index.clone(), 
            &repo_path,
            &[repo_path.join("dir")], 
            AddOptions::default()
        ).await;
        
        assert!(result.is_err());
    }
    
    #[tokio::test]
    async fn test_remove_file() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Add file first
        fs::write(repo_path.join("test.txt"), b"content").await.unwrap();
        add_files(storage.clone(), index.clone(), &repo_path, &[repo_path.join("test.txt")], AddOptions::default()).await.unwrap();
        
        // Verify added
        assert!(index.get("test.txt").await.unwrap().is_some());
        
        // Remove from index
        remove_files(index.clone(), &[PathBuf::from("test.txt")], RemoveOptions::default()).await.unwrap();
        
        // Verify removed
        assert!(index.get("test.txt").await.unwrap().is_none());
    }
    
    #[tokio::test]
    async fn test_remove_recursive() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Add directory
        fs::create_dir_all(repo_path.join("dir/subdir")).await.unwrap();
        fs::write(repo_path.join("dir/file1.txt"), b"file1").await.unwrap();
        fs::write(repo_path.join("dir/subdir/file2.txt"), b"file2").await.unwrap();
        
        add_files(
            storage.clone(), 
            index.clone(), 
            &repo_path,
            &[repo_path.join("dir")],
            AddOptions { recursive: true, ..Default::default() }
        ).await.unwrap();
        
        // Verify added
        let entries = index.list().await.unwrap();
        assert_eq!(entries.len(), 2);
        
        // Remove directory recursively
        remove_files(
            index.clone(), 
            &[PathBuf::from("dir")],
            RemoveOptions { recursive: true, ..Default::default() }
        ).await.unwrap();
        
        // Verify all removed
        let entries = index.list().await.unwrap();
        assert_eq!(entries.len(), 0);
    }
    
    #[tokio::test]
    async fn test_remove_nonexistent_fails() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        let result = remove_files(index.clone(), &[repo_path.join("nonexistent.txt")], RemoveOptions::default()).await;
        
        assert!(result.is_err());
    }
    
    #[tokio::test]
    async fn test_add_all() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;
        
        // Add initial file
        fs::write(repo_path.join("file1.txt"), b"content1").await.unwrap();
        add_files(storage.clone(), index.clone(), &repo_path, &[repo_path.join("file1.txt")], AddOptions::default()).await.unwrap();
        
        // Modify file
        fs::write(repo_path.join("file1.txt"), b"modified content").await.unwrap();
        
        // Add new file
        fs::write(repo_path.join("file2.txt"), b"content2").await.unwrap();
        
        // add_all should pick up modifications
        // Note: current implementation only checks index entries, not untracked files
        add_all(storage.clone(), index.clone(), &repo_path).await.unwrap();
        
        // file1.txt should be updated
        let entry = index.get("file1.txt").await.unwrap().unwrap();
        let new_blob_id = chita_core::ids::BlobId::from_data(b"modified content");
        assert_eq!(entry.object_id, new_blob_id.into());
    }

    #[tokio::test]
    async fn test_add_recursive_respects_chitaignore() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;

        fs::write(repo_path.join(".chitaignore"), "node_modules/\n*.log\n").await.unwrap();
        fs::create_dir_all(repo_path.join("node_modules/pkg")).await.unwrap();
        fs::write(repo_path.join("node_modules/pkg/index.js"), b"console.log('hi')").await.unwrap();
        fs::write(repo_path.join("debug.log"), b"noise").await.unwrap();
        fs::write(repo_path.join("app.txt"), b"keep me").await.unwrap();

        add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.clone()],
            AddOptions { recursive: true, ..Default::default() },
        )
        .await
        .unwrap();

        let entries = index.list().await.unwrap();
        let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
        assert!(paths.contains(&"app.txt".to_string()));
        assert!(paths.contains(&".chitaignore".to_string()));
        assert!(!paths.iter().any(|p| p.starts_with("node_modules/")));
        assert!(!paths.contains(&"debug.log".to_string()));
    }

    #[tokio::test]
    async fn test_add_explicit_ignored_file_fails() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;

        fs::write(repo_path.join(".chitaignore"), "*.log\n").await.unwrap();
        fs::write(repo_path.join("debug.log"), b"noise").await.unwrap();

        let result = add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.join("debug.log")],
            AddOptions::default(),
        )
        .await;

        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("ignored"));
    }

    #[tokio::test]
    async fn test_add_explicit_ignored_file_already_tracked_succeeds() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;

        // Track file first (no ignore yet).
        fs::write(repo_path.join("debug.log"), b"v1").await.unwrap();
        add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.join("debug.log")],
            AddOptions::default(),
        )
        .await
        .unwrap();

        // Now ignore it, modify it, and add again: should succeed because it's already tracked.
        fs::write(repo_path.join(".chitaignore"), "*.log\n").await.unwrap();
        fs::write(repo_path.join("debug.log"), b"v2").await.unwrap();
        let result = add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.join("debug.log")],
            AddOptions::default(),
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_add_recursive_includes_tracked_file_inside_ignored_dir() {
        let (_temp_dir, storage, index, repo_path) = setup_repo().await;

        // Track a file inside a dir, then ignore that dir and modify the file.
        fs::create_dir_all(repo_path.join("ignored_dir")).await.unwrap();
        fs::write(repo_path.join("ignored_dir/keep.txt"), b"v1").await.unwrap();
        add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.join("ignored_dir")],
            AddOptions { recursive: true, ..Default::default() },
        )
        .await
        .unwrap();

        fs::write(repo_path.join(".chitaignore"), "ignored_dir/\n").await.unwrap();
        fs::write(repo_path.join("ignored_dir/keep.txt"), b"v2").await.unwrap();

        // Recursive add from root should still update the tracked file.
        add_files(
            storage.clone(),
            index.clone(),
            &repo_path,
            &[repo_path.clone()],
            AddOptions { recursive: true, ..Default::default() },
        )
        .await
        .unwrap();

        let entry = index.get("ignored_dir/keep.txt").await.unwrap().unwrap();
        let expected = chita_core::ids::BlobId::from_data(b"v2");
        assert_eq!(entry.object_id, expected.into());
    }
}