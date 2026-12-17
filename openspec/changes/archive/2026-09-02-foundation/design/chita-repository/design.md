# Technical Design: chita-repository

## Overview

chita-repository implements the high-level Git-like repository operations for Chita. It provides the `Repository` struct with init/open lifecycle, working tree management (status, add, remove), commit creation with cryptographic signatures, branch and reference management (create, delete, list, checkout), history traversal (log with filtering), diff computation (commit-to-commit, index-to-worktree), and recursive merge with conflict detection and resolution. All operations are transactional via chita-storage and use chita-object-store for content-addressed persistence.

## Architecture

### Design Principles

1. **Transactional Operations**: All mutating operations use `Storage::transaction()` — atomic commit or full rollback.
2. **Storage Abstraction**: Repository depends on `Storage` trait (chita-storage), not concrete implementations.
3. **Identity Integration**: Commits signed via `IdentityProvider` from chita-identity.
4. **Git-Compatible Semantics**: Branch/ref model, index (staging area), merge strategies mirror Git.
5. **Performance via Index**: SQLite-backed index enables fast status, add, diff without scanning working tree.
6. **Conflict Detection**: Three-way merge with standard conflict markers (<<<<<<<, =======, >>>>>>>).

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| Repository owns Storage + IdentityProvider | Single entry point; clear ownership; easy testing with mocks |
| SQLite index for staging area | ACID, embedded, supports migrations, fast path→ObjectId lookups |
| CommitBuilder pattern | Separates commit construction from Repository; testable |
| Treeish enum for revision parsing | Unified handling of commit, branch, tag, HEAD, index, worktree |
| Recursive merge as default | Git-compatible; handles complex histories; fast-forward when possible |
| Conflict markers with branch names | User-friendly; matches Git UX |
| Myers diff algorithm (O(ND)) | Standard for line-based diff; efficient for typical changes |

### Module Structure

```
chita-repository/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── repository.rs       // Repository struct, init/open, core methods
│   ├── commit_builder.rs   // CommitBuilder: tree, parents, author, message, sign
│   ├── refs.rs             // Ref management: create, delete, list, resolve, update
│   ├── status.rs           // Status computation: index vs worktree vs HEAD
│   ├── add_remove.rs       // Add/remove: blob creation, index updates
│   ├── checkout.rs         // Checkout: update worktree, index, HEAD
│   ├── log.rs              // Log: commit traversal, filtering, graph
│   ├── diff.rs             // Diff: Myers algorithm, unified diff output
│   ├── merge.rs            // Merge: recursive, fast-forward, conflict detection
│   ├── tree_builder.rs     // TreeBuilder: construct Tree from index entries
│   ├── revision.rs         // Revision parsing: Treeish, RevSpec
│   ├── error.rs            // RepositoryError enum
│   └── benchmarks.rs       // Criterion benchmarks (dev-only)
```

### File Organization Details

#### `repository.rs` — Repository Core

```rust
use chita_core::{ChitaConfig, ChitaError, ObjectId, CommitId, TreeId, AuthorInfo, Signature};
use chita_storage::{Storage, Index, Transaction};
use chita_identity::{IdentityProvider, PrivateKey};
use chita_protocol::{Commit, Tree, Object};
use std::sync::Arc;

pub struct Repository {
    path: PathBuf,
    config: ChitaConfig,
    storage: Arc<dyn Storage>,
    identity: Arc<dyn IdentityProvider>,
}

impl Repository {
    /// Initialize new repository at path with config
    pub fn init(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let storage = chita_storage::FsStorage::create(&path, config.clone())?;
        let identity = chita_identity::FsKeystore::default()?.into_provider()?;
        
        // Create initial refs: HEAD -> refs/heads/main (unborn)
        storage.transaction(|txn| {
            txn.index().clear()?;
            txn.config_mut().set("core.repositoryformatversion", "1")?;
            txn.refs_mut().create_symbolic("HEAD", "refs/heads/main")?;
            Ok(())
        })?;
        
        Ok(Self { path, config, storage, identity })
    }
    
    /// Open existing repository, run migrations
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let storage = chita_storage::FsStorage::open(&path)?;
        let config = storage.config().clone();
        let identity = chita_identity::FsKeystore::default()?.into_provider()?;
        Ok(Self { path, config, storage, identity })
    }
    
    // ... accessor methods ...
    
    /// Get current HEAD commit ID (if any)
    pub fn head_commit(&self) -> Result<Option<CommitId>> {
        self.storage.transaction(|txn| {
            let head_ref = txn.refs().resolve("HEAD")?;
            if let Some(target) = head_ref.target {
                Ok(Some(CommitId::from_bytes(target.try_into()?)))
            } else {
                Ok(None)  // Unborn branch
            }
        })
    }
}
```

