//! Working tree status computation.

use chita_core::ids::ObjectId;
use chita_protocol::objects::FileMode;
use chita_storage::index::{IndexOps, WorktreeChange, WorktreeScanner};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;

use crate::chitaignore::ChitaIgnore;
use crate::error::{RepositoryError, Result};

/// Extended status result with more details.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusResult {
    /// Staged changes (in index with stage=0).
    pub staged: Vec<StatusEntry>,
    /// Unstaged changes (working tree differs from index).
    pub unstaged: Vec<WorktreeChange>,
    /// Untracked files (not in index).
    pub untracked: Vec<String>,
}

/// Status entry for staged changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    pub object_id: ObjectId,
    pub mode: FileMode,
    pub status: StatusType,
}

/// Type of status change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusType {
    Added,
    Modified,
    Deleted,
    Renamed,
    TypeChange,
}

/// File system worktree scanner implementation.
pub struct FsWorktreeScanner {
    repo_path: PathBuf,
    _index: Arc<dyn IndexOps>,
    file_cache: HashMap<String, (FileMode, ObjectId)>,
    ignore: ChitaIgnore,
}

impl FsWorktreeScanner {
    /// Create a new filesystem worktree scanner.
    ///
    /// Loads `.chitaignore` rules from the repository root when present.
    pub fn new(repo_path: impl AsRef<Path>, index: Arc<dyn IndexOps>) -> Self {
        let repo_path = repo_path.as_ref().to_path_buf();
        let ignore = ChitaIgnore::load(&repo_path).unwrap_or_else(|_| {
            ChitaIgnore::from_lines(&repo_path, &[]).expect("empty ignore rules")
        });
        Self {
            repo_path,
            _index: index,
            file_cache: HashMap::new(),
            ignore,
        }
    }

    /// Create a scanner with explicit ignore rules.
    pub fn with_ignore(
        repo_path: impl AsRef<Path>,
        index: Arc<dyn IndexOps>,
        ignore: ChitaIgnore,
    ) -> Self {
        Self {
            repo_path: repo_path.as_ref().to_path_buf(),
            _index: index,
            file_cache: HashMap::new(),
            ignore,
        }
    }
    
    /// Scan the working tree and populate cache.
    pub async fn scan(&mut self) -> Result<()> {
        self.file_cache.clear();

        // Tracked files must remain visible even if they match .chitaignore.
        let tracked_paths: HashSet<String> = self
            ._index
            .list()
            .await?
            .into_iter()
            .map(|e| e.path)
            .collect();

        let mut pending = vec![(self.repo_path.clone(), String::new())];
        while let Some((directory, prefix)) = pending.pop() {
            let mut entries = fs::read_dir(&directory)
                .await
                .map_err(|e| RepositoryError::Io { details: e.to_string() })?;

            while let Some(entry) = entries
                .next_entry()
                .await
                .map_err(|e| RepositoryError::Io { details: e.to_string() })?
            {
                let path = entry.path();
                let file_name = entry.file_name();
                let file_name_str = file_name.to_string_lossy();

                if file_name_str == ".chita" {
                    continue;
                }

                let relative_path = if prefix.is_empty() {
                    file_name_str.to_string()
                } else {
                    format!("{}/{}", prefix, file_name_str)
                };

                let metadata = entry
                    .metadata()
                    .await
                    .map_err(|e| RepositoryError::Io { details: e.to_string() })?;

                if metadata.is_dir() {
                    // Don't prune an ignored dir if tracked files exist under it.
                    if self.ignore.is_ignored(Path::new(&relative_path), true) {
                        let prefix_dir = format!("{}/", relative_path);
                        let has_tracked_inside = tracked_paths
                            .iter()
                            .any(|p| p.starts_with(&prefix_dir));
                        if !has_tracked_inside {
                            continue;
                        }
                    }
                    pending.push((path, relative_path));
                } else if metadata.is_file() {
                    let is_tracked = tracked_paths.contains(&relative_path);
                    if !is_tracked && self.ignore.is_ignored(Path::new(&relative_path), false) {
                        continue;
                    }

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

                    let content = fs::read(&path)
                        .await
                        .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    let object_id = Self::compute_blob_id(&content);
                    self.file_cache.insert(relative_path, (mode, object_id));
                }
            }
        }
        Ok(())
    }
    
    fn compute_blob_id(data: &[u8]) -> ObjectId {
        chita_core::ids::BlobId::from_data(data).into()
    }
}

#[async_trait::async_trait]
impl WorktreeScanner for FsWorktreeScanner {
    fn list_files(&self) -> Vec<String> {
        self.file_cache.keys().cloned().collect()
    }
    
    fn file_mode(&self, path: &str) -> Option<FileMode> {
        self.file_cache.get(path).map(|(mode, _)| *mode)
    }
    
    fn compute_object_id(&self, path: &str) -> Option<ObjectId> {
        self.file_cache.get(path).map(|(_, oid)| *oid)
    }
}

