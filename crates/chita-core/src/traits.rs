//! Core traits for Chita.
//!
//! This module defines the fundamental abstractions that enable different
//! implementations of storage, identity, signing, and verification.

use crate::config::ChitaConfig;
use crate::crypto::{PeerId, Signature, SignatureAlgorithm};
use crate::error::Result;
use crate::ids::ObjectId;
use async_trait::async_trait;
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};

/// Object kind for storage operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectKind {
    Commit,
    Tree,
    Blob,
    Tag,
}

impl ObjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
            Self::Tag => "tag",
        }
    }
}

/// Trait for content-addressable object storage.
#[async_trait]
pub trait ObjectStore: Send + Sync {
    /// Store an object and return its ObjectId.
    async fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId>;

    /// Retrieve an object by its ObjectId.
    async fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>>;

    /// Check if an object exists.
    async fn has(&self, id: &ObjectId) -> Result<bool>;

    /// Delete an object.
    async fn delete(&self, id: &ObjectId) -> Result<()>;

    /// List objects with a given prefix.
    async fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>>;
}

/// Index entry for a reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefEntry {
    /// The reference name
    pub name: String,
    /// The object ID this reference points to
    pub target: ObjectId,
    /// Whether this is a symbolic reference
    pub symbolic: bool,
    /// If symbolic, the target reference name
    pub symbolic_target: Option<String>,
}

/// Trait for reference index operations.
#[async_trait]
pub trait Index: Send + Sync {
    /// Get a reference by name.
    async fn get_ref(&self, name: &str) -> Result<Option<RefEntry>>;

    /// Set a reference to point to an object.
    async fn set_ref(&self, name: &str, target: ObjectId) -> Result<()>;

    /// Delete a reference.
    async fn delete_ref(&self, name: &str) -> Result<()>;

    /// List all references with a given prefix.
    async fn list_refs(&self, prefix: &str) -> Result<Vec<RefEntry>>;

    /// Create a symbolic reference.
    async fn set_symbolic_ref(&self, name: &str, target: &str) -> Result<()>;

    /// Resolve a symbolic reference to its ultimate target.
    async fn resolve_ref(&self, name: &str) -> Result<Option<ObjectId>>;

    /// List all index entries (staged files).
    async fn list_entries(&self) -> Result<Vec<IndexEntry>>;
}

/// An entry in the index (staging area).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    /// File path relative to repository root
    pub path: String,
    /// Object ID of the staged content
    pub object_id: ObjectId,
    /// File mode
    pub mode: u32,
}

/// Transaction for atomic operations.
pub struct Transaction {
    operations: Vec<TransactionOp>,
}

/// Transaction operation types.
#[doc(hidden)]
pub enum TransactionOp {
    PutObject { kind: ObjectKind, data: Vec<u8>, id: ObjectId },
    DeleteObject { id: ObjectId },
    SetRef { name: String, target: ObjectId },
    DeleteRef { name: String },
    SetSymbolicRef { name: String, target: String },
}

impl Transaction {
    /// Create a new empty transaction.
    pub fn new() -> Self {
        Self { operations: Vec::new() }
    }

    /// Add a put object operation.
    pub fn put_object(&mut self, kind: ObjectKind, data: Vec<u8>, id: ObjectId) {
        self.operations.push(TransactionOp::PutObject { kind, data, id });
    }

    /// Add a delete object operation.
    pub fn delete_object(&mut self, id: ObjectId) {
        self.operations.push(TransactionOp::DeleteObject { id });
    }

    /// Add a set reference operation.
    pub fn set_ref(&mut self, name: String, target: ObjectId) {
        self.operations.push(TransactionOp::SetRef { name, target });
    }

    /// Add a delete reference operation.
    pub fn delete_ref(&mut self, name: String) {
        self.operations.push(TransactionOp::DeleteRef { name });
    }

    /// Add a set symbolic reference operation.
    pub fn set_symbolic_ref(&mut self, name: String, target: String) {
        self.operations.push(TransactionOp::SetSymbolicRef { name, target });
    }

    #[doc(hidden)]
    pub fn into_operations(self) -> Vec<TransactionOp> {
        self.operations
    }
}

impl Default for Transaction {
    fn default() -> Self {
        Self::new()
    }
}

/// Unified storage trait combining object store, index, and config.
#[async_trait]
pub trait Storage: Send + Sync {
    /// Get the object store.
    fn object_store(&self) -> &dyn ObjectStore;

    /// Get the index.
    fn index(&self) -> &dyn Index;

    /// Get the configuration.
    fn config(&self) -> ChitaConfig;

    /// Execute a transaction atomically.
    async fn transaction<T, F, Fut>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Transaction) -> Fut + Send,
        Fut: std::future::Future<Output = Result<T>> + Send,
        T: Send,
        Self: Sized;
}