#### `commit_builder.rs` — CommitBuilder

```rust
use chita_core::{ObjectId, CommitId, TreeId, AuthorInfo, Signature};
use chita_protocol::{Commit, Tree, TreeEntry, FileMode};
use chita_storage::{Storage, Transaction};
use chita_identity::{IdentityProvider, PrivateKey};

pub struct CommitBuilder<'a> {
    storage: &'a dyn Storage,
    identity: &'a dyn IdentityProvider,
    tree_id: Option<TreeId>,
    parent_ids: Vec<CommitId>,
    author: Option<AuthorInfo>,
    committer: Option<AuthorInfo>,
    message: String,
    sign: bool,
}

impl<'a> CommitBuilder<'a> {
    pub fn new(storage: &'a dyn Storage, identity: &'a dyn IdentityProvider) -> Self {
        Self {
            storage,
            identity,
            tree_id: None,
            parent_ids: Vec::new(),
            author: None,
            committer: None,
            message: String::new(),
            sign: true,
        }
    }
    
    pub fn tree_id(mut self, id: TreeId) -> Self { self.tree_id = Some(id); self }
    pub fn parent(mut self, id: CommitId) -> Self { self.parent_ids.push(id); self }
    pub fn parents(mut self, ids: Vec<CommitId>) -> Self { self.parent_ids = ids; self }
    pub fn author(mut self, author: AuthorInfo) -> Self { self.author = Some(author); self }
    pub fn committer(mut self, committer: AuthorInfo) -> Self { self.committer = Some(committer); self }
    pub fn message(mut self, msg: String) -> Self { self.message = msg; self }
    pub fn sign(mut self, sign: bool) -> Self { self.sign = sign; self }
    
    /// Build and persist commit, returning CommitId
    pub fn build(self) -> Result<CommitId> {
        let tree_id = self.tree_id.ok_or(RepositoryError::NoTree)?;
        
        // Resolve author/committer from config or override
        let author = self.author.unwrap_or_else(|| self.storage.config().user.clone());
        let committer = self.committer.unwrap_or_else(|| author.clone());
        
        // Build Commit object
        let mut commit = Commit {
            tree_id,
            parent_ids: self.parent_ids,
            author,
            committer,
            message: self.message,
            signature: None,
        };
        
        // Sign if requested
        if self.sign {
            let identity = self.identity.current_identity()?;
            let private_key = self.identity.load_identity(&identity.name, &resolve_passphrase())?;
            let commit_bytes = commit.to_cbor()?;
            let signature = private_key.sign(&commit_bytes);
            commit.signature = Some(signature);
        }
        
        // Persist commit object
        let commit_bytes = commit.to_cbor()?;
        let commit_id = self.storage.object_store().put(ObjectKind::Commit, &commit_bytes)?;
        
        Ok(CommitId(commit_id))
    }
}
```

#### `refs.rs` — Reference Management

