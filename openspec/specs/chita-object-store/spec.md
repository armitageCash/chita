# Spec: chita-object-store

## Overview

chita-object-store implements content-addressable object storage for Chita. It provides the ObjectStore trait (defined in chita-core) with two implementations: FsObjectStore (filesystem-backed, default, zero-config) and RocksDbObjectStore (optional, feature-gated, high-throughput). It also implements the Packfile format v1 for efficient object transfer and storage: index + data sections, delta compression, and CRC32C integrity verification. All objects are identified by BLAKE3 hashes with domain separation (commit, tree, blob, tag).

## Requirements

### Functional

- REQ-OBJ-001: The system MUST implement ObjectStore trait from chita-core with methods: put(kind, data) -> ObjectId, get(id) -> Option<Vec<u8>>, has(id) -> bool, delete(id) -> Result<()>, list(prefix) -> Vec<ObjectId>.
- REQ-OBJ-002: The system MUST provide FsObjectStore storing objects as individual files under .chita/objects/<kind>/<first-2-chars>/<remaining-30-chars> with content-addressable BLAKE3 IDs.
- REQ-OBJ-003: The system MUST provide RocksDbObjectStore (feature-gated behind "rocksdb" feature) using column families per object kind with streaming read/write support.
- REQ-OBJ-004: The system MUST compute ObjectId using keyed BLAKE3 with domain separation: b"chita/commit/v1", b"chita/tree/v1", b"chita/blob/v1", b"chita/tag/v1".
- REQ-OBJ-005: The system MUST implement Packfile format v1 with: header (magic, version), index section (sorted ObjectId + offset + size + CRC32C), data section (concatenated objects), optional delta compression (zstd), trailing CRC32C of entire file.
- REQ-OBJ-006: The system MUST provide PackfileWriter with methods: add_object(id, data) -> Result<()>, finish() -> Result<Vec<u8>>, and streaming write to avoid buffering entire packfile in memory.
- REQ-OBJ-007: The system MUST provide PackfileReader with methods: verify_integrity() -> Result<()>, get_object(id) -> Result<Option<Vec<u8>>>, list_objects() -> Vec<ObjectId>, and streaming read support.
- REQ-OBJ-008: The system MUST support delta compression in packfiles: compute zstd-compressed deltas between similar objects (same kind, size within 2x), store base object + delta.
- REQ-OBJ-009: The system MUST verify CRC32C on every object read from packfile and on packfile trailer; reject corrupted data with descriptive error.
- REQ-OBJ-010: The system MUST provide ObjectKind enum: Commit, Tree, Blob, Tag for ObjectStore::put kind parameter and packfile indexing.
- REQ-OBJ-011: The system MUST implement loose object format: header "kind size\0" + data, BLAKE3 hash of full content as ObjectId, stored as loose file.

### Non-Functional

- NFR-OBJ-001: FsObjectStore put/get of 10MB blob MUST complete in <100ms on modern SSD.
- NFR-OBJ-002: RocksDbObjectStore put/get of 10MB blob MUST complete in <50ms on modern SSD.
- NFR-OBJ-003: Packfile creation for 1000 objects (avg 10KB) MUST complete in <500ms with delta compression.
- NFR-OBJ-004: Packfile integrity verification MUST detect any single-bit corruption with 100% reliability.
- NFR-OBJ-005: Streaming operations MUST bound memory to <10MB regardless of object/packfile size.
- NFR-OBJ-006: CRC32C computation MUST use hardware acceleration (crc32c crate with SSE4.2/ARM NEON).
- NFR-OBJ-007: FsObjectStore MUST use atomic write (write to temp + rename) for durability.
- NFR-OBJ-008: ObjectStore trait implementations MUST be Send + Sync for multi-threaded access.

## Scenarios (Given/When/Then)

### Scenario: Store and retrieve blob via FsObjectStore
**Given** an FsObjectStore initialized at .chita/objects
**When** calling put(ObjectKind::Blob, b"hello world")
**Then** returns ObjectId computed as BLAKE3(b"chita/blob/v1" || b"hello world")
**And** file exists at .chita/objects/blob/ab/cdef... (first 2 chars dir)
**And** get(id) returns Some(b"hello world")

