//! Repository lifecycle and core operations.

use chita_core::config::ChitaConfig;
use chita_core::ids::ObjectId;
use chita_core::traits::{Identity as CoreIdentity, IdentityProvider, Signer, Storage};
use chita_identity::{FsKeystore, Keystore, PrivateKey};
use chita_protocol::objects::{Commit, FileMode, Tree};
use chita_storage::index::IndexOps;
use chita_storage::FsStorage;
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::error::{RepositoryError, Result};

/// Repository struct for managing a Chita repository.
#[derive(Clone)]
pub struct Repository {
    path: PathBuf,
    config: ChitaConfig,
    storage: Arc<dyn Storage>,
    index: Arc<dyn IndexOps>,
    identity: Arc<dyn IdentityProvider>,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

impl ResetMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResetMode::Soft => "soft",
            ResetMode::Mixed => "mixed",
            ResetMode::Hard => "hard",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResetResult {
    pub target: String,
    pub commit_id: String,
    pub mode: String,
}
impl Repository {
    /// Initialize a new repository at the given path.
    ///
    /// Creates .chita/ directory, initial config, empty object store,
    /// and HEAD pointing to unborn refs/heads/main branch.
    pub async fn init(path: impl AsRef<Path>, config: ChitaConfig) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        // Check if .chita already exists
        let chita_dir = path.join(".chita");
        if chita_dir.exists() {
            return Err(RepositoryError::AlreadyExists { 
                path: chita_dir.display().to_string() 
            });
        }
        
        // Create the storage (this creates .chita/ directory structure)
        let storage = FsStorage::create(&chita_dir, config.clone()).await?;
        let config_toml = config.to_toml()
            .map_err(|error| RepositoryError::InvalidObject { details: error.to_string() })?;
        tokio::fs::write(chita_dir.join("config.toml"), config_toml).await
            .map_err(|error| RepositoryError::Io { details: error.to_string() })?;
        tokio::fs::create_dir_all(chita_dir.join("refs").join("heads")).await
            .map_err(|error| RepositoryError::Io { details: error.to_string() })?;
        tokio::fs::create_dir_all(chita_dir.join("refs").join("tags")).await
            .map_err(|error| RepositoryError::Io { details: error.to_string() })?;
        let index: Arc<dyn IndexOps> = storage.index_handle();
        
        // Create initial HEAD pointing to unborn main branch
        storage
            .transaction(|tx| {
                tx.set_symbolic_ref("HEAD".to_string(), "refs/heads/main".to_string());
                async { Ok(()) }
            })
            .await?;
        
        // Create real identity provider using FsKeystore
        let identities_dir = chita_dir.join("identities");
        let keystore = FsKeystore::new(identities_dir);
        let identity = Arc::new(FsIdentityProvider::new(keystore));
        
        Ok(Self {
            path,
            config,
            storage: Arc::new(storage),
            index,
            identity,
        })
    }
    
    /// Open an existing repository.
    ///
    /// Runs storage migrations and loads config.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let chita_dir = path.join(".chita");
        
        if !chita_dir.exists() {
            return Err(RepositoryError::NotFound { 
                path: chita_dir.display().to_string() 
            });
        }
        
        // Open the storage (runs migrations)
        let storage = FsStorage::open(&chita_dir).await?;
        let index: Arc<dyn IndexOps> = storage.index_handle();
        
        // Create real identity provider using FsKeystore
        let identities_dir = chita_dir.join("identities");
        let keystore = FsKeystore::new(identities_dir);
        let identity = Arc::new(FsIdentityProvider::new(keystore));
        
