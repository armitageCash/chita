//! Commit builder for creating signed commits.

use chita_core::crypto::AuthorInfo;
use chita_core::ids::{CommitId, TreeId};
use chita_core::traits::{IdentityProvider, ObjectKind, Storage, Signer};
use chita_protocol::objects::Commit;
use std::sync::Arc;

use crate::error::{RepositoryError, Result};

/// Builder for creating commits with all necessary metadata.
pub struct CommitBuilder {
    tree_id: Option<TreeId>,
    parents: Vec<CommitId>,
    author: Option<AuthorInfo>,
    committer: Option<AuthorInfo>,
    message: Option<String>,
    sign: bool,
    storage: Arc<dyn Storage>,
    identity: Arc<dyn IdentityProvider>,
}

impl CommitBuilder {
    /// Create a new commit builder.
    pub fn new(storage: Arc<dyn Storage>, identity: Arc<dyn IdentityProvider>) -> Self {
        Self {
            tree_id: None,
            parents: Vec::new(),
            author: None,
            committer: None,
            message: None,
            sign: true,
            storage,
            identity,
        }
    }
    
    /// Set the tree ID for the commit.
    pub fn tree_id(mut self, tree_id: TreeId) -> Self {
        self.tree_id = Some(tree_id);
        self
    }
    
    /// Set parent commit IDs.
    pub fn parents(mut self, parents: Vec<CommitId>) -> Self {
        self.parents = parents;
        self
    }
    
    /// Add a single parent.
    pub fn parent(mut self, parent: CommitId) -> Self {
        self.parents.push(parent);
        self
    }
    
    /// Set the author info.
    pub fn author(mut self, author: AuthorInfo) -> Self {
        self.author = Some(author);
        self
    }
    
    /// Set the committer info.
    pub fn committer(mut self, committer: AuthorInfo) -> Self {
        self.committer = Some(committer);
        self
    }
    
    /// Set the commit message.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
    
    /// Whether to sign the commit (default: true).
    pub fn sign(mut self, sign: bool) -> Self {
        self.sign = sign;
        self
    }
    
    /// Build and persist the commit.
    pub async fn build(self) -> Result<CommitId> {
        let tree_id = self.tree_id.ok_or(RepositoryError::InvalidObject { 
            details: "tree_id is required".to_string() 
        })?;
        
        let message = self.message.ok_or(RepositoryError::InvalidObject { 
            details: "message is required".to_string() 
        })?;
        
        // Get author from config if not provided
        let author = self.author.unwrap_or_else(|| self.storage.config().user.clone());
        let committer = self.committer.unwrap_or_else(|| author.clone());
        
        // Create commit object
        let mut commit = Commit::new(
            tree_id,
            self.parents,
            author,
            committer,
            message,
            None, // signature will be added below
        );
        
        // Sign the commit if requested
        let signature = if self.sign {
            let _identity = self.identity.current_identity().await
                .map_err(|e| RepositoryError::Core(e.into()))?;
            
            // Create signature data (canonical commit without signature)
            let sig_data = commit.signing_data()?;
            
            // Get signer from identity's private key
            // The IdentityProvider should provide a Signer
            let signer: Box<dyn Signer> = self.identity.signer().await
                .map_err(|e| RepositoryError::Core(e.into()))?;
            
            let signature = signer.sign(&sig_data).await
                .map_err(|e| RepositoryError::Core(e.into()))?;
            Some(signature)
        } else {
            None
        };
        
        commit = Commit::new(
            commit.tree_id(),
            commit.parent_ids().to_vec(),
            commit.author().clone(),
            commit.committer().clone(),
            commit.message().to_string(),
            signature,
        );
        
        // Validate commit
        commit.validate()
            .map_err(|e| RepositoryError::InvalidObject { details: e.to_string() })?;
        
        // Persist commit to object store
        let commit_data = chita_protocol::to_cbor(&commit)?;
        let object_id = self.storage.object_store().put(ObjectKind::Commit, &commit_data).await
            .map_err(|e| RepositoryError::Core(e.into()))?;
        let commit_id = CommitId::from(object_id);
        
        // Verify it was stored
        let stored = self.storage.object_store().get(&object_id).await
            .map_err(|e| RepositoryError::Core(e.into()))?;
        
        if stored.is_none() {
            return Err(RepositoryError::ObjectNotFound { 
                id: commit_id.to_hex() 
            });
        }
        
        Ok(commit_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use chita_core::crypto::AuthorInfo;
    use chita_core::ids::{CommitId, TreeId};
    use chita_core::traits::{MemorySigner, Storage};
    use chita_identity::generate_identity;
    use chita_protocol::objects::Commit;
    use chita_storage::FsStorage;
    use std::sync::Arc;
    use tempfile::tempdir;
    
    async fn setup_storage() -> (tempfile::TempDir, Arc<dyn Storage>) {
        let temp_dir = tempdir().unwrap();
        let config = ChitaConfig::default();
        let storage = FsStorage::create(temp_dir.path(), config).await.unwrap();
        (temp_dir, Arc::new(storage))
    }
    
    fn test_identity() -> Arc<dyn IdentityProvider> {
        let identity = generate_identity("test").unwrap();
        Arc::new(MockIdentityProvider {
            identity: chita_core::traits::Identity {
                name: identity.name,
                peer_id: identity.peer_id,
                public_key: identity.public_key.to_bytes().to_vec(),
                algorithm: chita_core::crypto::SignatureAlgorithm::Ed25519,
                created_at: identity.created_at,
            },
        })
    }

    struct MockIdentityProvider {
        identity: chita_core::traits::Identity,
    }
    
    #[async_trait::async_trait]
    impl IdentityProvider for MockIdentityProvider {
        async fn current_identity(&self) -> chita_core::Result<chita_core::traits::Identity> {
            Ok(self.identity.clone())
        }
        
        async fn list_identities(&self) -> chita_core::Result<Vec<chita_core::traits::Identity>> {
            Ok(vec![self.identity.clone()])
        }
        
        async fn generate_identity(&self, _name: &str, _passphrase: Option<&str>) -> chita_core::Result<chita_core::traits::Identity> {
            Err(chita_core::error::ChitaError::NotImplemented("MockIdentityProvider::generate_identity".to_string()))
        }
        
        async fn load_identity(&self, _name: &str, _passphrase: &str) -> chita_core::Result<chita_core::traits::Identity> {
            Err(chita_core::error::ChitaError::NotImplemented("MockIdentityProvider::load_identity".to_string()))
        }

        async fn signer(&self) -> chita_core::Result<Box<dyn Signer>> {
            Ok(Box::new(MemorySigner::generate()))
        }
    }
    
    #[tokio::test]
    async fn test_commit_builder_requires_tree_id() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let result = CommitBuilder::new(storage, identity)
            .parents(vec![])
            .author(AuthorInfo::default())
            .committer(AuthorInfo::default())
            .message("Test commit")
            .build()
            .await;
        
        assert!(result.is_err());
    }
    
    #[tokio::test]
    async fn test_commit_builder_requires_message() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let result = CommitBuilder::new(storage, identity)
            .tree_id(TreeId::from_data(b"tree"))
            .author(AuthorInfo::default())
            .committer(AuthorInfo::default())
            .build()
            .await;
        
        assert!(result.is_err());
    }
    
