# Technical Design: chita-protocol

## Overview

chita-protocol defines the wire protocol and serialization layer for Chita. It provides CBOR (primary), MessagePack (P2P wire), and JSON (CLI/API) codecs for all core types. It defines the canonical object model (Commit, Tree, Blob, Tag) with CBOR schemas, the ProtocolMessage enum for P2P communication (Hello, Want, Have, Objects, Request, Response), and serialization traits ensuring deterministic encoding. All schemas follow CHITA_SPEC_v1.1.md §49-52 with versioned wire format v1.

## Architecture

### Design Principles

1. **CBOR as Primary Format**: Compact, schema-less, streaming-friendly, mandated by spec §49.
2. **Deterministic Encoding**: Identical input → identical bytes (sorted map keys, canonical integers, no indefinite lengths).
3. **Format-Agnostic Traits**: `Serialize`/`Deserialize` traits with format-specific methods enable codec switching.
4. **Polymorphic Object Enum**: `Object` enum wraps Commit/Tree/Blob/Tag with type discriminant for heterogeneous collections.
5. **Hex for Human-Readable Formats**: JSON uses hex-encoded ObjectIds; CBOR/MessagePack use binary.
6. **Streaming for Large Blobs**: Zero-copy/streaming serialization to bound memory for large objects.

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| CBOR primary (ciborium) | Spec §49 mandate; deterministic config available; streaming support |
| MessagePack for P2P (rmp-serde) | Faster than CBOR, struct format for schema evolution, binary |
| JSON for CLI/API (serde_json) | Human-readable, universal tooling, hex ObjectIds |
| Deterministic CBOR config | `ciborium::ser::Config::default().with_indefinite_lengths(false).with_packed_formats(false)` |
| Tree entries sorted by name | Git-compatible; enables deterministic TreeId; required for Merkle tree consistency |
| Object discriminant: 0=Commit, 1=Tree, 2=Blob, 3=Tag | Stable encoding; matches Git object type codes (1=commit, 2=tree, 3=blob, 4=tag) |
| ProtocolMessage versioning | Hello carries version; mismatch closes connection; enables future evolution |

### Module Structure

```
chita-protocol/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── objects/
│   │   ├── mod.rs          // Object enum, Commit, Tree, Blob, Tag, TreeEntry
│   │   ├── commit.rs       // Commit struct, validation
│   │   ├── tree.rs         // Tree struct, TreeEntry, sorting
│   │   ├── blob.rs         // Blob struct (raw bytes)
│   │   └── tag.rs          // Tag struct, TagType
│   ├── wire/
│   │   ├── mod.rs          // ProtocolMessage, RequestPayload, ResponsePayload
│   │   ├── hello.rs        // Hello message
│   │   ├── want_have.rs    // Want, Have messages
│   │   ├── objects.rs      // Objects message
│   │   └── request_response.rs // Request, Response
│   ├── codecs/
│   │   ├── mod.rs          // Serialize/Deserialize traits, codec functions
│   │   ├── cbor.rs         // Deterministic CBOR implementation
│   │   ├── msgpack.rs      // MessagePack implementation
│   │   └── json.rs         // JSON implementation (hex ObjectIds)
│   ├── file_mode.rs        // FileMode enum
│   ├── tag_type.rs         // TagType enum
│   ├── error.rs            // ProtocolError enum
│   └── version.rs          // PROTOCOL_VERSION constant
```

### File Organization Details

#### `objects/mod.rs` — Canonical Object Model