        Ok(Self {
            path,
            config: storage.config().clone(),
            storage: Arc::new(storage),
            index,
            identity,
        })
    }
    
    /// Get the repository path.
    pub fn path(&self) -> &Path {
        &self.path
    }
    
    /// Get the repository configuration.
    pub fn config(&self) -> &ChitaConfig {
        &self.config
    }
    
    /// Get the storage.
    pub fn storage(&self) -> &dyn Storage {
        self.storage.as_ref()
    }
    
    /// Get the identity provider.
    pub fn identity(&self) -> &dyn IdentityProvider {
        self.identity.as_ref()
    }

    /// Get staging index handle.
    pub fn index(&self) -> Arc<dyn chita_storage::index::IndexOps> {
        self.index.clone()
    }
    
    /// Create a commit with the given message and optional author.
    /// Uses the repository's storage and identity provider.
    pub async fn commit(
        &self,
        message: impl Into<String>,
        author: Option<chita_core::crypto::AuthorInfo>,
        sign: bool,
        _passphrase: Option<&str>,
    ) -> Result<chita_core::ids::CommitId> {
        // Get the current HEAD to find parent commit
        let head_commit = self.head_commit().await?;
        
        // Get the tree from the index
        let tree_id = self.build_tree_from_index().await?;
        
        // Build the commit using CommitBuilder
        let mut builder = crate::commit_builder::CommitBuilder::new(
            self.storage.clone(),
            self.identity.clone(),
        )
        .tree_id(tree_id)
        .message(message);
        
        if let Some(author) = author {
            builder = builder.author(author.clone()).committer(author);
        }
        
        if let Some(parent) = head_commit {
            builder = builder.parent(parent);
        }
        
        let commit_id = builder.sign(sign).build().await?;
        let head = self.storage.index().get_ref("HEAD").await?;
        let branch = head
            .and_then(|entry| entry.symbolic_target)
            .unwrap_or_else(|| "refs/heads/main".to_string());
        self.storage.index().set_ref(&branch, commit_id.into()).await?;

        let branch_name = branch
            .strip_prefix("refs/heads/")
            .unwrap_or(&branch)
            .to_string();
        crate::hooks::run_post_hook_warn(
            &self.path,
            "post-commit",
            &[
                ("CHITA_COMMIT", commit_id.to_string()),
                ("CHITA_BRANCH", branch_name),
            ],
        );
        Ok(commit_id)
    }

    /// Add files from the working tree to the index.
    pub async fn add(&self, pathspec: &str) -> Result<()> {
        let path = self.path.join(pathspec);
        crate::add_remove::add_files(
            self.storage.clone(),
            self.index.clone(),
            &self.path,
            &[path],
            crate::add_remove::AddOptions { recursive: true, ..Default::default() },
        )
        .await
    }

    /// Compute the staged, unstaged, and untracked working tree status.
    pub async fn status(&self) -> Result<crate::status::StatusResult> {
        let mut scanner = crate::status::FsWorktreeScanner::new(&self.path, self.index.clone());
        let mut status = crate::status::compute_status(self.index.clone(), &mut scanner).await?;
        let baseline = match self.head_commit().await? {
            Some(commit_id) => {
                let commit = self.load_commit(&commit_id.to_string()).await?;
                let mut entries = std::collections::HashMap::new();
                self.flatten_tree(commit.tree_id().into(), String::new(), &mut entries).await?;
                entries
            }
            None => std::collections::HashMap::new(),
        };
        status.staged = self.index.list().await?
            .into_iter()
            .filter(|entry| {
                baseline.get(&entry.path)
                    .map(|(object_id, mode)| *object_id != entry.object_id || *mode != entry.mode)
                    .unwrap_or(true)
            })
            .map(|entry| crate::status::StatusEntry {
                status: if baseline.contains_key(&entry.path) {
                    crate::status::StatusType::Modified
                } else {
                    crate::status::StatusType::Added
                },
                path: entry.path,
                object_id: entry.object_id,
                mode: entry.mode,
            })
            .collect();
        Ok(status)
    }

    /// Walk commit history from HEAD.
    pub async fn log(
        &self,
        limit: Option<usize>,
        since: Option<&str>,
        until: Option<&str>,
        revision_range: Option<&str>,
    ) -> Result<Vec<Commit>> {
        if let Some(spec) = revision_range {
            return Err(RepositoryError::InvalidRevSpec { spec: spec.to_string() });
        }

        let since = since.map(parse_date).transpose()?;
        let until = until.map(parse_date).transpose()?;
        let mut walker = crate::log::LogWalker::new(
            self.storage.clone(),
            crate::log::LogOptions { limit, since, until, ..Default::default() },
        );
        walker.init().await?;

        let mut commits = Vec::new();
        while let Some(commit) = walker.next().await? {
            commits.push(commit);
        }
        Ok(commits)
    }

    /// Load a commit by revision name or full object ID.
    pub async fn show_commit(&self, revision: &str) -> Result<Commit> {
        self.load_commit(revision).await
    }

    /// Load the root tree for a commit revision.
    pub async fn show_tree(&self, revision: &str) -> Result<Tree> {
        let commit = self.load_commit(revision).await?;
        let object_id: ObjectId = commit.tree_id().into();
        let data = self.storage.object_store().get(&object_id).await?
            .ok_or_else(|| RepositoryError::ObjectNotFound { id: object_id.to_hex() })?;
        Ok(chita_protocol::from_cbor(&data)?)
    }

    /// Load a file blob from a commit revision and repository-relative path.
    pub async fn show_blob(&self, revision: &str, path: &str) -> Result<Vec<u8>> {
        let commit = self.load_commit(revision).await?;
        let mut tree_id: ObjectId = commit.tree_id().into();
        let mut components = Vec::new();
        for component in path.split('/') {
            if !component.is_empty() {
                components.push(component.to_string());
            }
        }

        for (index, component) in components.iter().enumerate() {
            let tree_data = self.storage.object_store().get(&tree_id).await?
                .ok_or_else(|| RepositoryError::ObjectNotFound { id: tree_id.to_hex() })?;
            let tree: Tree = chita_protocol::from_cbor(&tree_data)?;
            let entry = tree.get_entry(component).ok_or_else(|| RepositoryError::ObjectNotFound {
                id: format!("{revision}:{path}"),
            })?;
            let object_id = entry.object_id;
            if index + 1 < components.len() {
                if entry.mode != FileMode::Directory {
                    return Err(RepositoryError::InvalidRevSpec {
                        spec: format!("{revision}:{path}"),
                    });
                }
                tree_id = object_id;
            } else {
                let blob_data = self.storage.object_store().get(&object_id).await?
                    .ok_or_else(|| RepositoryError::ObjectNotFound { id: object_id.to_hex() })?;
                return Ok(blob_data);
            }
        }

        Err(RepositoryError::InvalidRevSpec { spec: format!("{revision}:{path}") })
    }
    
    /// Get the current HEAD commit ID.
    pub async fn head_commit(&self) -> Result<Option<chita_core::ids::CommitId>> {
        let head_ref = self.storage.index().resolve_ref("HEAD").await?;
        match head_ref {
            Some(id) => {
                // Check if it's a commit
                let _obj_kind = chita_core::traits::ObjectKind::Commit;
                if self.storage.object_store().has(&id).await? {
                    // Could verify it's a commit by fetching and checking
                    Ok(Some(chita_core::ids::CommitId::from(id)))
                } else {
                    Ok(None)
                }
            }
            None => Ok(None),
        }
    }
    
    /// Build a tree from the current index.
    pub async fn build_tree_from_index(&self) -> Result<chita_core::ids::TreeId> {
        use crate::tree_builder::TreeBuilder;
        
        let index = self.storage.index();
        let entries = index.list_entries().await?;
        
        let mut tree_builder = TreeBuilder::new();
        for entry in entries {
            tree_builder.add_entry(entry.path, entry.object_id, entry.mode);
        }
        
        tree_builder.build(self.storage()).await
    }

    /// Create a new branch pointing at `target` (or HEAD when None).
    pub async fn create_branch(&self, name: &str, target: Option<chita_core::ids::CommitId>) -> Result<()> {
        let rm = crate::refs::RefManager::new(self.storage.index(), self.storage.as_ref());
        rm.create_branch(name, target).await
    }

    /// Delete a branch.
    pub async fn delete_branch(&self, name: &str, force: bool) -> Result<()> {
        let rm = crate::refs::RefManager::new(self.storage.index(), self.storage.as_ref());
        rm.delete_branch(name, force).await
    }

    /// List local branches.
    pub async fn list_branches(&self) -> Result<Vec<crate::refs::BranchInfo>> {
        let rm = crate::refs::RefManager::new(self.storage.index(), self.storage.as_ref());
        rm.list_branches().await
    }

    /// Get current branch name (None when detached/unborn).
    pub async fn current_branch(&self) -> Result<Option<String>> {
        let rm = crate::refs::RefManager::new(self.storage.index(), self.storage.as_ref());
        rm.current_branch().await
    }

    /// Checkout a branch or commit.
    pub async fn checkout(&self, target: &str, force: bool) -> Result<crate::checkout::CheckoutResult> {
        crate::checkout::checkout(
            &self.path,
            self.storage.clone(),
            self.storage.index(),
            self.index.clone(),
            target,
            crate::checkout::CheckoutOptions { force },
        )
        .await
    }

    /// Reset current HEAD (and optionally index/worktree) to a target revision.
    pub async fn reset(&self, target: &str, mode: ResetMode) -> Result<ResetResult> {
        // Resolve target to commit id
        let commit_id = self.resolve_revision(target).await?;
        let commit_hex = commit_id.to_hex();

        // Update HEAD / current branch ref
        let head = self.storage.index().get_ref("HEAD").await?;
        match head {
            Some(r) if r.symbolic => {
                let branch = r.symbolic_target.clone().ok_or(RepositoryError::InvalidRef { details: "Symbolic HEAD without target".to_string() })?;
                self.storage.index().set_ref(&branch, ObjectId::from(commit_id)).await?;
                // keep HEAD symbolic
            }
            _ => {
                // detached HEAD
                self.storage.index().set_ref("HEAD", ObjectId::from(commit_id)).await?;
            }
        }

        match mode {
            ResetMode::Soft => {}
            ResetMode::Mixed => {
                crate::checkout::reset_index_to_commit(self.storage.clone(), self.index.clone(), commit_id).await?;
            }
            ResetMode::Hard => {
                crate::checkout::update_worktree(&self.path, self.storage.clone(), self.index.clone(), commit_id).await?;
            }
        }

        Ok(ResetResult { target: target.to_string(), commit_id: commit_hex, mode: mode.as_str().to_string() })
    }

    /// Resolve a revision (HEAD, branch name, or commit hex) to CommitId.
    pub async fn resolve_revision(&self, rev: &str) -> Result<chita_core::ids::CommitId> {
        // HEAD
        if rev == "HEAD" {
            return self.head_commit().await?.ok_or(RepositoryError::InvalidRevSpec { spec: rev.to_string() });
        }
        // branch name
        let branch_ref = format!("refs/heads/{rev}");
        if let Some(obj) = self.storage.index().resolve_ref(&branch_ref).await? {
            return Ok(chita_core::ids::CommitId::from(obj));
        }
        // raw ref
        if let Some(obj) = self.storage.index().resolve_ref(rev).await? {
            return Ok(chita_core::ids::CommitId::from(obj));
        }
        // commit hex
        let id = chita_core::ids::CommitId::from_hex(rev).map_err(|_| RepositoryError::InvalidRevSpec { spec: rev.to_string() })?;
        if self.storage.object_store().has(&ObjectId::from(id)).await? {
            return Ok(id);
        }
        Err(RepositoryError::InvalidRevSpec { spec: rev.to_string() })
    }

    async fn load_commit(&self, revision: &str) -> Result<Commit> {
        let mut resolved = self.storage.index().resolve_ref(revision).await?;
        if resolved.is_none() && !revision.starts_with("refs/") {
            resolved = self.storage.index()
                .resolve_ref(&format!("refs/heads/{revision}"))
                .await?;
        }
        let object_id = match resolved {
            Some(id) => id,
            None => ObjectId::from_hex(revision)
                .map_err(|_| RepositoryError::InvalidRevSpec { spec: revision.to_string() })?,
        };
        let data = self.storage.object_store().get(&object_id).await?
            .ok_or_else(|| RepositoryError::ObjectNotFound { id: object_id.to_hex() })?;
        Ok(chita_protocol::from_cbor(&data)?)
    }

    fn flatten_tree<'a>(
        &'a self,
        tree_id: ObjectId,
        prefix: String,
        entries: &'a mut std::collections::HashMap<String, (ObjectId, FileMode)>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let data = self.storage.object_store().get(&tree_id).await?
                .ok_or_else(|| RepositoryError::ObjectNotFound { id: tree_id.to_hex() })?;
            let tree: Tree = chita_protocol::from_cbor(&data)?;
            for entry in tree.entries() {
                let path = if prefix.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{prefix}/{}", entry.name)
                };
                if entry.mode == FileMode::Directory {
                    self.flatten_tree(entry.object_id, path, entries).await?;
                } else {
                    entries.insert(path, (entry.object_id, entry.mode));
                }
            }
            Ok(())
        })
    }
}