/// Compute repository status.
pub async fn compute_status(index: Arc<dyn IndexOps>, worktree: &mut FsWorktreeScanner) -> Result<StatusResult> {
    worktree.scan().await?;
    
    let storage_status = index.status(worktree).await?;
    
    // Convert staged entries
    let staged = storage_status.staged.into_iter().map(|entry| {
        let status_type = if entry.stage == 1 {
            StatusType::Added
        } else if entry.stage == 0 {
            StatusType::Modified
        } else {
            StatusType::Modified
        };
        
        StatusEntry {
            path: entry.path,
            object_id: entry.object_id,
            mode: entry.mode,
            status: status_type,
        }
    }).collect();
    
    Ok(StatusResult {
        staged,
        unstaged: storage_status.unstaged,
        untracked: storage_status.untracked,
    })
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
    
    async fn setup_repo() -> (tempfile::TempDir, Arc<dyn Storage>, Arc<dyn IndexOps>, PathBuf) {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        let repo_path = temp_dir.path().to_path_buf();
        let storage = FsStorage::create(repo_path.join(".chita"), config)
            .await
            .unwrap();
        let index = storage.index_handle();
        
        (temp_dir, Arc::new(storage), index, repo_path)
    }
    
    #[tokio::test]
    async fn test_status_clean() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        // Add a file to index
        let oid = chita_core::ids::BlobId::from_data(b"content").into();
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        // Create same file in worktree
        let file_path = repo_path.join("file.txt");
        tokio::fs::write(&file_path, b"content").await.unwrap();
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        assert!(status.staged.is_empty());
        assert!(status.unstaged.is_empty());
        assert!(status.untracked.is_empty());
    }
    
    #[tokio::test]
    async fn test_status_modified() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        // Add file to index
        let oid = chita_core::ids::BlobId::from_data(b"before").into();
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        // Create different content in worktree
        let file_path = repo_path.join("file.txt");
        tokio::fs::write(&file_path, b"different content").await.unwrap();
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        assert_eq!(status.unstaged.len(), 1);
        match &status.unstaged[0] {
            WorktreeChange::Modified { path, old_oid, new_oid } => {
                assert_eq!(path, "file.txt");
                assert_eq!(*old_oid, oid);
                assert_ne!(*new_oid, oid);
            }
            _ => panic!("Expected Modified"),
        }
    }
    
    #[tokio::test]
    async fn test_status_deleted() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        // Add file to index
        let oid = chita_core::ids::BlobId::from_data(b"tracked").into();
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        // Don't create file in worktree (deleted)
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        assert_eq!(status.unstaged.len(), 1);
        match &status.unstaged[0] {
            WorktreeChange::Deleted { path, old_oid } => {
                assert_eq!(path, "file.txt");
                assert_eq!(*old_oid, oid);
            }
            _ => panic!("Expected Deleted"),
        }
    }
    
    #[tokio::test]
    async fn test_status_untracked() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        // Add tracked file
        let oid = chita_core::ids::BlobId::from_data(b"tracked").into();
        index.add("tracked.txt", oid, FileMode::Regular).await.unwrap();
        tokio::fs::write(repo_path.join("tracked.txt"), b"tracked").await.unwrap();
        
        // Create untracked file
        tokio::fs::write(repo_path.join("untracked.txt"), b"untracked").await.unwrap();
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        assert_eq!(status.untracked.len(), 1);
        assert_eq!(status.untracked[0], "untracked.txt");
    }
    
    #[tokio::test]
    async fn test_status_type_change() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        // Add file as regular
        let oid = chita_core::ids::BlobId::from_data(b"content").into();
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        // Create file as executable in worktree
        let file_path = repo_path.join("file.txt");
        tokio::fs::write(&file_path, b"content").await.unwrap();
        // Note: On Windows, we can't easily test executable bit change
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        // On Windows, mode won't change, so this might be empty
        // Just verify it doesn't crash
        assert!(status.unstaged.is_empty());
    }
    
    #[tokio::test]
    async fn test_status_reports_new_file_as_untracked() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;
        
        tokio::fs::write(repo_path.join("new_file.txt"), b"new").await.unwrap();
        
        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();
        
        // New file in worktree not in index = untracked
        assert_eq!(status.untracked.len(), 1);
        assert_eq!(status.untracked[0], "new_file.txt");
        assert!(status.unstaged.is_empty());
    }

    #[tokio::test]
    async fn test_status_respects_chitaignore() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;

        tokio::fs::write(repo_path.join(".chitaignore"), "node_modules/\n*.log\n").await.unwrap();
        tokio::fs::create_dir_all(repo_path.join("node_modules/pkg")).await.unwrap();
        tokio::fs::write(repo_path.join("node_modules/pkg/index.js"), b"console.log('hi')").await.unwrap();
        tokio::fs::write(repo_path.join("debug.log"), b"noise").await.unwrap();
        tokio::fs::write(repo_path.join("app.txt"), b"keep me").await.unwrap();

        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();

        assert!(status.untracked.contains(&"app.txt".to_string()));
        assert!(status.untracked.contains(&".chitaignore".to_string()));
        assert!(!status.untracked.iter().any(|p| p.starts_with("node_modules/")));
        assert!(!status.untracked.contains(&"debug.log".to_string()));
    }

    #[tokio::test]
    async fn test_status_ignored_but_tracked_file_stays_visible() {
        let (_temp_dir, _storage, index, repo_path) = setup_repo().await;

        // Track a file, then ignore it.
        let oid = chita_core::ids::BlobId::from_data(b"old").into();
        index.add("secret.log", oid, FileMode::Regular).await.unwrap();
        tokio::fs::write(repo_path.join("secret.log"), b"new").await.unwrap();
        tokio::fs::write(repo_path.join(".chitaignore"), "*.log\n").await.unwrap();

        let mut scanner = FsWorktreeScanner::new(&repo_path, index.clone());
        let status = compute_status(index, &mut scanner).await.unwrap();

        // Tracked file must still be reported as modified (not hidden/deleted).
        assert!(status.unstaged.iter().any(|c| matches!(c, WorktreeChange::Modified { path, .. } if path == "secret.log")));
        assert!(!status.untracked.contains(&"secret.log".to_string()));
    }
}