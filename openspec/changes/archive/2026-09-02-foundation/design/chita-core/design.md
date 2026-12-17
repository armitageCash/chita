# Technical Design: chita-core

## Overview

chita-core is the foundational crate providing zero-dependency core types and traits for the entire Chita workspace. It defines content-addressable object identifiers (ObjectId, CommitId, TreeId, BlobId, TagId), peer and reference naming (PeerId, BranchName, RefName), cryptographic primitives (Signature, AuthorInfo), a unified error hierarchy (ChitaError), core abstraction traits (ObjectStore, Storage, IdentityProvider, Signer, Verifier), and configuration (ChitaConfig).

**Critical constraint**: chita-core has ZERO internal crate dependencies — it only depends on external crates: `blake3`, `ed25519-dalek`, `serde`, `thiserror`, `chrono`, `uuid`, `bytes`, `parking_lot`, `dashmap`, `once_cell`.

## Architecture

### Design Principles

1. **Zero Internal Dependencies**: Breaks circular dependency cycles; all other chita-* crates depend on chita-core, but chita-core depends on nothing internal.
2. **Type Safety via Newtypes**: CommitId, TreeId, BlobId, TagId are newtype wrappers around ObjectId providing compile-time domain separation.
3. **Object-Safe Traits**: All core traits are `Send + Sync + 'static` to enable dynamic dispatch (`Box<dyn Trait>`).
4. **Deterministic Serialization**: All public types implement `Serialize`/`Deserialize` for CBOR, MessagePack, and JSON via serde.
5. **Domain-Separated Hashing**: ObjectId uses keyed BLAKE3 with distinct domain tags per object kind.

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| ObjectId as `[u8; 32]` newtype | Zero-cost abstraction, direct BLAKE3 output, no allocation |
| Keyed BLAKE3 with domain tags | Prevents cross-kind collision attacks; `blake3::Hasher::new_derive_key(b"chita/commit/v1")` |
| ChitaError as non-exhaustive enum | Allows adding variants without breaking downstream; `#[non_exhaustive]` |
| Traits in separate module | Clear separation between types (data) and traits (behavior) |
| ChitaConfig as flat struct with nested configs | TOML maps naturally; easy to extend with new sections |

### Module Structure

```
chita-core/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── error.rs            // ChitaError, Result type alias
│   ├── ids.rs              // ObjectId, CommitId, TreeId, BlobId, TagId, PeerId
│   ├── refs.rs             // BranchName, RefName, validation
│   ├── crypto.rs           // Signature, SignatureAlgorithm, AuthorInfo
│   ├── config.rs           // ChitaConfig, CoreConfig, StorageConfig, IdentityConfig, NetworkConfig
│   ├── traits/
│   │   ├── mod.rs          // Trait re-exports
│   │   ├── object_store.rs // ObjectStore trait
│   │   ├── storage.rs      // Storage trait
│   │   ├── identity.rs     // IdentityProvider trait
│   │   └── crypto.rs       // Signer, Verifier traits
│   └── serialization.rs    // Serde helpers for deterministic encoding
```

### File Organization Details

#### `ids.rs` — Object Identifiers

```rust
// Domain tags for keyed BLAKE3 (compile-time constants)
const DOMAIN_COMMIT: &[u8] = b"chita/commit/v1";
const DOMAIN_TREE: &[u8] = b"chita/tree/v1";
const DOMAIN_BLOB: &[u8] = b"chita/blob/v1";
const DOMAIN_TAG: &[u8] = b"chita/tag/v1";

#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId([u8; 32]);  // BLAKE3 hash

// Newtype wrappers with domain separation
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct CommitId(ObjectId);  // domain: DOMAIN_COMMIT
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct TreeId(ObjectId);    // domain: DOMAIN_TREE
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct BlobId(ObjectId);    // domain: DOMAIN_BLOB
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct TagId(ObjectId);     // domain: DOMAIN_TAG

// Construction from raw bytes (validated length)
impl CommitId {
    pub fn from_bytes(bytes: [u8; 32]) -> Self { Self(ObjectId(bytes)) }
    pub fn as_bytes(&self) -> &[u8; 32] { &self.0.0 }
}

// PeerId as DID:key format (did:key:z<base58btc-multikey>)
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PeerId(String);
```

