# Spec: chita-protocol

## Overview

chita-protocol defines the wire protocol and serialization layer for Chita. It provides CBOR (primary), MessagePack (P2P wire), and JSON (CLI/API) codecs for all core types. It defines the canonical object model (Commit, Tree, Blob, Tag) with CBOR schemas, the ProtocolMessage enum for P2P communication (Hello, Want, Have, Objects, Request, Response), and serialization traits ensuring deterministic encoding. All schemas follow CHITA_SPEC_v1.1.md §49-52 with versioned wire format v1.

## Requirements

### Functional

- REQ-PROTO-001: The system MUST define Commit struct with fields: tree_id (TreeId), parent_ids (Vec<CommitId>), author (AuthorInfo), committer (AuthorInfo), message (String), signature (Option<Signature>).
- REQ-PROTO-002: The system MUST define Tree struct with entries: Vec<TreeEntry> where TreeEntry has mode (FileMode), name (String), object_id (ObjectId).
- REQ-PROTO-003: The system MUST define Blob as raw byte vector with no internal structure.
- REQ-PROTO-004: The system MUST define Tag struct with fields: object_id (ObjectId), tag_type (TagType), tagger (AuthorInfo), message (String), signature (Option<Signature>).
- REQ-PROTO-005: The system MUST define FileMode enum: Regular (0o100644), Executable (0o100755), Symlink (0o120000), Directory (0o040000), Submodule (0o160000).
- REQ-PROTO-006: The system MUST define TagType enum: Lightweight, Annotated.
- REQ-PROTO-007: The system MUST define ProtocolMessage enum with variants: Hello { version: u32, peer_id: PeerId, capabilities: Vec<String> }, Want { object_ids: Vec<ObjectId> }, Have { object_ids: Vec<ObjectId> }, Objects { objects: Vec<Object> }, Request { request_id: u64, payload: RequestPayload }, Response { request_id: u64, payload: ResponsePayload }.
- REQ-PROTO-008: The system MUST define RequestPayload enum: FetchObjects { want: Vec<ObjectId>, have: Vec<ObjectId> }, PushObjects { objects: Vec<Object> }, SubscribeRefs { patterns: Vec<String> }, UnsubscribeRefs { patterns: Vec<String> }.
- REQ-PROTO-009: The system MUST define ResponsePayload enum: Objects { objects: Vec<Object> }, Ack { success: bool, message: String }, RefUpdate { ref_name: RefName, old_oid: Option<ObjectId>, new_oid: ObjectId }, Error { code: u32, message: String }.
- REQ-PROTO-010: The system MUST provide Serialize trait with to_cbor(), to_msgpack(), to_json() methods returning Result<Vec<u8>>.
- REQ-PROTO-011: The system MUST provide Deserialize trait with from_cbor(), from_msgpack(), from_json() methods taking &[u8] returning Result<Self>.
- REQ-PROTO-012: The system MUST implement CBOR serialization using deterministic encoding (sorted map keys, no indefinite lengths, canonical integer encoding).
- REQ-PROTO-013: The system MUST implement MessagePack serialization with struct format (not map) for performance.
- REQ-PROTO-014: The system MUST provide Object enum wrapping Commit/Tree/Blob/Tag with type discriminant for polymorphic serialization.
- REQ-PROTO-015: The system MUST define wire format version constant PROTOCOL_VERSION = 1.

### Non-Functional

- NFR-PROTO-001: CBOR encoding MUST be deterministic — identical input produces identical bytes.
- NFR-PROTO-002: Serialization MUST NOT allocate excessively — prefer zero-copy where possible for large blobs.
- NFR-PROTO-003: Deserialization MUST validate all invariants (e.g., Commit has at least one parent unless root, Tree entries sorted by name).
- NFR-PROTO-004: ProtocolMessage round-trip MUST preserve semantic equality across all three formats.
- NFR-PROTO-005: Object IDs in serialized form MUST use hex-encoded BLAKE3 for human-readable formats (JSON), binary for CBOR/MessagePack.

## Scenarios (Given/When/Then)

### Scenario: Commit round-trips through CBOR
**Given** a Commit with tree_id, two parent_ids, author, committer, message, and signature
**When** serializing to CBOR via to_cbor() and deserializing via from_cbor()
**Then** all fields match exactly
**And** the serialized bytes are deterministic (same input = same output)

### Scenario: Tree entries serialized in sorted order
**Given** a Tree with entries ["zebra.txt", "apple.txt", "banana.txt"] in random order
**When** serializing to CBOR
**Then** entries appear in lexicographic order: apple.txt, banana.txt, zebra.txt

### Scenario: ProtocolMessage Hello encodes version and capabilities
**Given** Hello { version: 1, peer_id: "did:key:z...", capabilities: ["fetch", "push"] }
**When** serializing to MessagePack
**Then** output uses struct format with fields in declared order
**And** deserializing restores all fields correctly