### Scenario: Store and retrieve blob via RocksDbObjectStore
**Given** a RocksDbObjectStore initialized with "rocksdb" feature enabled
**When** calling put(ObjectKind::Blob, b"hello world")
**Then** returns same ObjectId as FsObjectStore for identical content
**And** get(id) returns Some(b"hello world")
**And** data stored in "blobs" column family

### Scenario: ObjectId domain separation prevents collisions
**Given** identical raw data for a commit and a blob
**When** computing CommitId and BlobId for same bytes
**Then** CommitId != BlobId (different domain tags)
**And** CommitId uses domain b"chita/commit/v1"
**And** BlobId uses domain b"chita/blob/v1"

### Scenario: Create packfile with multiple objects
**Given** PackfileWriter::new()
**When** adding 3 objects: commit, tree, blob via add_object()
**And** calling finish()
**Then** returns packfile bytes with valid v1 header
**And** index contains 3 entries sorted by ObjectId
**And** each entry has correct offset, size, CRC32C
**And** trailer CRC32C matches computed value

### Scenario: Read objects from packfile
**Given** a valid packfile v1 with 3 objects
**When** creating PackfileReader from bytes
**And** calling verify_integrity()
**Then** returns Ok(())
**And** list_objects() returns all 3 ObjectIds
**And** get_object(id) returns correct data for each

### Scenario: Delta compression in packfile
**Given** two similar blobs: "hello world" and "hello world!"
**When** adding both to PackfileWriter with delta compression enabled
**Then** packfile stores first blob fully
**And** second blob stored as zstd-compressed delta against first
**And** PackfileReader reconstructs both correctly

### Scenario: Packfile corruption detection
**Given** a valid packfile
**When** flipping one bit in data section
**And** calling PackfileReader::verify_integrity()
**Then** returns Err with CRC32C mismatch description
**And** get_object() for corrupted object returns Err

### Scenario: Stream large object write without buffering
**Given** FsObjectStore or RocksDbObjectStore
**When** calling put(ObjectKind::Blob, large_100mb_stream)
**Then** memory usage stays <10MB during operation
**And** returns correct ObjectId
**And** get(id) streams back correctly

### Scenario: Atomic write durability in FsObjectStore
**Given** FsObjectStore writing object
**When** process crashes mid-write (simulated via kill)
**Then** no partial/corrupted object file remains
**And** either object fully written or not present

### Scenario: List objects with prefix filtering
**Given** FsObjectStore with objects: blob/ab..., blob/ac..., tree/ab...
**When** calling list(b"blob/ab")
**Then** returns only blob objects with prefix "ab"
**And** does not return tree objects

## Data Models

```rust
// Re-exported from chita-core
pub use chita_core::{ObjectId, ObjectKind, CommitId, TreeId, BlobId, TagId, ChitaError};

pub enum ObjectKind {
    Commit,
    Tree,
    Blob,
    Tag,
}

pub struct FsObjectStore {
    root: PathBuf,  // .chita/objects/
}

pub struct RocksDbObjectStore {
    db: rocksdb::DB,  // feature-gated
}

// Packfile v1 format
pub struct PackfileHeader {
    magic: [u8; 4],        // b"CHIT"
    version: u32,          // 1
    object_count: u32,
    index_offset: u64,
    data_offset: u64,
}

pub struct PackfileIndexEntry {
    object_id: ObjectId,
    offset: u64,           // offset in data section
    size: u32,             // compressed size
    crc32c: u32,           // CRC32C of compressed data
    flags: u8,             // bit 0: is_delta, bit 1: has_base
    base_object_id: Option<ObjectId>,  // if is_delta
}

pub struct PackfileTrailer {
    crc32c: u32,           // CRC32C of entire file except trailer
}

pub struct PackfileWriter {
    // streaming writer, bounded memory
}

pub struct PackfileReader {
    // streaming reader, verifies on read
}

impl PackfileWriter {
    pub fn new() -> Self;
    pub fn add_object(&mut self, id: ObjectId, data: &[u8]) -> Result<()>;
    pub fn add_object_streaming(&mut self, id: ObjectId, reader: &mut dyn Read) -> Result<()>;
    pub fn finish(&mut self, writer: &mut dyn Write) -> Result<()>;
    pub fn enable_delta_compression(&mut self, enable: bool);
}

impl PackfileReader {
    pub fn new(reader: &mut dyn Read) -> Result<Self>;
    pub fn verify_integrity(&self) -> Result<()>;
    pub fn get_object(&self, id: &ObjectId) -> Result<Option<Vec<u8>>>;
    pub fn get_object_streaming(&self, id: &ObjectId, writer: &mut dyn Write) -> Result<()>;
    pub fn list_objects(&self) -> Vec<ObjectId>;
    pub fn object_count(&self) -> u32;
}
```

