//! Log operations for traversing commit history.

use chita_core::ids::CommitId;
use chita_core::traits::Storage;
use chita_protocol::objects::Commit;
use chrono::{DateTime, Utc};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use crate::error::{RepositoryError, Result};

/// Options for filtering log output.
#[derive(Clone, Debug, Default)]
pub struct LogOptions {
    /// Maximum number of commits to return
    pub limit: Option<usize>,
    /// Only include commits after this date
    pub since: Option<DateTime<Utc>>,
    /// Only include commits before this date
    pub until: Option<DateTime<Utc>>,
    /// Filter by author name (substring match)
    pub author: Option<String>,
    /// Filter by paths that were modified
    pub path: Option<PathBuf>,
    /// Filter by commit message content (substring match)
    pub grep: Option<String>,
    /// Include all refs (not just current branch)
    pub all_refs: bool,
    /// Skip this many commits (for pagination)
    pub skip: usize,
}

/// Commit walker for traversing history.
pub struct LogWalker {
    storage: Arc<dyn Storage>,
    options: LogOptions,
    visited: HashSet<CommitId>,
    queue: VecDeque<CommitId>,
    count: usize,
}

impl LogWalker {
    /// Create a new log walker.
    pub fn new(storage: Arc<dyn Storage>, options: LogOptions) -> Self {
        Self {
            storage,
            options,
            visited: HashSet::new(),
            queue: VecDeque::new(),
            count: 0,
        }
    }
    
    /// Initialize the walker with starting commits.
    pub async fn init(&mut self) -> Result<()> {
        if self.options.all_refs {
            // Start from all branch heads
            let index = self.storage.index();
            let refs = index.list_refs("refs/heads/").await?;
            
            for ref_entry in refs {
                let commit_id = CommitId::from(ref_entry.target);
                if !self.visited.contains(&commit_id) {
                    self.queue.push_back(commit_id);
                }
            }
        } else {
            // Start from HEAD
            let head = self.storage.index().resolve_ref("HEAD").await?;
            if let Some(head_commit) = head {
                let commit_id = CommitId::from(head_commit);
                self.queue.push_back(commit_id);
            }
        }
        
        Ok(())
    }
    
    /// Get the next commit in the walk.
    pub async fn next(&mut self) -> Result<Option<Commit>> {
        // Check limit
        if let Some(limit) = self.options.limit {
            if self.count.saturating_sub(self.options.skip) >= limit {
                return Ok(None);
            }
        }
        
        while let Some(commit_id) = self.queue.pop_front() {
            // Skip if already visited
            if self.visited.contains(&commit_id) {
                continue;
            }
            self.visited.insert(commit_id);
            
            // Fetch commit
            let commit_data = self.storage.object_store().get(&commit_id.into()).await?
                .ok_or(RepositoryError::ObjectNotFound { id: commit_id.to_hex() })?;
            
            let commit: Commit = chita_protocol::from_cbor(&commit_data)?;
            
            // Apply filters
            if !self.matches_filters(&commit) {
                // Still enqueue parents
                for parent in commit.parent_ids() {
                    if !self.visited.contains(parent) {
                        self.queue.push_back(*parent);
                    }
                }
                continue;
            }
            
            // Check skip
            if self.count < self.options.skip {
                self.count += 1;
                // Enqueue parents
                for parent in commit.parent_ids() {
                    if !self.visited.contains(parent) {
                        self.queue.push_back(*parent);
                    }
                }
                continue;
            }
            
            // Enqueue parents for next iteration
            for parent in commit.parent_ids() {
                if !self.visited.contains(parent) {
                    self.queue.push_back(*parent);
                }
            }
            
            self.count += 1;
            return Ok(Some(commit));
        }
        
        Ok(None)
    }
    
    /// Check if commit matches all filters.
    fn matches_filters(&self, commit: &Commit) -> bool {
        // Since filter
        if let Some(since) = self.options.since {
            if commit.author().timestamp < since {
                return false;
            }
        }
        
        // Until filter
        if let Some(until) = self.options.until {
            if commit.author().timestamp > until {
                return false;
            }
        }
        
        // Author filter
        if let Some(author) = &self.options.author {
            if !commit.author().name.contains(author) && !commit.committer().name.contains(author) {
                return false;
            }
        }
        
        // Grep filter
        if let Some(grep) = &self.options.grep {
            if !commit.message().contains(grep) {
                return false;
            }
        }
        
        // Path filter - would need to check diff
        // For now, skip path filter as it requires tree diff
        if self.options.path.is_some() {
            // TODO: Implement path filter by checking if paths changed in commit
        }
        
        true
    }
    
