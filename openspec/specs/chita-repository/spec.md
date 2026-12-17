# Spec: chita-repository

## Overview

chita-repository implements the high-level Git-like repository operations for Chita. It provides the Repository struct with init/open lifecycle, working tree management (status, add, remove), commit creation with cryptographic signatures, branch and reference management (create, delete, list, checkout), history traversal (log with filtering), diff computation (commit-to-commit, index-to-worktree), and recursive merge with conflict detection and resolution. All operations are transactional via chita-storage and use chita-object-store for content-addressed persistence.

## Requirements

### Functional

- REQ-REPO-001: The system MUST provide Repository::init(path, config) creating a new repository with .chita directory, initial config, empty object store, and HEAD pointing to unborn main branch.
- REQ-REPO-002: The system MUST provide Repository::open(path) opening an existing repository, running storage migrations, and loading config.
- REQ-REPO-003: The system MUST provide Repository::status() returning StatusResult with staged, unstaged, and untracked changes by comparing HEAD → index → working tree.
- REQ-REPO-004: The system MUST provide Repository::add(paths) staging files by computing BlobId (BLAKE3), writing to object store, and updating index with mode and stage=0.
- REQ-REPO-005: The system MUST provide Repository::remove(paths) staging deletions by removing from index with stage=0.
- REQ-REPO-006: The system MUST provide Repository::commit(message, author_override) creating a Commit object with tree from current index, parent from HEAD, author/committer from config or override, message, and signature from current identity; updating HEAD ref atomically.
- REQ-REPO-007: The system MUST provide Repository::create_branch(name, target_commit) creating refs/heads/<name> pointing to target_commit (default: HEAD).
- REQ-REPO-008: The system MUST provide Repository::delete_branch(name) removing refs/heads/<name> with safety checks (not current branch, not unborn).
- REQ-REPO-009: The system MUST provide Repository::list_branches() returning Vec<BranchInfo> with name, target_commit, is_current, upstream.
- REQ-REPO-010: The system MUST provide Repository::checkout(ref_name) updating working tree to match target commit (branch, tag, or commit), updating HEAD (detached if commit), and updating index.
- REQ-REPO-011: The system MUST provide Repository::log(options) returning commits in reverse chronological order with filtering (limit, since, until, path, author, grep).
- REQ-REPO-012: The system MUST provide Repository::diff(from, to, paths) computing unified diff between two tree-ish objects (commits, index, working tree) with optional path filtering.
- REQ-REPO-013: The system MUST provide Repository::merge(branch, strategy) implementing recursive merge strategy: find merge base, compute diffs, attempt auto-merge, detect conflicts, write conflict markers to working tree, update index with stage=2 for conflicts.
- REQ-REPO-014: The system MUST provide Repository::merge_abort() reverting index and working tree to pre-merge state.
- REQ-REPO-015: The system MUST provide Repository::merge_continue() creating merge commit after conflicts resolved (index has no stage=2 entries).
- REQ-REPO-016: The system MUST detect conflicts when both sides modified same region, or one side deleted while other modified, or both added same path with different content.
- REQ-REPO-017: The system MUST support fast-forward merge when possible (no divergent history).
- REQ-REPO-018: The system MUST support merge commit creation with two parents (HEAD and merged branch) and auto-generated message.

### Non-Functional

- NFR-REPO-001: Repository::init MUST complete in <500ms for empty repository.
- NFR-REPO-002: Repository::status MUST complete in <500ms for 10k files.
- NFR-REPO-003: Repository::add for 1000 files MUST complete in <2s.
- NFR-REPO-004: Repository::commit MUST complete in <1s (excluding object store writes).
- NFR-REPO-005: Repository::diff MUST use Myers diff algorithm (O(ND)) for linear history.
- NFR-REPO-006: All operations MUST be transactional — on error, repository state unchanged.
- NFR-REPO-007: Merge conflict markers MUST use standard format (<<<<<<<, =======, >>>>>>>) with branch names.

## Scenarios (Given/When/Then)

### Scenario: Initialize repository and make first commit
**Given** empty directory /tmp/test-repo
**When** calling Repository::init("/tmp/test-repo", default_config())
**And** creating a file "README.md" with content "# Hello"
**And** calling repo.add(["README.md"])
**And** calling repo.commit("Initial commit", None)
**Then** .chita directory exists with config, objects, refs
**And** HEAD points to refs/heads/main
**And** refs/heads/main points to the new commit
**And** commit has empty parent_ids (root commit)