/// Identity information.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Identity name
    pub name: String,
    /// Peer ID (DID:key)
    pub peer_id: PeerId,
    /// Public key bytes
    pub public_key: Vec<u8>,
    /// Signature algorithm
    pub algorithm: SignatureAlgorithm,
    /// Creation timestamp
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Trait for identity management.
#[async_trait]
pub trait IdentityProvider: Send + Sync {
    /// Get the current active identity.
    async fn current_identity(&self) -> Result<Identity>;

    /// List all available identities.
    async fn list_identities(&self) -> Result<Vec<Identity>>;

    /// Generate a new identity.
    async fn generate_identity(&self, name: &str, passphrase: Option<&str>) -> Result<Identity>;

    /// Load an identity by name.
    async fn load_identity(&self, name: &str, passphrase: &str) -> Result<Identity>;

    /// Get a signer for the current identity.
    async fn signer(&self) -> Result<Box<dyn Signer>>;
}

/// Trait for signing data.
#[async_trait]
pub trait Signer: Send + Sync {
    /// Sign data and return a signature.
    async fn sign(&self, data: &[u8]) -> Result<Signature>;

    /// Get the public key bytes.
    fn public_key(&self) -> &[u8];

    /// Get the signature algorithm.
    fn algorithm(&self) -> SignatureAlgorithm;
}

/// Trait for verifying signatures.
#[async_trait]
pub trait Verifier: Send + Sync {
    /// Verify a signature against data and a public key.
    async fn verify(&self, data: &[u8], sig: &Signature, pubkey: &[u8]) -> Result<bool>;
}

/// A simple in-memory signer implementation for testing.
pub struct MemorySigner {
    signing_key: SigningKey,
    verifying_key: VerifyingKey,
}

impl MemorySigner {
    /// Create a new MemorySigner from a signing key.
    pub fn new(signing_key: SigningKey) -> Self {
        let verifying_key = signing_key.verifying_key();
        Self { signing_key, verifying_key }
    }

    /// Generate a new random MemorySigner.
    pub fn generate() -> Self {
        let mut csprng = OsRng;
        let mut secret_bytes = [0u8; 32];
        csprng.fill_bytes(&mut secret_bytes);
        let signing_key = SigningKey::from_bytes(&secret_bytes);
        let verifying_key = signing_key.verifying_key();
        Self { signing_key, verifying_key }
    }
}

#[async_trait]
impl Signer for MemorySigner {
    async fn sign(&self, data: &[u8]) -> Result<Signature> {
        use ed25519_dalek::Signer;
        let signature: ed25519_dalek::Signature = self.signing_key.sign(data);
        Ok(Signature::new_ed25519(
            *self.verifying_key.as_bytes(),
            signature.to_bytes(),
        ))
    }

    fn public_key(&self) -> &[u8] {
        self.verifying_key.as_bytes()
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        SignatureAlgorithm::Ed25519
    }
}

/// A simple in-memory verifier implementation.
pub struct MemoryVerifier;

#[async_trait]
impl Verifier for MemoryVerifier {
    async fn verify(&self, data: &[u8], sig: &Signature, _pubkey: &[u8]) -> Result<bool> {
        sig.verify(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_object_kind_serialization() {
        let kind = ObjectKind::Commit;
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, "\"Commit\"");
        let parsed: ObjectKind = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ObjectKind::Commit);
    }

    #[test]
    fn test_object_kind_as_str() {
        assert_eq!(ObjectKind::Commit.as_str(), "commit");
        assert_eq!(ObjectKind::Tree.as_str(), "tree");
        assert_eq!(ObjectKind::Blob.as_str(), "blob");
        assert_eq!(ObjectKind::Tag.as_str(), "tag");
    }

    #[test]
    fn test_transaction_operations() {
        let mut tx = Transaction::new();
        let id = ObjectId::from_bytes([0x42; 32]);
        tx.put_object(ObjectKind::Blob, b"data".to_vec(), id);
        tx.set_ref("refs/heads/main".to_string(), id);
        assert_eq!(tx.operations.len(), 2);
    }

    #[tokio::test]
    async fn test_memory_signer() {
        let signer = MemorySigner::generate();
        let data = b"test data";
        let sig = signer.sign(data).await.unwrap();
        assert_eq!(sig.algorithm(), SignatureAlgorithm::Ed25519);
        assert_eq!(sig.public_key(), signer.public_key());
    }

    #[tokio::test]
    async fn test_memory_verifier() {
        let signer = MemorySigner::generate();
        let verifier = MemoryVerifier;
        let data = b"test data";
        let sig = signer.sign(data).await.unwrap();
        
        let result = verifier.verify(data, &sig, signer.public_key()).await.unwrap();
        assert!(result);
        
        let result = verifier.verify(b"wrong", &sig, signer.public_key()).await.unwrap();
        assert!(!result);
    }
}