fn parse_date(value: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|date| date.with_timezone(&Utc))
        .map_err(|_| RepositoryError::InvalidRevSpec { spec: value.to_string() })
}

/// Real identity provider using FsKeystore from chita-identity.
struct FsIdentityProvider {
    keystore: FsKeystore,
}

impl FsIdentityProvider {
    fn new(keystore: FsKeystore) -> Self {
        Self { keystore }
    }
}

#[async_trait::async_trait]
impl IdentityProvider for FsIdentityProvider {
    async fn current_identity(&self) -> chita_core::Result<CoreIdentity> {
        // Get default identity from config
        let default_name = self.keystore.list().await
            .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?
            .first()
            .cloned();
        
        match default_name {
            Some(name) => {
                // Try to load with empty passphrase first (for testing)
                // In real usage, passphrase would come from CLI/env/TTY
                match self.keystore.load(&name, "").await {
                    Ok(private_key) => Ok(core_identity(name, &private_key)),
                    Err(_) => Err(chita_core::error::ChitaError::IdentityError("No default identity loaded".to_string())),
                }
            }
            None => Err(chita_core::error::ChitaError::IdentityError("No identities found".to_string())),
        }
    }
    
    async fn list_identities(&self) -> chita_core::Result<Vec<CoreIdentity>> {
        let names = self.keystore.list().await
            .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?;
        let mut identities = Vec::new();
        for name in names {
            if let Ok(private_key) = self.keystore.load(&name, "").await {
                identities.push(core_identity(name, &private_key));
            }
        }
        Ok(identities)
    }
    