```rust
use chita_core::{ObjectId, RefName, BranchName, ChitaError};
use chita_storage::{Storage, Transaction};

pub struct RefManager<'a> {
    txn: &'a mut Transaction<'a>,
}

impl<'a> RefManager<'a> {
    pub fn create_branch(&mut self, name: &str, target: Option<ObjectId>) -> Result<()> {
        let branch_name = BranchName::new(name)?;
        let ref_name = RefName::from_branch(&branch_name);  // refs/heads/<name>
        
        let target_id = target.unwrap_or_else(|| self.resolve_head()?);
        self.txn.refs().create(ref_name, target_id)?;
        Ok(())
    }
    
    pub fn delete_branch(&mut self, name: &str, force: bool) -> Result<()> {
        let branch_name = BranchName::new(name)?;
        let ref_name = RefName::from_branch(&branch_name);
        
        // Safety checks
        if !force {
            let current = self.txn.refs().resolve("HEAD")?;
            if current.target == Some(ref_name.target) {
                return Err(RepositoryError::CannotDeleteCurrentBranch);
            }
            if current.is_unborn() {
                return Err(RepositoryError::UnbornBranch);
            }
        }
        
        self.txn.refs().delete(ref_name)?;
        Ok(())
    }
    
    pub fn list_branches(&self) -> Result<Vec<BranchInfo>> {
        let refs = self.txn.refs().list_prefix("refs/heads/")?;
        let head = self.txn.refs().resolve("HEAD")?;
        
        refs.into_iter().map(|r| {
            let name = r.name.strip_prefix("refs/heads/").unwrap().to_string();
            let is_current = head.target == Some(r.target);
            Ok(BranchInfo { name, target_commit: CommitId(r.target), is_current, upstream: None })
        }).collect()
    }
    
    pub fn update_head(&mut self, new_commit: ObjectId) -> Result<()> {
        self.txn.refs().update("HEAD", new_commit)?;
        Ok(())
    }
    
    pub fn checkout(&mut self, ref_name: &RefName) -> Result<()> {
        let target = self.txn.refs().resolve(ref_name)?.target
            .ok_or(RepositoryError::UnbornBranch)?;
        
        // Update HEAD (symbolic for branches, direct for commits)
        if ref_name.is_branch() {
            self.txn.refs().create_symbolic("HEAD", ref_name.as_str())?;
        } else {
            self.txn.refs().update("HEAD", target)?;
        }
        Ok(())
    }
}
```

#### `status.rs` — Status Computation

```rust
use chita_core::ObjectId;
use chita_protocol::{FileMode, TreeEntry};
use chita_storage::{Index, IndexEntry, WorktreeChange, StatusResult, WorktreeScanner};

pub fn compute_status(
    index: &dyn Index,
    head_tree: Option<&Tree>,  // Tree at HEAD commit
    worktree: &WorktreeScanner,
) -> Result<StatusResult> {
    let index_entries = index.list()?;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    
    // Build maps for comparison
    let index_map: HashMap<_, _> = index_entries.iter()
        .map(|e| (e.path.clone(), e))
        .collect();
    
    let head_map: HashMap<_, _> = head_tree.map(|t| {
        t.entries.iter().map(|e| (e.name.clone(), e.object_id)).collect()
    }).unwrap_or_default();
    
    // Check each index entry against HEAD and worktree
    for entry in &index_entries {
        let head_oid = head_map.get(&entry.path);
        let worktree_oid = worktree.file_hash(&entry.path)?;
        
        match (head_oid, worktree_oid) {
            (Some(h), Some(w)) if h != &entry.object_id && w != &entry.object_id => {
                // Staged different from both HEAD and worktree
                staged.push(entry.clone());
            }
            (Some(h), Some(w)) if h != &entry.object_id && w == &entry.object_id => {
                // Staged, worktree matches staged
                staged.push(entry.clone());
            }
            (Some(h), Some(w)) if h == &entry.object_id && w != &entry.object_id => {
                // Unstaged modification
                unstaged.push(WorktreeChange::Modified {
                    path: entry.path.clone(),
                    old_oid: entry.object_id,
                    new_oid: w,
                });
            }
            (Some(h), None) if h == &entry.object_id => {
                // Deleted in worktree
                unstaged.push(WorktreeChange::Deleted {
                    path: entry.path.clone(),
                    old_oid: entry.object_id,
                });
            }
            _ => {}
        }
    }
    
    // Check for untracked files
    for path in worktree.all_files()? {
        if !index_map.contains_key(&path) && !head_map.contains_key(&path) {
            untracked.push(path);
        }
    }
    
    Ok(StatusResult { staged, unstaged, untracked })
}
```

#### `add_remove.rs` — Add/Remove Operations

```rust
use chita_core::{ObjectId, ObjectKind, FileMode};
use chita_storage::{Storage, Transaction, Index};
use chita_object_store::compute_object_id;
use walkdir::WalkDir;

pub fn add_paths(storage: &dyn Storage, paths: &[PathBuf]) -> Result<()> {
    storage.transaction(|txn| {
        let object_store = txn.object_store();
        let index = txn.index();
        
        for path in paths {
            if path.is_dir() {
                // Recursively add all files in directory
                for entry in WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
                    if entry.file_type().is_file() {
                        add_single_file(object_store, index, &entry.path())?;
                    }
                }
            } else {
                add_single_file(object_store, index, path)?;
            }
        }
        Ok(())
    })
}

fn add_single_file(
    object_store: &dyn ObjectStore,
    index: &dyn Index,
    path: &Path,
) -> Result<()> {
    let data = std::fs::read(path)?;
    let blob_id = object_store.put(ObjectKind::Blob, &data)?;
    
    // Determine file mode from permissions
    let mode = FileMode::from_path(path)?;
    
    // Get relative path from repo root
    let rel_path = path.strip_prefix(repo_root)?.to_string_lossy().to_string();
    
    index.add(&rel_path, blob_id, mode)?;
    Ok(())
}

pub fn remove_paths(storage: &dyn Storage, paths: &[PathBuf]) -> Result<()> {
    storage.transaction(|txn| {
        let index = txn.index();
        for path in paths {
            let rel_path = path.strip_prefix(repo_root)?.to_string_lossy().to_string();
            index.remove(&rel_path)?;
        }
        Ok(())
    })
}
```