    #[tokio::test]
    async fn test_commit_builder_creates_root_commit() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let tree_id = TreeId::from_data(b"test tree");
        
        let commit_id = CommitBuilder::new(storage.clone(), identity)
            .tree_id(tree_id)
            .message("Initial commit")
            .build()
            .await
            .unwrap();
        
        // Verify commit was stored
        let commit_data = storage.object_store().get(&commit_id.into()).await.unwrap();
        assert!(commit_data.is_some());
        
        // Deserialize and verify
        let commit: Commit = chita_protocol::from_cbor(&commit_data.unwrap()).unwrap();
        assert_eq!(commit.tree_id(), tree_id);
        assert!(commit.is_root());
        assert_eq!(commit.message(), "Initial commit");
        assert!(commit.signature().is_some());
    }
    
    #[tokio::test]
    async fn test_commit_builder_with_parents() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let tree_id = TreeId::from_data(b"test tree");
        let parent_id = CommitId::from_data(b"parent commit");
        
        let commit_id = CommitBuilder::new(storage.clone(), identity)
            .tree_id(tree_id)
            .parent(parent_id)
            .message("Child commit")
            .build()
            .await
            .unwrap();
        
        let commit_data = storage.object_store().get(&commit_id.into()).await.unwrap();
        let commit: Commit = chita_protocol::from_cbor(&commit_data.unwrap()).unwrap();
        
        assert_eq!(commit.parent_ids().len(), 1);
        assert_eq!(commit.parent_ids()[0], parent_id);
    }
    
    #[tokio::test]
    async fn test_commit_builder_with_custom_author() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let author = AuthorInfo {
            name: "Custom Author".to_string(),
            email: "custom@example.com".to_string(),
            timestamp: chrono::Utc::now(),
            tz_offset: 0,
        };
        
        let commit_id = CommitBuilder::new(storage.clone(), identity)
            .tree_id(TreeId::from_data(b"tree"))
            .author(author.clone())
            .committer(author.clone())
            .message("Custom author commit")
            .build()
            .await
            .unwrap();
        
        let commit_data = storage.object_store().get(&commit_id.into()).await.unwrap();
        let commit: Commit = chita_protocol::from_cbor(&commit_data.unwrap()).unwrap();
        
        assert_eq!(commit.author().name, "Custom Author");
        assert_eq!(commit.author().email, "custom@example.com");
    }
    
    #[tokio::test]
    async fn test_commit_builder_unsigned() {
        let (_temp_dir, storage) = setup_storage().await;
        let identity = test_identity();
        
        let commit_id = CommitBuilder::new(storage.clone(), identity)
            .tree_id(TreeId::from_data(b"tree"))
            .message("Unsigned commit")
            .sign(false)
            .build()
            .await
            .unwrap();
        
        let commit_data = storage.object_store().get(&commit_id.into()).await.unwrap();
        let commit: Commit = chita_protocol::from_cbor(&commit_data.unwrap()).unwrap();
        
        assert!(commit.signature().is_none());
    }
}