    async fn generate_identity(&self, name: &str, passphrase: Option<&str>) -> chita_core::Result<CoreIdentity> {
        let passphrase = passphrase.unwrap_or("");
        let private_key = PrivateKey::generate();
        self.keystore.store(name, &private_key, passphrase).await
            .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?;
        Ok(core_identity(name.to_string(), &private_key))
    }
    
    async fn load_identity(&self, name: &str, passphrase: &str) -> chita_core::Result<CoreIdentity> {
        let private_key = self.keystore.load(name, passphrase).await
            .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?;
        Ok(core_identity(name.to_string(), &private_key))
    }

    async fn signer(&self) -> chita_core::Result<Box<dyn Signer>> {
        // Get the default identity name
        let names = self.keystore.list().await
            .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?;
        let name = names.first()
            .ok_or_else(|| chita_core::error::ChitaError::IdentityError("No identities available".into()))?;
        
        // Resolve passphrase using proper priority: CLI flag > ENV > TTY
        let passphrase = chita_identity::passphrase::resolve_passphrase(
            None,
            Some("CHITA_KEYSTORE_PASS"),
            "Passphrase: ",
        )
        .map_err(|error| chita_core::error::ChitaError::identity_error(error.to_string()))?;
        
        // Load the private key with resolved passphrase
        let private_key = self.keystore.load(name, &passphrase).await
            .map_err(|_| chita_core::error::ChitaError::IdentityError("Failed to load private key for signing".into()))?;
        
        // Create a signer from the private key
        let signer = PrivateKeySigner::new(private_key);
        Ok(Box::new(signer))
    }
}