```rust
use chita_core::{ObjectId, CommitId, TreeId, BlobId, TagId, AuthorInfo, Signature, ObjectKind};

/// Polymorphic object wrapper for heterogeneous collections
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum Object {
    #[serde(rename = "commit")]
    Commit(Commit),
    #[serde(rename = "tree")]
    Tree(Tree),
    #[serde(rename = "blob")]
    Blob(Blob),
    #[serde(rename = "tag")]
    Tag(Tag),
}

impl Object {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Object::Commit(_) => ObjectKind::Commit,
            Object::Tree(_) => ObjectKind::Tree,
            Object::Blob(_) => ObjectKind::Blob,
            Object::Tag(_) => ObjectKind::Tag,
        }
    }
    
    pub fn id(&self) -> ObjectId {
        match self {
            Object::Commit(c) => c.id(),
            Object::Tree(t) => t.id(),
            Object::Blob(b) => b.id(),
            Object::Tag(t) => t.id(),
        }
    }
}

/// Commit object — content-addressed by CommitId (BLAKE3 with domain b"chita/commit/v1")
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub tree_id: TreeId,
    pub parent_ids: Vec<CommitId>,  // Empty for root commit
    pub author: AuthorInfo,
    pub committer: AuthorInfo,
    pub message: String,
    pub signature: Option<Signature>,
}

impl Commit {
    pub fn id(&self) -> CommitId {
        // Computed by caller via chita-object-store::compute_object_id
        // CommitId = BLAKE3(b"chita/commit/v1" || CBOR(Commit))
    }
    
    pub fn is_root(&self) -> bool { self.parent_ids.is_empty() }
    
    pub fn validate(&self) -> Result<()> {
        if self.parent_ids.is_empty() && self.message.is_empty() {
            return Err(ProtocolError::InvalidObject("root commit must have message".into()));
        }
        // Signature verification done at higher layer
        Ok(())
    }
}

/// Tree object — content-addressed by TreeId (BLAKE3 with domain b"chita/tree/v1")
/// Entries MUST be sorted lexicographically by name for deterministic encoding
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    #[serde(serialize_with = "serialize_sorted_entries")]
    pub entries: Vec<TreeEntry>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeEntry {
    pub mode: FileMode,
    pub name: String,      // UTF-8, no path separators, no ".."
    pub object_id: ObjectId,
}

/// Blob object — raw content, content-addressed by BlobId (BLAKE3 with domain b"chita/blob/v1")
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blob(pub Vec<u8>);

/// Tag object — content-addressed by TagId (BLAKE3 with domain b"chita/tag/v1")
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub object_id: ObjectId,
    pub tag_type: TagType,
    pub tagger: AuthorInfo,
    pub message: String,
    pub signature: Option<Signature>,
}
```

#### `tree.rs` — Tree Entry Sorting

```rust
use serde::ser::{SerializeSeq, Serializer};

/// Serialize Tree entries in lexicographic order by name
/// This ensures deterministic TreeId regardless of insertion order
pub fn serialize_sorted_entries<S>(entries: &[TreeEntry], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut seq = serializer.serialize_seq(Some(sorted.len()))?;
    for entry in sorted {
        seq.serialize_element(&entry)?;
    }
    seq.end()
}

/// Validate Tree entries are sorted (for deserialization)
pub fn validate_tree_entries_sorted(entries: &[TreeEntry]) -> Result<()> {
    for window in entries.windows(2) {
        if window[0].name >= window[1].name {
            return Err(ProtocolError::InvalidObject(
                "Tree entries not sorted lexicographically".into()
            ));
        }
    }
    Ok(())
}
```

#### `codecs/cbor.rs` — Deterministic CBOR

```rust
use ciborium::{ser, de};
use std::io::Cursor;

/// Deterministic CBOR encoder configuration
pub fn deterministic_config() -> ser::Config {
    ser::Config::default()
        .with_indefinite_lengths(false)  // No indefinite-length arrays/maps
        .with_packed_formats(false)      // No packed CBOR formats
        .with_deterministic(true)        // Sort map keys, canonical integers
}

/// Serialize to CBOR with deterministic encoding
pub fn to_cbor<T: serde::Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    {
        let mut serializer = ser::Serializer::new(&mut buf);
        serializer.set_config(deterministic_config());
        value.serialize(&mut serializer)?;
    }
    Ok(buf)
}

/// Deserialize from CBOR
pub fn from_cbor<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    let mut cursor = Cursor::new(data);
    let mut deserializer = de::Deserializer::new(&mut cursor);
    Ok(T::deserialize(&mut deserializer)?)
}
```

#### `codecs/json.rs` — JSON with Hex ObjectIds

```rust
use serde::{Serialize, Serializer, Deserialize, Deserializer};
use chita_core::ObjectId;

/// Serialize ObjectId as hex string in JSON
pub fn serialize_object_id_hex<S>(id: &ObjectId, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&hex::encode(id.as_bytes()))
}

/// Deserialize ObjectId from hex string in JSON
pub fn deserialize_object_id_hex<'de, D>(deserializer: D) -> Result<ObjectId, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    let bytes = hex::decode(&s).map_err(serde::de::Error::custom)?;
    if bytes.len() != 32 {
        return Err(serde::de::Error::custom("ObjectId must be 32 bytes (64 hex chars)"));
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(ObjectId(arr))
}

/// Apply to all ObjectId fields via serde attributes:
/// #[serde(serialize_with = "serialize_object_id_hex", deserialize_with = "deserialize_object_id_hex")]
/// pub tree_id: TreeId,
```