#### `merge.rs` — Recursive Merge

```rust
use chita_core::{ObjectId, CommitId};
use chita_protocol::{Commit, Tree, TreeEntry};
use chita_storage::{Storage, Transaction};

pub struct MergeEngine<'a> {
    storage: &'a dyn Storage,
    repo_path: &'a Path,
}

impl<'a> MergeEngine<'a> {
    pub fn new(storage: &'a dyn Storage, repo_path: &'a Path) -> Self {
        Self { storage, repo_path }
    }
    
    pub fn merge(&self, branch_name: &str, strategy: MergeStrategy) -> Result<MergeResult> {
        self.storage.transaction(|txn| {
            // 1. Get current HEAD commit
            let head_commit = txn.refs().resolve("HEAD")?.target
                .ok_or(RepositoryError::UnbornBranch)?;
            
            // 2. Get target branch commit
            let branch_ref = RefName::from_branch(&BranchName::new(branch_name)?);
            let branch_commit = txn.refs().resolve(&branch_ref)?.target
                .ok_or(RepositoryError::InvalidRef(branch_name.into()))?;
            
            // 3. Fast-forward check
            if strategy != MergeStrategy::FastForwardOnly {
                if self.is_ancestor(branch_commit, head_commit)? {
                    return Ok(MergeResult::fast_forward(branch_commit));
                }
                if self.is_ancestor(head_commit, branch_commit)? {
                    return Ok(MergeResult::fast_forward(branch_commit));
                }
            }
            
            // 4. Find merge base
            let merge_base = self.find_merge_base(head_commit, branch_commit)?;
            
            // 5. Get trees
            let base_tree = self.get_tree(merge_base)?;
            let head_tree = self.get_tree(head_commit)?;
            let branch_tree = self.get_tree(branch_commit)?;
            
            // 6. Three-way merge
            let (merged_tree, conflicts) = self.three_way_merge(&base_tree, &head_tree, &branch_tree)?;
            
            if !conflicts.is_empty() {
                // Write conflict markers to worktree
                self.write_conflicts(&conflicts)?;
                // Update index with stage=2 entries
                self.update_index_conflicts(&conflicts)?;
                return Ok(MergeResult::conflicts(conflicts));
            }
            
            // 7. Create merge commit
            let merge_commit = CommitBuilder::new(txn.object_store(), txn.identity())
                .tree_id(merged_tree.id())
                .parents(vec![head_commit, branch_commit])
                .message(format!("Merge branch '{}'", branch_name))
                .build()?;
            
            // 8. Update HEAD
            txn.refs().update("HEAD", merge_commit.0)?;
            
            Ok(MergeResult::merged(merge_commit))
        })
    }
    
    fn three_way_merge(
        &self,
        base: &Tree,
        ours: &Tree,
        theirs: &Tree,
    ) -> Result<(Tree, Vec<Conflict>)> {
        // Merge algorithm:
        // For each path in base ∪ ours ∪ theirs:
        //   - If all three same → no change
        //   - If base=ours, base≠theirs → take theirs
        //   - If base=theirs, base≠ours → take ours
        //   - If ours=theirs, base≠ours → take ours (clean merge)
        //   - If all three different → CONFLICT
        //   - If base=ours, theirs deleted → CONFLICT (modify/delete)
        //   - If base=theirs, ours deleted → CONFLICT (modify/delete)
        //   - If base missing, ours=theirs added → take ours
        //   - If base missing, ours≠theirs added → CONFLICT (add/add)
        
        let mut merged_entries = Vec::new();
        let mut conflicts = Vec::new();
        
        // Collect all paths
        let mut all_paths: HashSet<_> = base.entries.iter().map(|e| &e.name).collect();
        all_paths.extend(ours.entries.iter().map(|e| &e.name));
        all_paths.extend(theirs.entries.iter().map(|e| &e.name));
        
        for path in all_paths {
            let base_entry = base.entries.iter().find(|e| &e.name == path);
            let our_entry = ours.entries.iter().find(|e| &e.name == path);
            let their_entry = theirs.entries.iter().find(|e| &e.name == path);
            
            match (base_entry, our_entry, their_entry) {
                (Some(b), Some(o), Some(t)) if b.object_id == o.object_id && b.object_id == t.object_id => {
                    merged_entries.push(b.clone());  // Unchanged
                }
                (Some(b), Some(o), Some(t)) if b.object_id == o.object_id && b.object_id != t.object_id => {
                    merged_entries.push(t.clone());  // They changed, we didn't
                }
                (Some(b), Some(o), Some(t)) if b.object_id != o.object_id && b.object_id == t.object_id => {
                    merged_entries.push(o.clone());  // We changed, they didn't
                }
                (Some(b), Some(o), Some(t)) if o.object_id == t.object_id && b.object_id != o.object_id => {
                    merged_entries.push(o.clone());  // Both changed same way
                }
                (Some(b), Some(o), Some(t)) => {
                    // Three-way conflict
                    conflicts.push(Conflict {
                        path: path.clone(),
                        ours_oid: Some(o.object_id),
                        theirs_oid: Some(t.object_id),
                        base_oid: Some(b.object_id),
                    });
                }
                (None, Some(o), Some(t)) if o.object_id == t.object_id => {
                    merged_entries.push(o.clone());  // Both added same file
                }
                (None, Some(o), Some(t)) => {
                    conflicts.push(Conflict {
                        path: path.clone(),
                        ours_oid: Some(o.object_id),
                        theirs_oid: Some(t.object_id),
                        base_oid: None,
                    });
                }
                (Some(b), Some(o), None) => {
                    conflicts.push(Conflict {
                        path: path.clone(),
                        ours_oid: Some(o.object_id),
                        theirs_oid: None,  // Deleted by them
                        base_oid: Some(b.object_id),
                    });
                }
                (Some(b), None, Some(t)) => {
                    conflicts.push(Conflict {
                        path: path.clone(),
                        ours_oid: None,  // Deleted by us
                        theirs_oid: Some(t.object_id),
                        base_oid: Some(b.object_id),
                    });
                }
                (None, Some(o), None) => {
                    merged_entries.push(o.clone());  // Only we added
                }
                (None, None, Some(t)) => {
                    merged_entries.push(t.clone());  // Only they added
                }
                _ => {}
            }
        }
        
        // Sort merged entries by name for deterministic TreeId
        merged_entries.sort_by(|a, b| a.name.cmp(&b.name));
        let merged_tree = Tree { entries: merged_entries };
        
        Ok((merged_tree, conflicts))
    }
}
```