### Scenario: Status shows staged, unstaged, untracked
**Given** repository with commit A (file "a.txt" tracked)
**And** working tree: "a.txt" modified, "b.txt" deleted, "c.txt" new untracked
**And** index matches HEAD (nothing staged)
**When** calling repo.status()
**Then** staged: empty
**And** unstaged: Modified("a.txt"), Deleted("b.txt")
**And** untracked: ["c.txt"]

### Scenario: Add stages file with correct BlobId
**Given** repository with file "data.bin" containing 1MB random bytes
**When** calling repo.add(["data.bin"])
**Then** BlobId computed as BLAKE3(content) with domain b"chita/blob/v1"
**And** object stored in object store
**And** index updated with path, BlobId, mode=Regular, stage=0

### Scenario: Commit creates Commit object with tree from index
**Given** repository with index containing "a.txt" (BlobId1) and "dir/b.txt" (BlobId2)
**When** calling repo.commit("Add files", None)
**Then** Tree object created with entries for "a.txt" and "dir/b.txt"
**And** Commit object created with tree_id, parent_ids=[HEAD], author, committer, message
**And** Commit signed with current identity
**And** HEAD updated to new commit

### Scenario: Branch create and checkout
**Given** repository at commit C1 on main
**When** calling repo.create_branch("feature", None)
**And** calling repo.checkout("feature")
**Then** refs/heads/feature points to C1
**And** HEAD points to refs/heads/feature (symbolic)
**And** working tree unchanged (same commit)

### Scenario: Fast-forward merge
**Given** main at commit C1
**And** feature branched from main, advanced to C2 (child of C1)
**And** currently on main
**When** calling repo.merge("feature", Recursive)
**Then** HEAD updated to C2 (fast-forward)
**And** no merge commit created
**And** working tree updated to C2

### Scenario: Recursive merge with conflicts
**Given** main at commit C1 with file "a.txt" = "original"
**And** feature branched, changed "a.txt" to "feature version"
**And** main changed "a.txt" to "main version"
**And** currently on main
**When** calling repo.merge("feature", Recursive)
**Then** merge base found (C1)
**And** conflict detected on "a.txt"
**And** working tree "a.txt" contains conflict markers with both versions
**And** index has stage=2 entries for "a.txt"
**And** returns MergeResult::Conflicts

### Scenario: Merge continue after resolution
**Given** merge in progress with conflicts on "a.txt"
**And** user edited "a.txt" to resolved content
**And** user called repo.add(["a.txt"]) (clears stage=2)
**When** calling repo.merge_continue()
**Then** merge commit created with two parents (HEAD, feature)
**And** HEAD updated to merge commit
**And** index cleared of conflict stages

### Scenario: Log with filtering
**Given** repository with 100 commits across main and feature branches
**When** calling repo.log(LogOptions { limit: 10, since: Some(week_ago), author: Some("alice") })
**Then** returns max 10 commits from last week by alice in reverse chronological order

### Scenario: Diff between commits
**Given** commit A (file "x" = "v1") and commit B (file "x" = "v2", file "y" added)
**When** calling repo.diff(A, B, None)
**Then** returns unified diff showing "x" changed, "y" added

## Data Models

```rust
pub struct Repository {
    path: PathBuf,
    config: ChitaConfig,
    storage: Arc<dyn Storage>,
    identity: Arc<dyn IdentityProvider>,
}

pub struct BranchInfo {
    name: String,
    target_commit: CommitId,
    is_current: bool,
    upstream: Option<String>,
}

pub enum MergeStrategy {
    Recursive,
    FastForwardOnly,
    FastForward,
}

pub struct MergeResult {
    strategy: MergeStrategy,
    merged: bool,
    fast_forward: bool,
    conflicts: Vec<Conflict>,
    merge_commit: Option<CommitId>,
}

pub struct Conflict {
    path: String,
    ours_oid: Option<ObjectId>,   // None = deleted by us
    theirs_oid: Option<ObjectId>, // None = deleted by them
    base_oid: Option<ObjectId>,   // None = added by both
}

pub struct LogOptions {
    limit: Option<usize>,
    since: Option<DateTime<Utc>>,
    until: Option<DateTime<Utc>>,
    author: Option<String>,
    path: Option<PathBuf>,
    grep: Option<String>,
    all_refs: bool,
}

pub struct DiffOptions {
    context_lines: usize,  // default 3
    ignore_whitespace: bool,
    paths: Vec<PathBuf>,
}

pub struct DiffResult {
    files: Vec<FileDiff>,
}

pub struct FileDiff {
    path: String,
    old_mode: Option<FileMode>,
    new_mode: Option<FileMode>,
    hunks: Vec<Hunk>,
}

pub struct Hunk {
    old_start: usize,
    old_lines: usize,
    new_start: usize,
    new_lines: usize,
    lines: Vec<DiffLine>,
}

pub enum DiffLine {
    Context(String),
    Add(String),
    Remove(String),
}
```