#### `wire/mod.rs` — P2P Protocol Messages

```rust
use chita_core::{PeerId, ObjectId, RefName};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ProtocolMessage {
    #[serde(rename = "hello")]
    Hello(Hello),
    #[serde(rename = "want")]
    Want(Want),
    #[serde(rename = "have")]
    Have(Have),
    #[serde(rename = "objects")]
    Objects(Objects),
    #[serde(rename = "request")]
    Request(Request),
    #[serde(rename = "response")]
    Response(Response),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub version: u32,
    pub peer_id: PeerId,
    pub capabilities: Vec<String>,  // e.g., ["fetch", "push", "refs"]
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Want {
    pub object_ids: Vec<ObjectId>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Have {
    pub object_ids: Vec<ObjectId>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objects {
    pub objects: Vec<Object>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub request_id: u64,
    pub payload: RequestPayload,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    pub request_id: u64,
    pub payload: ResponsePayload,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum RequestPayload {
    #[serde(rename = "fetch")]
    FetchObjects { want: Vec<ObjectId>, have: Vec<ObjectId> },
    #[serde(rename = "push")]
    PushObjects { objects: Vec<Object> },
    #[serde(rename = "subscribe")]
    SubscribeRefs { patterns: Vec<String> },
    #[serde(rename = "unsubscribe")]
    UnsubscribeRefs { patterns: Vec<String> },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ResponsePayload {
    #[serde(rename = "objects")]
    Objects { objects: Vec<Object> },
    #[serde(rename = "ack")]
    Ack { success: bool, message: String },
    #[serde(rename = "ref_update")]
    RefUpdate { ref_name: RefName, old_oid: Option<ObjectId>, new_oid: ObjectId },
    #[serde(rename = "error")]
    Error { code: u32, message: String },
}
```

#### `codecs/mod.rs` — Serialize/Deserialize Traits

```rust
use chita_core::ChitaError;

pub trait Serialize {
    fn to_cbor(&self) -> Result<Vec<u8>, ChitaError>;
    fn to_msgpack(&self) -> Result<Vec<u8>, ChitaError>;
    fn to_json(&self) -> Result<Vec<u8>, ChitaError>;
}

pub trait Deserialize: Sized {
    fn from_cbor(data: &[u8]) -> Result<Self, ChitaError>;
    fn from_msgpack(data: &[u8]) -> Result<Self, ChitaError>;
    fn from_json(data: &[u8]) -> Result<Self, ChitaError>;
}

// Blanket implementations for all types implementing serde::Serialize/Deserialize
impl<T: serde::Serialize> Serialize for T {
    fn to_cbor(&self) -> Result<Vec<u8>> { cbor::to_cbor(self) }
    fn to_msgpack(&self) -> Result<Vec<u8>> { msgpack::to_msgpack(self) }
    fn to_json(&self) -> Result<Vec<u8>> { json::to_json(self) }
}

impl<T: serde::de::DeserializeOwned> Deserialize for T {
    fn from_cbor(data: &[u8]) -> Result<Self> { cbor::from_cbor(data) }
    fn from_msgpack(data: &[u8]) -> Result<Self> { msgpack::from_msgpack(data) }
    fn from_json(data: &[u8]) -> Result<Self> { json::from_json(data) }
}
```

#### `codecs/msgpack.rs` — MessagePack

```rust
use rmp_serde::{Serializer, Deserializer};
use serde::Serialize;

pub fn to_msgpack<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    value.serialize(&mut Serializer::new(&mut buf).with_struct_map())?;
    Ok(buf)
}

pub fn from_msgpack<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    let mut cursor = std::io::Cursor::new(data);
    let mut deserializer = Deserializer::new(&mut cursor);
    Ok(T::deserialize(&mut deserializer)?)
}
```

#### `error.rs` — ProtocolError

```rust
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("serialization error ({format}): {message}")]
    SerializationError { format: String, message: String },
    
    #[error("deserialization error ({format}) at byte {offset}: {message}")]
    DeserializationError { format: String, offset: usize, message: String },
    
    #[error("invalid object: {0}")]
    InvalidObject(String),
    
    #[error("protocol version mismatch: expected {expected}, got {actual}")]
    ProtocolVersionMismatch { expected: u32, actual: u32 },
    
    #[error("unknown message type: {0}")]
    UnknownMessageType(String),
}
```