#### `diff.rs` — Myers Diff Algorithm

```rust
use chita_protocol::{DiffResult, FileDiff, Hunk, DiffLine};

/// Myers O(ND) diff algorithm for line-based diff
pub fn diff_lines(old: &[String], new: &[String]) -> Vec<Hunk> {
    // Implementation of Myers diff algorithm
    // Returns hunks with context lines
    // See: "An O(ND) Difference Algorithm and Its Variations" by Eugene Myers
}

pub fn diff_trees(
    storage: &dyn Storage,
    from: &Tree,
    to: &Tree,
    options: DiffOptions,
) -> Result<DiffResult> {
    let mut file_diffs = Vec::new();
    
    // Build maps
    let from_map: HashMap<_, _> = from.entries.iter().map(|e| (&e.name, e)).collect();
    let to_map: HashMap<_, _> = to.entries.iter().map(|e| (&e.name, e)).collect();
    
    // All paths
    let mut all_paths: HashSet<_> = from_map.keys().cloned().collect();
    all_paths.extend(to_map.keys().cloned());
    
    for path in all_paths {
        match (from_map.get(path), to_map.get(path)) {
            (Some(from_entry), Some(to_entry)) if from_entry.object_id != to_entry.object_id => {
                // Modified file
                let old_content = storage.object_store().get(&from_entry.object_id)?
                    .ok_or(RepositoryError::NotFound("blob", from_entry.object_id))?;
                let new_content = storage.object_store().get(&to_entry.object_id)?
                    .ok_or(RepositoryError::NotFound("blob", to_entry.object_id))?;
                
                let old_lines = String::from_utf8_lossy(&old_content).lines().map(String::from).collect();
                let new_lines = String::from_utf8_lossy(&new_content).lines().map(String::from).collect();
                
                let hunks = diff_lines(&old_lines, &new_lines);
                file_diffs.push(FileDiff {
                    path: path.to_string(),
                    old_mode: Some(from_entry.mode),
                    new_mode: Some(to_entry.mode),
                    hunks,
                });
            }
            (Some(from_entry), None) => {
                // Deleted
                file_diffs.push(FileDiff {
                    path: path.to_string(),
                    old_mode: Some(from_entry.mode),
                    new_mode: None,
                    hunks: vec![],  // Deletion represented by empty new_mode
                });
            }
            (None, Some(to_entry)) => {
                // Added
                file_diffs.push(FileDiff {
                    path: path.to_string(),
                    old_mode: None,
                    new_mode: Some(to_entry.mode),
                    hunks: vec![],
                });
            }
            _ => {}  // Unchanged
        }
    }
    
    Ok(DiffResult { files: file_diffs })
}
```