    /// Collect all matching commits.
    pub async fn collect(mut self) -> Result<Vec<Commit>> {
        self.init().await?;
        let mut commits = Vec::new();
        
        while let Some(commit) = self.next().await? {
            commits.push(commit);
        }
        
        Ok(commits)
    }
}

/// Get commit log with options.
pub async fn log(storage: Arc<dyn Storage>, options: LogOptions) -> Result<Vec<Commit>> {
    let walker = LogWalker::new(storage, options);
    walker.collect().await
}

/// Show a single commit by ID.
pub async fn show_commit(storage: Arc<dyn Storage>, commit_id: CommitId) -> Result<Commit> {
    let commit_data = storage.object_store().get(&commit_id.into()).await?
        .ok_or(RepositoryError::ObjectNotFound { id: commit_id.to_hex() })?;
    
    let commit: Commit = chita_protocol::from_cbor(&commit_data)?;
    
    Ok(commit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use chita_core::crypto::AuthorInfo;
    use chita_core::ids::{CommitId, TreeId};
    use chita_core::traits::{Index, ObjectKind, Storage};
    use chita_protocol::objects::Commit;
    use chita_storage::FsStorage;
    use std::sync::Arc;
    use tempfile::tempdir;
    use chrono::{TimeZone, Utc};
    
    async fn setup_repo_with_history() -> (tempfile::TempDir, Arc<dyn Storage>, Vec<CommitId>) {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        let storage = FsStorage::create(temp_dir.path(), config).await.unwrap();
        let index = storage.index_handle();
        
        let mut commit_ids = Vec::new();
        let mut parent_ids = Vec::new();
        
        // Create 5 commits in a linear history
        for i in 0..5 {
            let content = format!("file{}", i).into_bytes();
            let blob_id = chita_core::ids::BlobId::from_data(&content);
            storage.object_store().put(ObjectKind::Blob, &content).await.unwrap();
            
            let tree_entry = chita_protocol::objects::TreeEntry::new(
                chita_protocol::objects::FileMode::Regular,
                format!("file{}", i),
                blob_id.into()
            ).unwrap();
            let tree = chita_protocol::objects::Tree::new(vec![tree_entry]);
            let tree_id = TreeId::from(
                storage
                    .object_store()
                    .put(ObjectKind::Tree, &chita_protocol::to_cbor(&tree).unwrap())
                    .await
                    .unwrap(),
            );
            
            let author = AuthorInfo {
                name: if i % 2 == 0 { "Alice".to_string() } else { "Bob".to_string() },
                email: "test@example.com".to_string(),
                timestamp: Utc.with_ymd_and_hms(2024, 1, 1 + i as u32, 10, 0, 0).unwrap(),
                tz_offset: 0,
            };
            
            let commit = Commit::new(
                tree_id,
                parent_ids.clone(),
                author.clone(),
                author,
                format!("Commit {}", i),
                None,
            );
            let commit_data = chita_protocol::to_cbor(&commit).unwrap();
            let commit_id = CommitId::from(
                storage
                    .object_store()
                    .put(ObjectKind::Commit, &commit_data)
                    .await
                    .unwrap(),
            );
            
            commit_ids.push(commit_id);
            parent_ids = vec![commit_id];
        }
        
        // Set up HEAD to point to latest commit
        index.set_symbolic_ref("HEAD", "refs/heads/main").await.unwrap();
        index.set_ref("refs/heads/main", commit_ids.last().unwrap().into()).await.unwrap();
        
        (temp_dir, Arc::new(storage), commit_ids)
    }
    
    #[tokio::test]
    async fn test_log_basic() {
        let (_temp_dir, storage, _commit_ids) = setup_repo_with_history().await;
        
        let commits = log(storage, LogOptions::default()).await.unwrap();
        
        // Should get all 5 commits in reverse chronological order (newest first)
        assert_eq!(commits.len(), 5);
        assert_eq!(commits[0].message(), "Commit 4");
        assert_eq!(commits[4].message(), "Commit 0");
    }
    
    #[tokio::test]
    async fn test_log_limit() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let commits = log(storage, LogOptions { limit: Some(2), ..Default::default() }).await.unwrap();
        
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message(), "Commit 4");
        assert_eq!(commits[1].message(), "Commit 3");
    }
    
    #[tokio::test]
    async fn test_log_since() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let since = Utc.with_ymd_and_hms(2024, 1, 4, 0, 0, 0).unwrap();
        let commits = log(storage, LogOptions { since: Some(since), ..Default::default() }).await.unwrap();
        
        // Should get commits 3 and 4 (Jan 4 and Jan 5)
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message(), "Commit 4");
        assert_eq!(commits[1].message(), "Commit 3");
    }
    
    #[tokio::test]
    async fn test_log_until() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let until = Utc.with_ymd_and_hms(2024, 1, 2, 23, 59, 59).unwrap();
        let commits = log(storage, LogOptions { until: Some(until), ..Default::default() }).await.unwrap();
        
        // Should get commits 0 and 1 (Jan 1 and Jan 2)
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message(), "Commit 1");
        assert_eq!(commits[1].message(), "Commit 0");
    }
    
    #[tokio::test]
    async fn test_log_author() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let commits = log(storage, LogOptions { author: Some("Alice".to_string()), ..Default::default() }).await.unwrap();
        
        // Alice authored commits 0, 2, 4
        assert_eq!(commits.len(), 3);
        for commit in commits {
            assert_eq!(commit.author().name, "Alice");
        }
    }
    
    #[tokio::test]
    async fn test_log_grep() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let commits = log(storage, LogOptions { grep: Some("Commit 2".to_string()), ..Default::default() }).await.unwrap();
        
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].message(), "Commit 2");
    }
    
    #[tokio::test]
    async fn test_log_skip() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let commits = log(storage, LogOptions { skip: 2, limit: Some(2), ..Default::default() }).await.unwrap();
        
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message(), "Commit 2");
        assert_eq!(commits[1].message(), "Commit 1");
    }
    
    #[tokio::test]
    async fn test_log_all_refs() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        let storage = FsStorage::create(temp_dir.path(), config).await.unwrap();
        let index = storage.index_handle();
        
        // Create two branches with different commits
        let blob_id = chita_core::ids::BlobId::from_data(b"content");
        storage.object_store().put(ObjectKind::Blob, b"content").await.unwrap();
        
        let tree_entry = chita_protocol::objects::TreeEntry::new(
            chita_protocol::objects::FileMode::Regular,
            "file.txt".to_string(),
            blob_id.into()
        ).unwrap();
        let tree = chita_protocol::objects::Tree::new(vec![tree_entry]);
        let tree_id = TreeId::from(
            storage
                .object_store()
                .put(ObjectKind::Tree, &chita_protocol::to_cbor(&tree).unwrap())
                .await
                .unwrap(),
        );
        
        let author = AuthorInfo::default();
        
        // Commit on main
        let commit1 = Commit::new(tree_id, vec![], author.clone(), author.clone(), "Main commit".to_string(), None);
        let commit1_id = CommitId::from(
            storage
                .object_store()
                .put(ObjectKind::Commit, &chita_protocol::to_cbor(&commit1).unwrap())
                .await
                .unwrap(),
        );
        
        // Commit on feature
        let commit2 = Commit::new(tree_id, vec![], author.clone(), author.clone(), "Feature commit".to_string(), None);
        let commit2_id = CommitId::from(
            storage
                .object_store()
                .put(ObjectKind::Commit, &chita_protocol::to_cbor(&commit2).unwrap())
                .await
                .unwrap(),
        );
        
        // Set up refs
        index.set_symbolic_ref("HEAD", "refs/heads/main").await.unwrap();
        index.set_ref("refs/heads/main", commit1_id.into()).await.unwrap();
        index.set_ref("refs/heads/feature", commit2_id.into()).await.unwrap();
        
        // Log with all_refs should show both
        let commits = log(Arc::new(storage), LogOptions { all_refs: true, ..Default::default() }).await.unwrap();
        
        assert_eq!(commits.len(), 2);
    }
    
    #[tokio::test]
    async fn test_show_commit() {
        let (_temp_dir, storage, commit_ids) = setup_repo_with_history().await;
        
        let commit = show_commit(storage, commit_ids[2]).await.unwrap();
        
        assert_eq!(commit.message(), "Commit 2");
    }
    
    #[tokio::test]
    async fn test_show_commit_not_found() {
        let (_temp_dir, storage, _) = setup_repo_with_history().await;
        
        let result = show_commit(storage, CommitId::from_data(b"nonexistent")).await;
        assert!(result.is_err());
    }
}