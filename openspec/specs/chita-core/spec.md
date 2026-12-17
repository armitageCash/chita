# Spec: chita-core

## Overview

chita-core provides the foundational zero-dependency types and traits that all other Chita crates depend on. It defines content-addressable object identifiers (ObjectId, CommitId, TreeId, BlobId, TagId), peer and reference naming (PeerId, BranchName, RefName), cryptographic primitives (Signature, AuthorInfo), a unified error hierarchy (ChitaError), and core abstraction traits (ObjectStore, Storage, IdentityProvider, Signer, Verifier). It also provides ChitaConfig for TOML-based configuration. chita-core has ZERO internal crate dependencies — only external deps: blake3, ed25519-dalek, serde, thiserror, chrono, uuid, bytes, parking_lot, dashmap, once_cell.

## Requirements

### Functional

- REQ-CORE-001: The system MUST define ObjectId as a BLAKE3 hash (32 bytes) with domain separation for commits, trees, blobs, and tags.
- REQ-CORE-002: The system MUST provide CommitId, TreeId, BlobId, TagId as newtype wrappers around ObjectId with type safety.
- REQ-CORE-003: The system MUST define PeerId as an Ed25519 public key derived identifier (DID:key format).
- REQ-CORE-004: The system MUST define BranchName and RefName with validation (UTF-8, no control chars, no leading/trailing whitespace, no ".." sequences).
- REQ-CORE-005: The system MUST define Signature struct containing algorithm identifier, public key bytes, and signature bytes.
- REQ-CORE-006: The system MUST define AuthorInfo with name, email, timestamp (chrono::DateTime<Utc>), and timezone offset.
- REQ-CORE-007: The system MUST provide ChitaError enum with variants: Io, Serialization, InvalidObject, NotFound, InvalidRef, SignatureVerificationFailed, IdentityError, StorageError, ConfigError, ProtocolError, and Internal.
- REQ-CORE-008: The system MUST define ObjectStore trait with methods: put(kind, data) -> ObjectId, get(id) -> Option<Vec<u8>>, has(id) -> bool, delete(id) -> Result<()>, list(prefix) -> Vec<ObjectId>.
- REQ-CORE-009: The system MUST define Storage trait unifying object store, index, and config access with transactional semantics.
- REQ-CORE-010: The system MUST define IdentityProvider trait with methods: current_identity() -> Identity, list_identities() -> Vec<Identity>, generate_identity(name) -> Identity.
- REQ-CORE-011: The system MUST define Signer trait with sign(data) -> Signature and Verifier trait with verify(data, sig, pubkey) -> bool.
- REQ-CORE-012: The system MUST provide ChitaConfig struct with fields: user (AuthorInfo), core (repository_format_version, object_format_version), storage (backend, path), identity (default_identity), network (listen_addr, bootstrap_peers).
- REQ-CORE-013: The system MUST support TOML serialization/deserialization for ChitaConfig with sensible defaults.

### Non-Functional

- NFR-CORE-001: chita-core MUST compile with zero internal crate dependencies (no chita-* deps in Cargo.toml).
- NFR-CORE-002: All types MUST implement Serialize/Deserialize for CBOR, MessagePack, and JSON via serde.
- NFR-CORE-003: ObjectId hashing MUST use keyed BLAKE3 with domain separation tags (b"chita/commit/v1", b"chita/tree/v1", b"chita/blob/v1", b"chita/tag/v1").
- NFR-CORE-004: Error types MUST implement std::error::Error, Send, Sync, 'static and provide actionable error messages.
- NFR-CORE-005: Traits MUST be object-safe where possible to enable dynamic dispatch.

## Scenarios (Given/When/Then)

### Scenario: Create and validate ObjectId from raw bytes
**Given** a 32-byte BLAKE3 hash computed with domain tag b"chita/blob/v1"
**When** constructing BlobId::from_bytes(bytes)
**Then** the BlobId wraps the ObjectId correctly
**And** BlobId::as_bytes() returns the original 32 bytes

### Scenario: Validate BranchName rejects invalid names
**Given** branch name strings: "feature/new", "main", "refs/heads/main", "feature..name", " feature", "feature "
**When** parsing via BranchName::new(string)
**Then** "feature/new" and "main" succeed
**And** "refs/heads/main", "feature..name", " feature", "feature " return InvalidRef error

### Scenario: ChitaError provides actionable context
**Given** a StorageError::Io underlying std::io::Error with kind NotFound
**When** formatting the error via Display
**Then** output includes "storage I/O error: entity not found" with file path context

### Scenario: ChitaConfig round-trips through TOML
**Given** a ChitaConfig with all fields populated
**When** serializing to TOML string and deserializing back
**Then** all fields match original values
**And** missing optional fields use documented defaults

### Scenario: ObjectStore trait bounds enable dyn dispatch
**Given** a FsObjectStore implementing ObjectStore
**When** storing as Box<dyn ObjectStore>
**When** calling put/get/has methods
**Then** calls dispatch correctly without type erasure issues

## Data Models