#### `log.rs` — Commit Log Traversal

```rust
use chita_core::{CommitId, ObjectId};
use chita_protocol::Commit;
use chita_storage::Storage;

pub struct LogWalker<'a> {
    storage: &'a dyn Storage,
    options: LogOptions,
    visited: HashSet<CommitId>,
    queue: VecDeque<CommitId>,
}

impl<'a> LogWalker<'a> {
    pub fn new(storage: &'a dyn Storage, options: LogOptions) -> Self {
        let mut walker = Self {
            storage,
            options,
            visited: HashSet::new(),
            queue: VecDeque::new(),
        };
        
        // Initialize queue with starting commits
        if let Some(revision) = options.revision_range {
            // Parse revision range (e.g., "main..feature", "HEAD~10")
            // For now, start from HEAD
        }
        if let Some(head) = walker.get_head_commit()? {
            walker.queue.push_back(head);
        }
        
        walker
    }
    
    pub fn next(&mut self) -> Result<Option<Commit>> {
        while let Some(commit_id) = self.queue.pop_front() {
            if self.visited.contains(&commit_id) { continue; }
            self.visited.insert(commit_id);
            
            let commit = self.load_commit(commit_id)?;
            
            // Apply filters
            if let Some(since) = self.options.since {
                if commit.author.timestamp < since { continue; }
            }
            if let Some(until) = self.options.until {
                if commit.author.timestamp > until { continue; }
            }
            if let Some(author) = &self.options.author {
                if !commit.author.name.contains(author) && !commit.author.email.contains(author) {
                    continue;
                }
            }
            if let Some(path) = &self.options.path {
                // Check if commit touches path (requires tree diff)
                // Simplified: skip for now
            }
            if let Some(grep) = &self.options.grep {
                if !commit.message.contains(grep) { continue; }
            }
            
            // Add parents to queue
            for parent in &commit.parent_ids {
                if !self.visited.contains(parent) {
                    self.queue.push_back(*parent);
                }
            }
            
            return Ok(Some(commit));
        }
        Ok(None)
    }
}
```

#### `error.rs` — RepositoryError

```rust
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("repository not found at {0}")]
    NotFound(PathBuf),
    
    #[error("repository already exists at {0}")]
    AlreadyExists(PathBuf),
    
    #[error("invalid ref: {0}")]
    InvalidRef(String),
    
    #[error("unborn branch: {0}")]
    UnbornBranch(String),
    
    #[error("not on a branch (detached HEAD)")]
    NotOnBranch,
    
    #[error("uncommitted changes would be overwritten: {0}")]
    UncommittedChanges(String),
    
    #[error("merge conflict: {0}")]
    Conflict(String),
    
    #[error("nothing to commit")]
    NothingToCommit,
    
    #[error("merge in progress")]
    MergeInProgress,
    
    #[error("no merge in progress")]
    NoMergeInProgress,
    
    #[error("cannot delete current branch")]
    CannotDeleteCurrentBranch,
    
    #[error("revision not found: {0}")]
    InvalidRevision(String),
    
    #[error("storage error: {0}")]
    Storage(#[from] chita_storage::StorageError),
    
    #[error("identity error: {0}")]
    Identity(#[from] chita_identity::IdentityError),
    
    #[error("protocol error: {0}")]
    Protocol(#[from] chita_protocol::ProtocolError),
}
```