### Scenario: Object enum polymorphic serialization
**Given** an Object::Commit(commit) and Object::Blob(blob)
**When** serializing to CBOR
**Then** output contains type discriminant (0=Commit, 1=Tree, 2=Blob, 3=Tag)
**And** deserializing restores correct variant with all fields

### Scenario: Large blob streaming serialization
**Given** a Blob with 100MB of data
**When** serializing to CBOR
**Then** memory usage stays bounded (streaming, not full buffer)
**And** deserialization supports streaming read

### Scenario: JSON output uses hex for ObjectIds
**Given** a Commit with tree_id = CommitId(...)
**When** serializing to JSON
**Then** tree_id appears as hex string "a1b2c3d4..." not binary/base64

## Data Models

```rust
pub struct Commit {
    tree_id: TreeId,
    parent_ids: Vec<CommitId>,
    author: AuthorInfo,
    committer: AuthorInfo,
    message: String,
    signature: Option<Signature>,
}

pub struct Tree {
    entries: Vec<TreeEntry>,  // MUST be sorted by name
}

pub struct TreeEntry {
    mode: FileMode,
    name: String,      // UTF-8, no path separators, no ".."
    object_id: ObjectId,
}

pub struct Blob(pub Vec<u8>);  // Raw content

pub struct Tag {
    object_id: ObjectId,
    tag_type: TagType,
    tagger: AuthorInfo,
    message: String,
    signature: Option<Signature>,
}

pub enum FileMode {
    Regular = 0o100644,
    Executable = 0o100755,
    Symlink = 0o120000,
    Directory = 0o040000,
    Submodule = 0o160000,
}

pub enum TagType {
    Lightweight,
    Annotated,
}

pub enum Object {
    Commit(Commit),
    Tree(Tree),
    Blob(Blob),
    Tag(Tag),
}

pub enum ProtocolMessage {
    Hello { version: u32, peer_id: PeerId, capabilities: Vec<String> },
    Want { object_ids: Vec<ObjectId> },
    Have { object_ids: Vec<ObjectId> },
    Objects { objects: Vec<Object> },
    Request { request_id: u64, payload: RequestPayload },
    Response { request_id: u64, payload: ResponsePayload },
}

pub enum RequestPayload {
    FetchObjects { want: Vec<ObjectId>, have: Vec<ObjectId> },
    PushObjects { objects: Vec<Object> },
    SubscribeRefs { patterns: Vec<String> },
    UnsubscribeRefs { patterns: Vec<String> },
}

pub enum ResponsePayload {
    Objects { objects: Vec<Object> },
    Ack { success: bool, message: String },
    RefUpdate { ref_name: RefName, old_oid: Option<ObjectId>, new_oid: ObjectId },
    Error { code: u32, message: String },
}

pub const PROTOCOL_VERSION: u32 = 1;
```

## API / Interface

```rust
pub trait Serialize {
    fn to_cbor(&self) -> Result<Vec<u8>>;
    fn to_msgpack(&self) -> Result<Vec<u8>>;
    fn to_json(&self) -> Result<Vec<u8>>;
}

pub trait Deserialize: Sized {
    fn from_cbor(data: &[u8]) -> Result<Self>;
    fn from_msgpack(data: &[u8]) -> Result<Self>;
    fn from_json(data: &[u8]) -> Result<Self>;
}

// Implemented for: Commit, Tree, Blob, Tag, Object, TreeEntry,
// ProtocolMessage, RequestPayload, ResponsePayload, and all core types

// Deterministic CBOR encoder configuration
pub fn cbor_deterministic_config() -> ciborium::ser::Config;
```

## Error Cases

| Error | Trigger | Handling |
|-------|---------|----------|
| SerializationError | CBOR/MessagePack/JSON encode failure | Return error with format context |
| DeserializationError | Invalid CBOR/MessagePack/JSON, schema violation | Return error with byte offset and description |
| InvalidObject | Deserialized object fails invariants (unsorted tree, root commit with parents) | Return InvalidObject with specific reason |
| ProtocolVersionMismatch | Hello version != PROTOCOL_VERSION | Close connection, return ProtocolError |

## Acceptance Criteria

- [ ] REQ-PROTO-001 to REQ-PROTO-015: All types, enums, and traits defined
- [ ] NFR-PROTO-001: Property test — 1000 random Commits serialize to identical CBOR bytes on repeated runs
- [ ] NFR-PROTO-002: 100MB blob serializes without >10MB peak memory overhead
- [ ] NFR-PROTO-003: Deserialization rejects unsorted Tree entries, root commits with parents
- [ ] NFR-PROTO-004: Round-trip test for all ProtocolMessage variants across CBOR/MessagePack/JSON
- [ ] NFR-PROTO-005: JSON output verified to use hex for all ObjectId fields
- [ ] Property tests: proptest round-trip for all types in all three formats
- [ ] Fuzz tests: deserialization handles malformed input gracefully (no panic)