#### `refs.rs` — Reference Naming

```rust
// BranchName: UTF-8, no control chars, no "..", no leading/trailing whitespace
// Valid: "main", "feature/new", "bugfix/issue-123"
// Invalid: "refs/heads/main", "feature..name", " feature", "feature "
pub struct BranchName(String);

// RefName: Full ref path, validated format refs/(heads|tags|remotes)/<BranchName>
pub struct RefName(String);

impl BranchName {
    pub fn new(s: impl AsRef<str>) -> Result<Self, ChitaError> {
        // Validation logic here
    }
}
```

#### `crypto.rs` — Cryptographic Primitives

```rust
#[derive(Clone, PartialEq, Eq)]
pub struct Signature {
    algorithm: SignatureAlgorithm,
    public_key: Vec<u8>,   // 32 bytes Ed25519
    signature: Vec<u8>,    // 64 bytes Ed25519
}

#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignatureAlgorithm {
    Ed25519,
    Ed25519ph,  // pre-hashed variant for large messages
}

#[derive(Clone, PartialEq, Eq)]
pub struct AuthorInfo {
    name: String,
    email: String,
    timestamp: DateTime<Utc>,
    tz_offset: i32,  // minutes from UTC
}
```

#### `config.rs` — Configuration

```rust
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ChitaConfig {
    pub user: AuthorInfo,
    pub core: CoreConfig,
    pub storage: StorageConfig,
    pub identity: IdentityConfig,
    pub network: NetworkConfig,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CoreConfig {
    pub repository_format_version: u32,
    pub object_format_version: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StorageConfig {
    pub backend: StorageBackend,  // Filesystem | RocksDb
    pub path: PathBuf,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct IdentityConfig {
    pub default_identity: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NetworkConfig {
    pub listen_addr: Option<String>,
    pub bootstrap_peers: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum StorageBackend { Filesystem, RocksDb }
```

#### `traits/object_store.rs` — ObjectStore Trait

```rust
#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectKind { Commit, Tree, Blob, Tag }

pub trait ObjectStore: Send + Sync {
    fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId>;
    fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>>;
    fn has(&self, id: &ObjectId) -> Result<bool>;
    fn delete(&self, id: &ObjectId) -> Result<()>;
    fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>>;
}
```

#### `traits/storage.rs` — Storage Trait

```rust
pub trait Storage: Send + Sync {
    fn object_store(&self) -> &dyn ObjectStore;
    fn index(&self) -> &dyn Index;
    fn config(&self) -> &ChitaConfig;
    fn transaction<T>(&self, f: impl FnOnce(&mut Transaction) -> Result<T>) -> Result<T>;
}
```

#### `traits/identity.rs` — IdentityProvider Trait

```rust
pub trait IdentityProvider: Send + Sync {
    fn current_identity(&self) -> Result<Identity>;
    fn list_identities(&self) -> Result<Vec<Identity>>;
    fn generate_identity(&self, name: &str, passphrase: Option<&str>) -> Result<Identity>;
    fn load_identity(&self, name: &str, passphrase: &str) -> Result<Identity>;
}
```

#### `traits/crypto.rs` — Signer/Verifier Traits

```rust
pub trait Signer: Send + Sync {
    fn sign(&self, data: &[u8]) -> Result<Signature>;
    fn public_key(&self) -> &[u8];
    fn algorithm(&self) -> SignatureAlgorithm;
}

pub trait Verifier: Send + Sync {
    fn verify(&self, data: &[u8], sig: &Signature, pubkey: &[u8]) -> Result<bool>;
}
```

## Key Algorithms and Data Structures

### ObjectId Computation (Domain-Separated BLAKE3)