fn core_identity(name: String, private_key: &PrivateKey) -> CoreIdentity {
    let public_key = private_key.public_key();
    CoreIdentity {
        name,
        peer_id: public_key.to_did(),
        public_key: public_key.to_bytes().to_vec(),
        algorithm: chita_core::crypto::SignatureAlgorithm::Ed25519,
        created_at: chrono::Utc::now(),
    }
}

/// Signer implementation using PrivateKey from chita-identity
struct PrivateKeySigner {
    private_key: PrivateKey,
    public_key: [u8; 32],
}

impl PrivateKeySigner {
    fn new(private_key: PrivateKey) -> Self {
        let public_key = private_key.public_key().to_bytes();
        Self { private_key, public_key }
    }
}

#[async_trait::async_trait]
impl Signer for PrivateKeySigner {
    async fn sign(&self, data: &[u8]) -> chita_core::Result<chita_core::crypto::Signature> {
        Ok(self.private_key.sign(data).to_core())
    }

    fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    fn algorithm(&self) -> chita_core::crypto::SignatureAlgorithm {
        chita_core::crypto::SignatureAlgorithm::Ed25519
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use tempfile::tempdir;
    
    #[tokio::test]
    async fn test_repository_init_creates_chita_dir() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let _repo = Repository::init(temp_dir.path(), config).await.unwrap();
        
        // Verify .chita directory exists
        let chita_dir = temp_dir.path().join(".chita");
        assert!(chita_dir.exists());
        assert!(chita_dir.is_dir());
        
        // Verify storage.db exists
        assert!(chita_dir.join("storage.db").exists());
        
        // Verify objects directory exists
        assert!(chita_dir.join("objects").exists());
    }
    