## Key Algorithms and Data Structures

### Three-Way Merge Algorithm

```
Input: base_tree, our_tree, their_tree (all Tree with sorted entries)
Output: merged_tree, conflicts[]

Algorithm:
1. Collect all paths from base ∪ ours ∪ theirs
2. For each path, classify:
   a) All three same → keep
   b) base=ours ≠ theirs → take theirs
   c) base=theirs ≠ ours → keep ours
   d) ours=theirs ≠ base → keep ours (clean merge)
   e) All three different → CONFLICT
   f) base=ours, theirs deleted → CONFLICT (modify/delete)
   g) base=theirs, ours deleted → CONFLICT (modify/delete)
   h) base missing, ours=theirs → keep ours (both added same)
   i) base missing, ours≠theirs → CONFLICT (add/add)
   j) base exists, only ours has → keep ours
   k) base exists, only theirs has → keep theirs
3. Sort merged entries by name → Tree
```

### Myers Diff Algorithm (O(ND))

```
Input: old_lines[0..N-1], new_lines[0..M-1]
Output: Shortest edit script (SES) → hunks

Algorithm:
1. Find middle snake (furthest reaching D-path at D = (N+M)/2)
2. Recursively solve left and right halves
3. Build edit script: insertions, deletions
4. Group into hunks with context lines

Optimization: 
- Use integer array for V (furthest reaching x for each k)
- Limit D to max_edit_distance (default: unlimited)
- Early exit if D > threshold
```

### Status Computation

```
Three-way comparison:
HEAD (committed) ←→ Index (staged) ←→ Worktree (actual files)

For each path:
  - In Index only (not in HEAD, not in Worktree) → Staged: Added
  - In Index and HEAD, different OID → Staged: Modified
  - In Index and HEAD, same OID, Worktree different → Unstaged: Modified
  - In Index, not in Worktree, in HEAD → Unstaged: Deleted
  - Not in Index, in Worktree, not in HEAD → Untracked
  - In Index, not in HEAD, not in Worktree → Staged: Added, then deleted? (edge case)
```

## Integration Points

### Upstream Dependencies

| Crate | Used For |
|-------|----------|
| chita-core | All ID types, ChitaConfig, ChitaError, traits |
| chita-identity | IdentityProvider, PrivateKey, signing |
| chita-protocol | Commit, Tree, Blob, Tag, Object, TreeEntry, FileMode |
| chita-object-store | ObjectStore via Storage trait |
| chita-storage | Storage, Index, Transaction, FsStorage |

### Downstream

- `chita-cli`: Wires CLI commands to Repository methods
- Future: `chita-p2p` (push/fetch), `chita-events` (commit hooks)

### Dependency Graph

```
chita-core, chita-identity, chita-protocol, chita-object-store
    ↑
chita-storage
    ↑
chita-repository
    ↑
chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_repo_init_creates_structure` | .chita/ with config, refs, objects, index.sqlite |
| `test_add_file_stages_blob` | add() computes BlobId, stores in object store, updates index |
| `test_commit_creates_commit_object` | commit() builds tree from index, creates Commit, signs, updates HEAD |
| `test_status_staged_unstaged_untracked` | Three-way status correct |
| `test_branch_create_delete_list` | Branch lifecycle |
| `test_checkout_updates_worktree` | Checkout branch/commit updates files and index |
| `test_log_reverse_chronological` | Log returns commits newest first |
| `test_log_filtering` | Limit, since, until, author, grep filters work |
| `test_diff_commit_to_commit` | Unified diff between two commits |
| `test_fast_forward_merge` | FF merge updates HEAD without merge commit |
| `test_recursive_merge_conflict` | Divergent changes produce conflicts with markers |
| `test_merge_continue_after_resolve` | add() clears stage=2 → merge_continue() creates merge commit |
| `test_transaction_rollback` | Error mid-operation → repo state unchanged |

### Property Tests (proptest)