```rust
// Object identifiers with domain separation
pub struct ObjectId([u8; 32]);  // BLAKE3 hash
pub struct CommitId(ObjectId);   // domain: b"chita/commit/v1"
pub struct TreeId(ObjectId);     // domain: b"chita/tree/v1"
pub struct BlobId(ObjectId);     // domain: b"chita/blob/v1"
pub struct TagId(ObjectId);      // domain: b"chita/tag/v1"

pub struct PeerId(String);       // DID:key format (did:key:z...)

pub struct BranchName(String);   // validated: no ctrl, no "..", no leading/trailing ws
pub struct RefName(String);      // validated: refs/(heads|tags|remotes)/...

pub struct Signature {
    algorithm: SignatureAlgorithm,  // Ed25519, Ed25519ph
    public_key: Vec<u8>,            // 32 bytes Ed25519 public key
    signature: Vec<u8>,             // 64 bytes Ed25519 signature
}

pub struct AuthorInfo {
    name: String,
    email: String,
    timestamp: DateTime<Utc>,
    tz_offset: i32,  // minutes from UTC
}

pub enum ChitaError {
    Io(std::io::Error),
    Serialization(String),
    InvalidObject(String),
    NotFound { kind: String, id: ObjectId },
    InvalidRef(String),
    SignatureVerificationFailed(String),
    IdentityError(String),
    StorageError(String),
    ConfigError(String),
    ProtocolError(String),
    Internal(String),
}

pub struct ChitaConfig {
    user: AuthorInfo,
    core: CoreConfig,
    storage: StorageConfig,
    identity: IdentityConfig,
    network: NetworkConfig,
}

pub struct CoreConfig {
    repository_format_version: u32,
    object_format_version: u32,
}

pub struct StorageConfig {
    backend: StorageBackend,  // Filesystem | RocksDb
    path: PathBuf,
}

pub struct IdentityConfig {
    default_identity: Option<String>,
}

pub struct NetworkConfig {
    listen_addr: Option<String>,
    bootstrap_peers: Vec<String>,
}

pub enum StorageBackend { Filesystem, RocksDb }
pub enum SignatureAlgorithm { Ed25519, Ed25519ph }
```

## API / Interface

```rust
pub trait ObjectStore: Send + Sync {
    fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId>;
    fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>>;
    fn has(&self, id: &ObjectId) -> Result<bool>;
    fn delete(&self, id: &ObjectId) -> Result<()>;
    fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>>;
}

pub trait Storage: Send + Sync {
    fn object_store(&self) -> &dyn ObjectStore;
    fn index(&self) -> &dyn Index;
    fn config(&self) -> &ChitaConfig;
    fn transaction<T>(&self, f: impl FnOnce(&mut Transaction) -> Result<T>) -> Result<T>;
}

pub trait IdentityProvider: Send + Sync {
    fn current_identity(&self) -> Result<Identity>;
    fn list_identities(&self) -> Result<Vec<Identity>>;
    fn generate_identity(&self, name: &str, passphrase: Option<&str>) -> Result<Identity>;
    fn load_identity(&self, name: &str, passphrase: &str) -> Result<Identity>;
}

pub trait Signer: Send + Sync {
    fn sign(&self, data: &[u8]) -> Result<Signature>;
    fn public_key(&self) -> &[u8];
    fn algorithm(&self) -> SignatureAlgorithm;
}

pub trait Verifier: Send + Sync {
    fn verify(&self, data: &[u8], sig: &Signature, pubkey: &[u8]) -> Result<bool>;
}
```

## Error Cases

| Error Variant | Trigger Condition | Handling |
|---------------|-------------------|----------|
| InvalidObject | Object data fails structural validation | Return error, do not persist |
| NotFound | Object/ref not found in store | Return Option::None or Err(NotFound) |
| InvalidRef | Ref name violates naming rules | Reject at parse time, return InvalidRef |
| SignatureVerificationFailed | Cryptographic verification fails | Return false from Verifier, error from high-level ops |
| IdentityError | Keystore locked, passphrase wrong, key not found | Prompt for passphrase, return IdentityError |
| ConfigError | TOML parse error, missing required fields | Return ConfigError with line/column info |

## Acceptance Criteria

- [ ] REQ-CORE-001 to REQ-CORE-013: All types and traits defined and exported
- [ ] NFR-CORE-001: cargo tree -p chita-core shows zero chita-* internal dependencies
- [ ] NFR-CORE-002: All public types implement Serialize/Deserialize for CBOR/MessagePack/JSON
- [ ] NFR-CORE-003: ObjectId uses keyed BLAKE3 with correct domain tags (verified by property tests)
- [ ] NFR-CORE-004: All ChitaError variants implement Error + Send + Sync + 'static
- [ ] NFR-CORE-005: ObjectStore, Storage, IdentityProvider, Signer, Verifier are object-safe
- [ ] Property tests: round-trip serialization for all types (CBOR, MessagePack, JSON)
- [ ] Property tests: BranchName/RefName validation rejects all invalid patterns
- [ ] Unit tests: ChitaConfig TOML round-trip with defaults