## API / Interface

```rust
use chita_core::{ObjectStore, ObjectId, ObjectKind, ChitaError};

impl ObjectStore for FsObjectStore {
    fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId, ChitaError>;
    fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>, ChitaError>;
    fn has(&self, id: &ObjectId) -> Result<bool, ChitaError>;
    fn delete(&self, id: &ObjectId) -> Result<(), ChitaError>;
    fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>, ChitaError>;
}

impl ObjectStore for RocksDbObjectStore {
    fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId, ChitaError>;
    fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>, ChitaError>;
    fn has(&self, id: &ObjectId) -> Result<bool, ChitaError>;
    fn delete(&self, id: &ObjectId) -> Result<(), ChitaError>;
    fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>, ChitaError>;
}

// Object ID computation (domain-separated BLAKE3)
pub fn compute_object_id(kind: ObjectKind, data: &[u8]) -> ObjectId {
    let domain = match kind {
        ObjectKind::Commit => b"chita/commit/v1",
        ObjectKind::Tree => b"chita/tree/v1",
        ObjectKind::Blob => b"chita/blob/v1",
        ObjectKind::Tag => b"chita/tag/v1",
    };
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(data);
    ObjectId(*hasher.finalize().as_bytes())
}

// Loose object format
pub fn encode_loose_object(kind: ObjectKind, data: &[u8]) -> Vec<u8> {
    let header = format!("{} {}\0", kind.as_str(), data.len());
    [header.as_bytes(), data].concat()
}

pub fn decode_loose_object(data: &[u8]) -> Result<(ObjectKind, Vec<u8>)> {
    // parse "kind size\0" header, return (kind, content)
}
```

## Error Cases

| Error | Trigger | Handling |
|-------|---------|----------|
| ChitaError::Io | Filesystem/rocksdb I/O failure | Wrap with path context, return Io variant |
| ChitaError::InvalidObject | Object data fails validation (wrong kind, corrupt) | Return InvalidObject, do not persist |
| ChitaError::NotFound | Object not found in store | Return Option::None for get, false for has |
| ChitaError::StorageError | Packfile CRC32C mismatch, delta apply failure | Return StorageError with detail |
| ChitaError::SerializationError | Packfile header/trailer parse failure | Return SerializationError with byte offset |
| ChitaError::ConfigError | RocksDB feature not enabled but requested | Return ConfigError suggesting feature flag |

## Acceptance Criteria

- [ ] REQ-OBJ-001 to REQ-OBJ-011: All types, traits, and implementations defined
- [ ] NFR-OBJ-001: FsObjectStore 10MB blob put/get benchmark <100ms
- [ ] NFR-OBJ-002: RocksDbObjectStore 10MB blob put/get benchmark <50ms (feature-gated test)
- [ ] NFR-OBJ-003: Packfile creation benchmark 1000 objects <500ms
- [ ] NFR-OBJ-004: Property test — single-bit corruption always detected by CRC32C
- [ ] NFR-OBJ-005: Memory profile test — 100MB object streaming <10MB peak
- [ ] NFR-OBJ-006: CRC32C uses hardware acceleration (verified via cargo bench)
- [ ] NFR-OBJ-007: Atomic write test — kill mid-write leaves no partial files
- [ ] NFR-OBJ-008: ObjectStore trait is Send + Sync (compile-time check)
- [ ] Property tests: ObjectId domain separation — CommitId != BlobId for same data
- [ ] Property tests: Packfile round-trip — write N objects, read all, verify equality
- [ ] Property tests: Delta compression — similar objects produce smaller packfile
- [ ] Integration test: FsObjectStore + PackfileWriter + PackfileReader end-to-end
- [ ] Integration test: RocksDbObjectStore end-to-end (when feature enabled)