```rust
proptest! {
    #[test]
    fn prop_add_status_roundtrip(files in prop::collection::vec(any::<(String, Vec<u8>)>, 1..50)) {
        let repo = Repository::init(tempdir(), default_config())?;
        for (name, content) in &files {
            std::fs::write(repo.path().join(name), content)?;
        }
        repo.add(&files.iter().map(|(n,_)| PathBuf::from(n)).collect())?;
        let status = repo.status()?;
        // All files should be staged
        prop_assert_eq!(status.staged.len(), files.len());
        prop_assert!(status.unstaged.is_empty());
    }
    
    #[test]
    fn prop_commit_signature_verifies(repo in any::<Repository>()) {
        let commit_id = repo.commit("test", None)?;
        let commit = repo.show_commit(commit_id)?;
        let identity = repo.identity.current_identity()?;
        prop_assert!(identity.public_key().verify(&commit.to_cbor()?, &commit.signature.unwrap()));
    }
    
    #[test]
    fn prop_merge_fast_forward(base_commits in any::<Vec<Commit>>(), extra_commits in any::<Vec<Commit>>()) {
        // Setup: base → main, base → feature (extra)
        // Merge feature into main → fast-forward
        // Verify HEAD points to feature tip
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/repository.rs
c.bench_function("repo_init", |b| {
    b.iter(|| Repository::init(tempdir(), default_config()))
});

c.bench_function("add_1000_files", |b| {
    let repo = setup_repo_with_1000_files();
    b.iter(|| repo.add(&all_paths))
});

c.bench_function("status_10k_files", |b| {
    let repo = setup_repo_with_10k_files();
    b.iter(|| repo.status())
});

c.bench_function("commit_with_100_files", |b| {
    let repo = setup_repo_with_100_staged_files();
    b.iter(|| repo.commit("benchmark commit", None))
});

c.bench_function("log_1000_commits", |b| {
    let repo = setup_repo_with_1000_commits();
    b.iter(|| repo.log(LogOptions { limit: Some(50), ..Default::default() }))
});

c.bench_function("diff_two_trees_1000_files", |b| {
    let (tree_a, tree_b) = setup_two_trees_1000_files();
    b.iter(|| diff_trees(&repo.storage, &tree_a, &tree_b, Default::default()))
});
```

**Targets**:
- `init`: < 500ms
- `status` (10k files): < 500ms
- `add` (1000 files): < 2s
- `commit`: < 1s (excl. object store)
- `diff`: O(ND) — < 100ms for typical changes

### Integration Tests

- `tests/repository_lifecycle.rs`: init → add → commit → branch → checkout → merge (FF)
- `tests/merge_conflicts.rs`: Diverge → merge → conflict → resolve → continue
- `tests/log_filters.rs`: All filter combinations
- `tests/diff_scenarios.rs`: Commit-commit, index-worktree, HEAD-worktree
- `tests/transactionality.rs`: Inject failures mid-operation, verify rollback

### Fuzz Tests

- `fuzz/revision_parse.rs`: Fuzz revision string parser

## Performance Considerations

### Index Optimization

- SQLite index on `path` (unique) + `stage` for fast lookups
- `status()` uses single query with LEFT JOINs (HEAD vs Index vs Worktree)
- Consider `PRAGMA mmap_size` for large indexes

### Tree Building

- `TreeBuilder` constructs Tree from index entries in O(n log n) (sort by name)
- Reuses existing Tree objects where possible (structural sharing)

### Merge Performance

- Merge base finding: commit graph walk with generation numbers (future optimization)
- Three-way merge: O(n) where n = total unique paths across three trees
- Conflict marker writing: batched file I/O

### Memory

- Log walker: streaming, bounded by `limit` option
- Diff: loads blob content per file; large files streamed

## Migration/Compatibility Notes

### Repository Format Version

- `CoreConfig::repository_format_version` = 1
- Stored in SQLite `config` table
- Future migrations: bump version, add migration in chita-storage

### Index Schema

- Versioned via sqlx migrations in chita-storage
- `object_index` table tracks all objects for GC (future)

### Ref Format

- Refs stored as `ref_name → object_id` in SQLite `refs` table
- Symbolic refs (HEAD → refs/heads/main) stored with `is_symbolic` flag
- Compatible with Git ref semantics

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| SQLite lock contention | Medium | High | WAL mode + busy_timeout=5000; short transactions |
| Merge base finding O(n²) | Medium | Medium | Generation numbers; commit graph (future) |
| Conflict marker encoding issues | Low | Medium | UTF-8 only; validate on write |
| Large file diff OOM | Medium | High | Streaming diff for files > 10MB |
| Concurrent repo access | Low | High | Advisory lock on .chita/lock (future) |
| Case-insensitive FS issues | Medium | Medium | Normalize paths to UTF-8 NFD; warn on case-only conflicts |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-repository`*