## Key Algorithms and Data Structures

### Deterministic CBOR Encoding

```
Configuration:
- Indefinite lengths: DISABLED
- Packed formats: DISABLED  
- Map key sorting: ENABLED (lexicographic by byte value)
- Integer encoding: CANONICAL (shortest form)
- Float encoding: CANONICAL (no NaN payload preservation)
- Tag handling: EXPLICIT (no implicit tags)

Result: Identical Rust struct → Identical CBOR bytes (bit-for-bit)
```

### Tree Entry Sorting Algorithm

```rust
// O(n log n) sort by name (UTF-8 byte order)
// Required for: deterministic TreeId, Git compatibility, Merkle proofs
fn sort_tree_entries(entries: &mut [TreeEntry]) {
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
}
```

### ProtocolMessage Flow

```
P2P CONNECTION ESTABLISHMENT:
1. A → B: Hello { version: 1, peer_id: did:key:z..., capabilities: ["fetch", "push"] }
2. B → A: Hello { version: 1, peer_id: did:key:z..., capabilities: ["fetch", "push", "refs"] }
3. Version check: if A.version != B.version → close connection

OBJECT FETCH:
1. A → B: Request { request_id: 1, payload: FetchObjects { want: [...], have: [...] } }
2. B → A: Response { request_id: 1, payload: Objects { objects: [...] } }
   or multiple Responses for streaming

REF SUBSCRIPTION:
1. A → B: Request { request_id: 2, payload: SubscribeRefs { patterns: ["refs/heads/*"] } }
2. B → A: Response { request_id: 2, payload: Ack { success: true, ... } }
3. Later: B → A: Response { request_id: 0, payload: RefUpdate { ref_name: "refs/heads/main", old_oid: ..., new_oid: ... } }
```

### Streaming Serialization for Large Blobs

```rust
// For blobs > 1MB, use streaming to avoid full buffer allocation
pub fn serialize_blob_streaming<W: Write>(blob: &Blob, writer: &mut W) -> Result<()> {
    // CBOR: major type 2 (byte string) with chunked encoding
    // Write chunk by chunk from blob.0
    // Memory bound: chunk size (default 64KB)
}

pub fn deserialize_blob_streaming<R: Read>(reader: &mut R) -> Result<Blob> {
    // Stream chunks into Vec<u8> with capacity hint
    // Or write directly to object store without full buffer
}
```

## Integration Points

### Upstream (chita-core)
- Uses: All ID types, `Signature`, `AuthorInfo`, `ObjectKind`, `ChitaError`
- Provides: `Object` enum, `ProtocolMessage` for P2P

### Downstream (chita-object-store, chita-repository, chita-cli)
- `chita-object-store`: Serializes objects for packfile storage
- `chita-repository`: `Commit`/`Tree` construction, `ProtocolMessage` for future P2P
- `chita-cli`: JSON output for `log`, `show`, `status` commands

### Dependency Graph

```
chita-core
    ↑
chita-protocol
    ↑
chita-object-store, chita-repository, chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_commit_cbor_roundtrip` | Commit → CBOR → Commit preserves all fields |
| `test_tree_entries_sorted` | Tree entries serialized in lexicographic order |
| `test_object_polymorphic_cbor` | Object::Commit/Tree/Blob/Tag round-trip with discriminant |
| `test_protocol_message_msgpack` | Hello/Want/Have/Objects/Request/Response round-trip MessagePack |
| `test_json_hex_objectids` | JSON output uses hex for all ObjectId fields |
| `test_root_commit_validation` | Root commit (no parents) accepted; non-root with no parents rejected |
| `test_tree_validation_rejects_unsorted` | Deserialization rejects unsorted Tree entries |

### Property Tests (proptest)