```rust
fn compute_object_id(kind: ObjectKind, data: &[u8]) -> ObjectId {
    let domain = match kind {
        ObjectKind::Commit => DOMAIN_COMMIT,
        ObjectKind::Tree => DOMAIN_TREE,
        ObjectKind::Blob => DOMAIN_BLOB,
        ObjectKind::Tag => DOMAIN_TAG,
    };
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(data);
    ObjectId(*hasher.finalize().as_bytes())
}
```

**Properties**:
- Keyed hashing prevents length extension attacks
- Domain separation guarantees CommitId ≠ BlobId for identical input
- BLAKE3 performance: ~1.5 GB/s on modern CPUs, SIMD-accelerated
- 256-bit output provides 128-bit collision resistance

### BranchName/RefName Validation

```rust
fn validate_branch_name(name: &str) -> Result<()> {
    // 1. Not empty
    // 2. No control characters (char::is_control)
    // 3. No leading/trailing whitespace
    // 4. No ".." sequence
    // 5. No ASCII delimiter chars: space, ~, ^, :, ?, *, [, \, ..
    // 6. Max length 255 (filesystem compatible)
}
```

### Error Hierarchy

```rust
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ChitaError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("Serialization error: {0}")]
    Serialization(String),
    
    #[error("Invalid object: {0}")]
    InvalidObject(String),
    
    #[error("Not found: {kind} {id}")]
    NotFound { kind: String, id: ObjectId },
    
    #[error("Invalid ref: {0}")]
    InvalidRef(String),
    
    #[error("Signature verification failed: {0}")]
    SignatureVerificationFailed(String),
    
    #[error("Identity error: {0}")]
    IdentityError(String),
    
    #[error("Storage error: {0}")]
    StorageError(String),
    
    #[error("Config error: {0}")]
    ConfigError(String),
    
    #[error("Protocol error: {0}")]
    ProtocolError(String),
    
    #[error("Internal error: {0}")]
    Internal(String),
}

impl ChitaError {
    pub fn not_found(kind: impl Into<String>, id: ObjectId) -> Self {
        Self::NotFound { kind: kind.into(), id }
    }
}
```

All variants implement `std::error::Error + Send + Sync + 'static`.

## Integration Points

### Downstream Crate Dependencies

| Crate | Uses from chita-core |
|-------|---------------------|
| chita-identity | ObjectId, PeerId, Signature, AuthorInfo, Signer, Verifier, IdentityProvider, ChitaError, ChitaConfig |
| chita-protocol | All ID types, Signature, AuthorInfo, ObjectKind, ChitaError, Serialize/Deserialize |
| chita-object-store | ObjectStore trait, ObjectId, ObjectKind, ChitaError, compute_object_id |
| chita-repository | All types, Storage trait, Repository trait, ChitaConfig, ChitaError |
| chita-storage | Storage trait, Index trait, ObjectStore trait, ChitaConfig, ChitaError |
| chita-cli | All types, ChitaConfig, ChitaError, OutputFormat serialization |

### Dependency Direction