## API / Interface

```rust
impl Repository {
    // Lifecycle
    pub fn init(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self>;
    pub fn open(path: impl AsRef<Path>) -> Result<Self>;
    pub fn path(&self) -> &Path;
    pub fn config(&self) -> &ChitaConfig;
    pub fn storage(&self) -> &dyn Storage;

    // Working tree
    pub fn status(&self) -> Result<StatusResult>;
    pub fn add(&mut self, paths: &[PathBuf]) -> Result<()>;
    pub fn remove(&mut self, paths: &[PathBuf]) -> Result<()>;

    // Commits
    pub fn commit(&mut self, message: &str, author: Option<AuthorInfo>) -> Result<CommitId>;

    // Branches
    pub fn create_branch(&self, name: &str, target: Option<CommitId>) -> Result<()>;
    pub fn delete_branch(&self, name: &str, force: bool) -> Result<()>;
    pub fn list_branches(&self) -> Result<Vec<BranchInfo>>;
    pub fn current_branch(&self) -> Result<Option<String>>;

    // Checkout
    pub fn checkout(&mut self, ref_name: &str) -> Result<()>;

    // History
    pub fn log(&self, options: LogOptions) -> Result<Vec<Commit>>;
    pub fn show_commit(&self, id: CommitId) -> Result<Commit>;

    // Diff
    pub fn diff(&self, from: Treeish, to: Treeish, options: DiffOptions) -> Result<DiffResult>;

    // Merge
    pub fn merge(&mut self, branch: &str, strategy: MergeStrategy) -> Result<MergeResult>;
    pub fn merge_abort(&mut self) -> Result<()>;
    pub fn merge_continue(&mut self, message: Option<String>) -> Result<CommitId>;
}

pub enum Treeish {
    Commit(CommitId),
    Branch(String),      // refs/heads/*
    Tag(String),         // refs/tags/*
    Head,                // current HEAD
    Index,               // staged changes
    Worktree,            // working tree
}
```

## Error Cases

| Error | Trigger | Handling |
|-------|---------|----------|
| RepositoryError::NotFound | Open non-existent repo | Return NotFound with path |
| RepositoryError::AlreadyExists | Init in non-empty .chita dir | Return AlreadyExists |
| RepositoryError::InvalidRef | Invalid branch/ref name | Return InvalidRef with details |
| RepositoryError::UnbornBranch | Checkout unborn branch | Return UnbornBranch, suggest init or create |
| RepositoryError::NotOnBranch | Operations requiring branch (merge) in detached HEAD | Return NotOnBranch |
| RepositoryError::UncommittedChanges | Checkout/merge would overwrite local changes | Return UncommittedChanges, suggest commit/stash |
| RepositoryError::Conflict | Merge conflicts detected | Return MergeResult::Conflicts with conflict list |
| RepositoryError::NothingToCommit | Commit with empty index (no staged changes) | Return NothingToCommit |
| RepositoryError::MergeInProgress | Operation not allowed during merge | Return MergeInProgress |
| RepositoryError::NoMergeInProgress | merge_abort/continue without active merge | Return NoMergeInProgress |

## Acceptance Criteria

- [ ] REQ-REPO-001 to REQ-REPO-018: All operations implemented and tested
- [ ] NFR-REPO-001 to NFR-REPO-007: Performance benchmarks pass
- [ ] Integration test: init → add → commit → branch → checkout → merge (fast-forward)
- [ ] Integration test: init → add → commit → branch → diverge → merge (conflict) → resolve → continue
- [ ] Integration test: log with all filter combinations
- [ ] Integration test: diff commit-to-commit, index-to-worktree, HEAD-to-worktree
- [ ] Property test: status round-trip (add → status → remove → status)
- [ ] Property test: commit signatures verify correctly
- [ ] Transactionality test: fail mid-operation, verify repo state unchanged