```rust
proptest! {
    #[test]
    fn prop_cbor_deterministic(commit in any::<Commit>()) {
        let bytes1 = commit.to_cbor()?;
        let bytes2 = commit.to_cbor()?;
        prop_assert_eq!(bytes1, bytes2);  // Bit-for-bit identical
    }
    
    #[test]
    fn prop_roundtrip_all_formats(obj in any::<Object>()) {
        let cbor = obj.to_cbor()?;
        let decoded = Object::from_cbor(&cbor)?;
        prop_assert_eq!(obj, decoded);
        
        let msgpack = obj.to_msgpack()?;
        let decoded = Object::from_msgpack(&msgpack)?;
        prop_assert_eq!(obj, decoded);
        
        let json = obj.to_json()?;
        let decoded = Object::from_json(&json)?;
        prop_assert_eq!(obj, decoded);
    }
    
    #[test]
    fn prop_tree_sorting(entries in prop::collection::vec(any::<TreeEntry>(), 0..100)) {
        let mut tree = Tree { entries };
        let cbor = tree.to_cbor()?;
        let decoded = Tree::from_cbor(&cbor)?;
        // Decoded entries must be sorted
        for window in decoded.entries.windows(2) {
            prop_assert!(window[0].name < window[1].name);
        }
    }
    
    #[test]
    fn prop_blob_streaming_large(data in prop::collection::vec(any::<u8>(), 1_000_000..2_000_000)) {
        let blob = Blob(data);
        // Serialize streaming, verify memory bound
        // (Implementation depends on streaming API)
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/protocol.rs
c.bench_function("commit_cbor_serialize", |b| {
    b.iter(|| commit.to_cbor())
});

c.bench_function("commit_cbor_deserialize", |b| {
    let bytes = commit.to_cbor().unwrap();
    b.iter(|| Commit::from_cbor(black_box(&bytes)))
});

c.bench_function("tree_1000_entries_cbor", |b| {
    let tree = Tree { entries: generate_entries(1000) };
    b.iter(|| tree.to_cbor())
});

c.bench_function("protocol_message_msgpack", |b| {
    let msg = ProtocolMessage::Hello(Hello { ... });
    b.iter(|| msg.to_msgpack())
});

c.bench_function("json_output_hex_ids", |b| {
    let commit = generate_commit_with_ids();
    b.iter(|| commit.to_json())
});
```

**Targets**:
- Commit CBOR round-trip: < 50μs
- Tree (1000 entries) CBOR: < 1ms
- ProtocolMessage MessagePack: < 20μs
- 100MB blob streaming: < 10MB peak memory

### Integration Tests

- `tests/roundtrip.rs`: All types round-trip CBOR/MessagePack/JSON
- `tests/deterministic.rs`: Golden files for CBOR output (commit, tree, tag)
- `tests/wire_protocol.rs`: ProtocolMessage flow simulation
- `tests/json_schema.rs`: JSON output validates against schema

### Fuzz Tests

- `fuzz/deserialize_cbor.rs`: Malformed CBOR input
- `fuzz/deserialize_msgpack.rs`: Malformed MessagePack input
- `fuzz/deserialize_json.rs`: Malformed JSON input

## Performance Considerations

### Memory Efficiency

- **Streaming**: Large blobs serialized chunk-by-chunk (64KB chunks)
- **Zero-copy deserialization**: `serde` with `bytes` crate for `&[u8]` borrowing where possible
- **Object enum**: Tagged enum adds 1 byte discriminant; acceptable overhead

### CPU Efficiency

- **CBOR**: ciborium is fast but not fastest; acceptable for storage
- **MessagePack**: rmp-serde with struct format (not map) for P2P performance
- **JSON**: Only for CLI output; not on hot path

### Deterministic Encoding Cost

- Map key sorting adds O(n log n) for maps with many keys
- Commit/Tree have few fields (~5-10) — negligible
- Tree entries sorted once at construction (O(n log n) by name)

## Migration/Compatibility Notes

### Wire Format Versioning

- `PROTOCOL_VERSION = 1` in `Hello` message
- Version mismatch → connection close with error
- Future: Version negotiation in Hello (min/max supported)

### Schema Evolution

- CBOR/MessagePack: Add optional fields with defaults; never remove required fields
- JSON: Same; hex ObjectIds stable
- Enum variants: Add new variants with new discriminant values; old code rejects unknown

### Object Format Version

- `CoreConfig::object_format_version` tracks on-disk object format
- Current: 1
- Bump when: CBOR schema changes incompatibly, new object types added

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| CBOR non-determinism | Medium | High (breaks ObjectId) | Property tests + golden files; lock ciborium version |
| Tree sorting inconsistency | Medium | High | Validate on deserialize; sort on serialize; unit tests |
| JSON hex vs binary mismatch | Low | Medium | Centralized serde helpers; test all ObjectId fields |
| Large blob OOM | Medium | High | Streaming API; benchmark 100MB+ blobs |
| Protocol version negotiation | Low | Medium | Design Hello with min/max version from start |
| Enum discriminant collision | Low | High | Use explicit discriminant values; reserve ranges |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-protocol`*