```
chita-core (ZERO internal deps)
    ↑
chita-identity, chita-protocol, chita-object-store
    ↑
chita-storage, chita-repository
    ↑
chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_object_id_domain_separation` | CommitId ≠ BlobId for identical data |
| `test_branch_name_validation` | Accepts valid, rejects invalid (table-driven) |
| `test_ref_name_validation` | Validates refs/heads/*, refs/tags/*, refs/remotes/* |
| `test_chita_error_display` | All variants produce actionable messages |
| `test_chita_config_toml_roundtrip` | Serialize → TOML → deserialize preserves all fields |
| `test_chita_config_defaults` | Missing optional fields use documented defaults |
| `test_object_store_dyn_dispatch` | Box<dyn ObjectStore> works correctly |

### Property Tests (proptest)

```rust
// Round-trip serialization for all types in all formats
proptest! {
    #[test]
    fn prop_commit_id_roundtrip_cbor(id in any::<CommitId>()) {
        let bytes = id.to_cbor()?;
        let decoded = CommitId::from_cbor(&bytes)?;
        prop_assert_eq!(id, decoded);
    }
    
    #[test]
    fn prop_branch_name_validation(s in ".*") {
        let result = BranchName::new(&s);
        // Valid names don't contain invalid patterns
        if s.contains("..") || s.starts_with(' ') || s.ends_with(' ') 
           || s.chars().any(|c| c.is_control()) {
            prop_assert!(result.is_err());
        }
    }
    
    #[test]
    fn prop_object_id_computation_deterministic(data in any::<Vec<u8>>()) {
        let id1 = compute_object_id(ObjectKind::Blob, &data);
        let id2 = compute_object_id(ObjectKind::Blob, &data);
        prop_assert_eq!(id1, id2);
    }
}
```

### Integration Tests

- `tests/serialization_roundtrip.rs`: All public types round-trip through CBOR, MessagePack, JSON
- `tests/config_toml.rs`: ChitaConfig TOML load/save with various edge cases
- `tests/error_context.rs`: Error messages contain actionable context (paths, IDs)

### Fuzz Tests

- `fuzz/deserialize.rs`: Fuzz deserialization of all types with arbitrary bytes

## Performance Considerations

### Zero-Cost Abstractions

- ObjectId, CommitId, TreeId, BlobId, TagId are `#[repr(transparent)]` newtypes — zero runtime overhead
- `ObjectId::as_bytes()` returns `&[u8; 32]` — no allocation
- BLAKE3 hashing uses stack-allocated hasher, no heap allocation for small inputs

### Memory Efficiency

- All ID types are `Copy` (32 bytes) — passed by value, no reference counting
- ChitaError uses `String` for dynamic variants but `Box<str>` could be considered for very hot paths
- Serialization uses `serde` with `bytes` crate for zero-copy deserialization where possible

### Benchmarks (Criterion)

```rust
// benches/ids.rs
c.bench_function("object_id_compute_1kb", |b| {
    b.iter(|| compute_object_id(ObjectKind::Blob, black_box(&[0u8; 1024])))
});

c.bench_function("object_id_compute_10mb", |b| {
    b.iter(|| compute_object_id(ObjectKind::Blob, black_box(&[0u8; 10_000_000])))
});

c.bench_function("branch_name_parse_valid", |b| {
    b.iter(|| BranchName::new(black_box("feature/very-long-branch-name-with-many-segments")))
});
```

**Targets**:
- ObjectId computation: < 1μs for 1KB, < 10ms for 10MB
- BranchName validation: < 1μs
- ChitaConfig TOML round-trip: < 100μs

## Migration/Compatibility Notes

### Versioning Strategy

- `CoreConfig::repository_format_version` and `object_format_version` track on-disk format
- Current version: 1 for both
- Future migrations: increment version, provide migration logic in chita-storage

### Serialization Stability

- All types use explicit `#[serde(rename = "...")]` for field names
- CBOR uses deterministic encoding (sorted map keys, canonical integers)
- JSON uses hex encoding for ObjectId fields (not binary/base64)
- Adding new enum variants: use `#[non_exhaustive]` on enums where appropriate

### Breaking Change Policy

- Major version bump required for: trait signature changes, error variant removal, ID type layout changes
- Minor version for: new trait methods (with default impl), new config fields (with defaults), new error variants
- Patch for: bug fixes, performance improvements, documentation

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Circular dependency creep | High | Blocks compilation | Enforce via `cargo tree -p chita-core` in CI; deny internal deps in Cargo.toml |
| CBOR deterministic encoding bugs | Medium | Interop failures | Property tests + golden files; use `ciborium` with deterministic config |
| Domain tag collision | Low | Security | Use 32-byte domain tags with version; register in IANA-style registry |
| Trait object safety regression | Medium | Breaks dyn dispatch | Compile test: `fn _assert_object_safe(_: &dyn ObjectStore) {}` in lib.rs |
| Config migration complexity | Medium | User data loss | Versioned migrations from day 1; embed SQL in chita-storage |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-core`*