    #[tokio::test]
    async fn test_repository_init_creates_head_ref() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let repo = Repository::init(temp_dir.path(), config).await.unwrap();
        
        // Verify HEAD is a symbolic ref pointing to refs/heads/main
        let index = repo.storage().index();
        // HEAD is stored as a symbolic ref in the index/refs
        let refs = index.list_refs("HEAD").await.unwrap();
        assert!(!refs.is_empty());
        // The ref should be symbolic pointing to refs/heads/main
    }
    
    #[tokio::test]
    async fn test_repository_init_unborn_main_branch() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        let repo = Repository::init(temp_dir.path(), config).await.unwrap();
        
        // The main branch should be unborn (no commit yet)
        let index = repo.storage().index();
        let main_ref = index.get_ref("refs/heads/main").await.unwrap();
        // Should not exist yet (unborn)
        assert!(main_ref.is_none());
    }
    
    #[tokio::test]
    async fn test_repository_init_fails_if_already_exists() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        // First init should succeed
        Repository::init(temp_dir.path(), config.clone()).await.unwrap();
        
        // Second init should fail
        let result = Repository::init(temp_dir.path(), config).await;
        assert!(result.is_err());
        match result {
            Err(RepositoryError::AlreadyExists { .. }) => {}
            _ => panic!("Expected AlreadyExists error"),
        }
    }
    
    #[tokio::test]
    async fn test_repository_open_existing() {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        
        // Init first
        Repository::init(temp_dir.path(), config).await.unwrap();
        
        // Then open
        let repo = Repository::open(temp_dir.path()).await.unwrap();
        
        assert_eq!(repo.path(), temp_dir.path());
        assert_eq!(repo.config().core.repository_format_version, 1);
    }
    
    #[tokio::test]
    async fn test_repository_open_fails_if_not_exists() {
        let temp_dir = tempdir().unwrap();
        // Don't init, just try to open
        
        let result = Repository::open(temp_dir.path()).await;
        assert!(result.is_err());
        match result {
            Err(RepositoryError::NotFound { .. }) => {}
            _ => panic!("Expected NotFound error"),
        }
    }
}