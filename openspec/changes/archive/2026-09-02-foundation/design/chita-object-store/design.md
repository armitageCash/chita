# Technical Design: chita-object-store

## Overview

chita-object-store implements content-addressable object storage for Chita. It provides the `ObjectStore` trait (defined in chita-core) with two implementations: `FsObjectStore` (filesystem-backed, default, zero-config) and `RocksDbObjectStore` (optional, feature-gated, high-throughput). It also implements the Packfile format v1 for efficient object transfer and storage: index + data sections, delta compression, and CRC32C integrity verification. All objects are identified by BLAKE3 hashes with domain separation (commit, tree, blob, tag).

## Architecture

### Design Principles

1. **Trait-Based Abstraction**: `ObjectStore` trait from chita-core enables swap implementations.
2. **FS Default, RocksDB Optional**: Zero-config filesystem store by default; RocksDB feature-gated for performance.
3. **Content-Addressable**: ObjectId = BLAKE3(keyed, domain-separated) of object content — immutable, deduplicated.
4. **Packfile Format v1**: Git-compatible index + data, zstd compression, delta compression, CRC32C integrity.
5. **Streaming I/O**: Bounded memory for large objects; never buffer entire object/packfile in memory.
6. **Atomic Writes**: Write to temp file + rename for durability (FsObjectStore).
7. **Hardware-Accelerated CRC32C**: SSE4.2/ARM NEON via `crc32c` crate.

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| Loose objects as individual files | Simple, inspectable, portable, git-compatible layout |
| Sharded directory: `<kind>/<first-2-chars>/<remaining-30>` | Avoids directory entry limits; O(1) lookup; ~256 directories per kind |
| RocksDB column families per kind | Isolates compaction; enables kind-specific tuning |
| Packfile v1 with index + data | Random access via index; streaming write/read; delta compression |
| CRC32C per object + trailer | Detects any single-bit corruption; hardware accelerated |
| Delta compression: zstd on similar objects | Reduces packfile size for similar blobs (e.g., incremental edits) |
| Feature-gated RocksDB | Zero-cost default; opt-in for high-throughput needs |

### Module Structure

```
chita-object-store/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── object_id.rs        // compute_object_id, encode/decode_loose_object
│   ├── object_kind.rs      // ObjectKind enum (re-export from chita-core)
│   ├── fs/
│   │   ├── mod.rs          // FsObjectStore implementation
│   │   ├── layout.rs       // Path layout: kind/ab/cdef...
│   │   └── atomic.rs       // Atomic write (temp + rename)
│   ├── rocksdb/
│   │   ├── mod.rs          // RocksDbObjectStore (feature-gated)
│   │   ├── cfs.rs          // Column family definitions
│   │   └── streaming.rs    // Streaming read/write
│   ├── packfile/
│   │   ├── mod.rs          // PackfileWriter, PackfileReader
│   │   ├── header.rs       // PackfileHeader (magic, version, counts, offsets)
│   │   ├── index.rs        // PackfileIndexEntry (id, offset, size, crc32c, flags)
│   │   ├── trailer.rs      // PackfileTrailer (CRC32C of entire file)
│   │   ├── delta.rs        // Delta compression (zstd diff)
│   │   ├── writer.rs       // Streaming packfile writer
│   │   └── reader.rs       // Streaming packfile reader with verification
│   ├── crc32c.rs           // CRC32C computation (hardware accelerated)
│   ├── error.rs            // StorageError variants
│   └── benchmarks.rs       // Criterion benchmarks (dev-only)
```

### File Organization Details

#### `object_id.rs` — Domain-Separated ObjectId Computation

```rust
use chita_core::{ObjectId, ObjectKind};
use blake3;

const DOMAIN_COMMIT: &[u8] = b"chita/commit/v1";
const DOMAIN_TREE: &[u8] = b"chita/tree/v1";
const DOMAIN_BLOB: &[u8] = b"chita/blob/v1";
const DOMAIN_TAG: &[u8] = b"chita/tag/v1";

/// Compute ObjectId using keyed BLAKE3 with domain separation
pub fn compute_object_id(kind: ObjectKind, data: &[u8]) -> ObjectId {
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

/// Loose object format: "kind size\0" + data
/// ObjectId = BLAKE3(domain || "kind size\0" || data)
pub fn encode_loose_object(kind: ObjectKind, data: &[u8]) -> Vec<u8> {
    let header = format!("{} {}\0", kind.as_str(), data.len());
    let mut result = header.into_bytes();
    result.extend_from_slice(data);
    result
}

pub fn decode_loose_object(data: &[u8]) -> Result<(ObjectKind, Vec<u8>)> {
    // Parse "kind size\0" header
    let null_pos = data.iter().position(|&b| b == 0)
        .ok_or(StorageError::InvalidLooseObject("missing null terminator".into()))?;
    let header = std::str::from_utf8(&data[..null_pos])?;
    let (kind_str, size_str) = header.split_once(' ')
        .ok_or(StorageError::InvalidLooseObject("invalid header format".into()))?;
    let kind = ObjectKind::from_str(kind_str)?;
    let size: usize = size_str.parse()?;
    let content = &data[null_pos + 1..];
    if content.len() != size {
        return Err(StorageError::InvalidLooseObject("size mismatch".into()));
    }
    Ok((kind, content.to_vec()))
}
```

#### `fs/layout.rs` — Filesystem Layout

```rust
use chita_core::ObjectId;

/// Path layout: .chita/objects/<kind>/<first-2-chars>/<remaining-30-chars>
/// Example: .chita/objects/blob/ab/cdef1234567890abcdef1234567890abcdef
pub fn object_path(root: &Path, kind: ObjectKind, id: &ObjectId) -> PathBuf {
    let hex = hex::encode(id.as_bytes());
    let (prefix, rest) = hex.split_at(2);
    root.join(kind.as_str()).join(prefix).join(rest)
}

pub fn ensure_parent_dirs(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}
```

#### `fs/atomic.rs` — Atomic Write

```rust
use std::fs::File;
use std::io::{Write, BufWriter};
use tempfile::NamedTempFile;

/// Write data atomically: write to temp file in same directory, then rename
/// Guarantees: no partial files on crash; either complete or absent
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or(StorageError::InvalidPath)?;
    
    // Create temp file in same directory (same filesystem for atomic rename)
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(data)?;
    temp.flush()?;
    
    // On Windows, rename requires FILE_FLAG_POSIX_SEMANTICS or ReplaceFile
    // tempfile handles this via persist()
    temp.persist(path)?;
    Ok(())
}

/// Streaming atomic write for large objects
pub fn atomic_write_streaming<F>(path: &Path, write_fn: F) -> Result<()>
where
    F: FnOnce(&mut BufWriter<File>) -> Result<()>,
{
    let parent = path.parent().ok_or(StorageError::InvalidPath)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    {
        let mut writer = BufWriter::new(temp.as_file_mut());
        write_fn(&mut writer)?;
        writer.flush()?;
    }
    temp.persist(path)?;
    Ok(())
}
```

#### `fs/mod.rs` — FsObjectStore

```rust
use chita_core::{ObjectStore, ObjectId, ObjectKind, ChitaError};
use crate::{object_path, atomic_write, atomic_write_streaming, compute_object_id, encode_loose_object};

pub struct FsObjectStore {
    root: PathBuf,  // .chita/objects/
}

impl FsObjectStore {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        // Create kind directories
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            std::fs::create_dir_all(root.join(kind.as_str()))?;
        }
        Ok(Self { root })
    }
}

impl ObjectStore for FsObjectStore {
    fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId> {
        let id = compute_object_id(kind, data);
        let path = object_path(&self.root, kind, &id);
        
        if path.exists() {
            // Verify existing content matches (defense against corruption)
            let existing = std::fs::read(&path)?;
            let loose = encode_loose_object(kind, data);
            if existing != loose {
                return Err(ChitaError::InvalidObject("object content mismatch".into()));
            }
            return Ok(id);
        }
        
        let loose = encode_loose_object(kind, data);
        atomic_write(&path, &loose)?;
        Ok(id)
    }
    
    fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        // Search all kind directories (ObjectId doesn't encode kind)
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = object_path(&self.root, kind, id);
            if let Ok(data) = std::fs::read(&path) {
                if let Ok((_, content)) = decode_loose_object(&data) {
                    // Verify ObjectId matches (detects corruption)
                    if compute_object_id(kind, &content) == *id {
                        return Ok(Some(content));
                    }
                }
            }
        }
        Ok(None)
    }
    
    fn has(&self, id: &ObjectId) -> Result<bool> {
        // Check existence without reading full content
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = object_path(&self.root, kind, id);
            if path.exists() { return Ok(true); }
        }
        Ok(false)
    }
    
    fn delete(&self, id: &ObjectId) -> Result<()> {
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let path = object_path(&self.root, kind, id);
            if path.exists() {
                std::fs::remove_file(&path)?;
                // Try to remove empty parent dirs
                let _ = std::fs::remove_dir(path.parent().unwrap());
                return Ok(());
            }
        }
        Err(ChitaError::not_found("object", *id))
    }
    
    fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>> {
        let mut results = Vec::new();
        let prefix_hex = hex::encode(prefix);
        
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let kind_dir = self.root.join(kind.as_str());
            if !kind_dir.exists() { continue; }
            
            // Walk first two chars directories
            for entry in std::fs::read_dir(kind_dir)? {
                let dir = entry?;
                if !dir.file_type()?.is_dir() { continue; }
                let dir_name = dir.file_name().to_string_lossy().to_string();
                if !prefix_hex.starts_with(&dir_name) && !dir_name.starts_with(&prefix_hex) {
                    continue;
                }
                
                for file_entry in std::fs::read_dir(dir.path())? {
                    let file = file_entry?;
                    let file_name = file.file_name().to_string_lossy().to_string();
                    let full_hex = format!("{}{}", dir_name, file_name);
                    if full_hex.starts_with(&prefix_hex) {
                        let mut bytes = [0u8; 32];
                        bytes.copy_from_slice(&hex::decode(&full_hex)?);
                        results.push(ObjectId(bytes));
                    }
                }
            }
        }
        Ok(results)
    }
}
```

#### `rocksdb/mod.rs` — RocksDbObjectStore (Feature-Gated)

```rust
#[cfg(feature = "rocksdb")]
mod rocksdb_impl {
    use rocksdb::{DB, Options, ColumnFamilyDescriptor, WriteBatch};
    use chita_core::{ObjectStore, ObjectId, ObjectKind, ChitaError};
    use crate::compute_object_id;
    
    const CF_COMMIT: &str = "commits";
    const CF_TREE: &str = "trees";
    const CF_BLOB: &str = "blobs";
    const CF_TAG: &str = "tags";
    
    pub struct RocksDbObjectStore {
        db: DB,
    }
    
    impl RocksDbObjectStore {
        pub fn new(path: impl AsRef<Path>) -> Result<Self> {
            let mut opts = Options::default();
            opts.create_if_missing(true);
            opts.create_missing_column_families(true);
            opts.set_max_background_jobs(4);
            opts.set_compaction_style(rocksdb::DBCompactionStyle::Universal);
            
            let cfs = vec![
                ColumnFamilyDescriptor::new(CF_COMMIT, Options::default()),
                ColumnFamilyDescriptor::new(CF_TREE, Options::default()),
                ColumnFamilyDescriptor::new(CF_BLOB, Options::default()),
                ColumnFamilyDescriptor::new(CF_TAG, Options::default()),
            ];
            
            let db = DB::open_cf_descriptors(&opts, path, cfs)?;
            Ok(Self { db })
        }
        
        fn cf_for_kind(&self, kind: ObjectKind) -> &str {
            match kind {
                ObjectKind::Commit => CF_COMMIT,
                ObjectKind::Tree => CF_TREE,
                ObjectKind::Blob => CF_BLOB,
                ObjectKind::Tag => CF_TAG,
            }
        }
    }
    
    impl ObjectStore for RocksDbObjectStore {
        fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId> {
            let id = compute_object_id(kind, data);
            let cf = self.cf_for_kind(kind);
            let cf_handle = self.db.cf_handle(cf).ok_or(ChitaError::StorageError("cf not found".into()))?;
            
            // Store loose object format (kind size\0 + data)
            let loose = crate::encode_loose_object(kind, data);
            self.db.put_cf(cf_handle, id.as_bytes(), &loose)?;
            Ok(id)
        }
        
        fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
            for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
                let cf = self.cf_for_kind(kind);
                let cf_handle = self.db.cf_handle(cf).unwrap();
                if let Some(loose) = self.db.get_cf(cf_handle, id.as_bytes())? {
                    if let Ok((_, content)) = crate::decode_loose_object(&loose) {
                        if compute_object_id(kind, &content) == *id {
                            return Ok(Some(content));
                        }
                    }
                }
            }
            Ok(None)
        }
        
        fn has(&self, id: &ObjectId) -> Result<bool> {
            for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
                let cf = self.cf_for_kind(kind);
                let cf_handle = self.db.cf_handle(cf).unwrap();
                if self.db.get_cf(cf_handle, id.as_bytes())?.is_some() {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        
        fn delete(&self, id: &ObjectId) -> Result<()> {
            let mut batch = WriteBatch::default();
            for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
                let cf = self.cf_for_kind(kind);
                let cf_handle = self.db.cf_handle(cf).unwrap();
                batch.delete_cf(cf_handle, id.as_bytes());
            }
            self.db.write(batch)?;
            Ok(())
        }
        
        fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>> {
            let mut results = Vec::new();
            for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
                let cf = self.cf_for_kind(kind);
                let cf_handle = self.db.cf_handle(cf).unwrap();
                let iter = self.db.prefix_iterator_cf(cf_handle, prefix);
                for item in iter {
                    let (key, _) = item?;
                    let mut bytes = [0u8; 32];
                    bytes.copy_from_slice(&key);
                    results.push(ObjectId(bytes));
                }
            }
            Ok(results)
        }
    }
}

#[cfg(feature = "rocksdb")]
pub use rocksdb_impl::RocksDbObjectStore;
```

#### `packfile/writer.rs` — Streaming Packfile Writer

```rust
use std::io::{Write, BufWriter};
use chita_core::ObjectId;
use crate::{PackfileHeader, PackfileIndexEntry, PackfileTrailer, crc32c, delta};

pub struct PackfileWriter {
    objects: Vec<PackfileObject>,
    delta_enabled: bool,
    data_buffer: Vec<u8>,  // Accumulates compressed data
    index_entries: Vec<PackfileIndexEntry>,
}

struct PackfileObject {
    id: ObjectId,
    data: Vec<u8>,  // Original data (for delta base)
    compressed: Vec<u8>,  // After zstd
    crc32c: u32,
    is_delta: bool,
    base_id: Option<ObjectId>,
}

impl PackfileWriter {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            delta_enabled: false,
            data_buffer: Vec::new(),
            index_entries: Vec::new(),
        }
    }
    
    pub fn enable_delta_compression(&mut self, enable: bool) {
        self.delta_enabled = enable;
    }
    
    pub fn add_object(&mut self, id: ObjectId, data: &[u8]) -> Result<()> {
        let compressed = zstd::encode_all(data, 3)?;  // Level 3: good ratio/speed
        let crc = crc32c(&compressed);
        
        self.objects.push(PackfileObject {
            id,
            data: data.to_vec(),
            compressed,
            crc32c: crc,
            is_delta: false,
            base_id: None,
        });
        Ok(())
    }
    
    pub fn add_object_streaming<R: Read>(&mut self, id: ObjectId, reader: &mut R) -> Result<()> {
        // Read in chunks, compress streaming, compute CRC32C incrementally
        // For delta: need full object in memory to compute delta
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        self.add_object(id, &data)
    }
    
    pub fn finish<W: Write>(&mut self, writer: &mut W) -> Result<()> {
        // Apply delta compression if enabled
        if self.delta_enabled {
            self.apply_delta_compression()?;
        }
        
        // Sort objects by ObjectId for deterministic index
        self.objects.sort_by(|a, b| a.id.cmp(&b.id));
        
        // Build index and write data section
        let mut data_offset = 0u64;
        for obj in &self.objects {
            let entry = PackfileIndexEntry {
                object_id: obj.id,
                offset: data_offset,
                size: obj.compressed.len() as u32,
                crc32c: obj.crc32c,
                flags: (obj.is_delta as u8) | ((obj.base_id.is_some() as u8) << 1),
                base_object_id: obj.base_id,
            };
            self.index_entries.push(entry);
            
            writer.write_all(&obj.compressed)?;
            data_offset += obj.compressed.len() as u64;
        }
        
        // Write index section
        let index_offset = data_offset;
        for entry in &self.index_entries {
            entry.serialize(writer)?;
        }
        
        // Write header
        let header = PackfileHeader {
            magic: *b"CHIT",
            version: 1,
            object_count: self.index_entries.len() as u32,
            index_offset,
            data_offset: 0,  // Data starts at 0
        };
        header.serialize(writer)?;
        
        // Write trailer (CRC32C of everything except trailer)
        // Note: In practice, compute CRC32C incrementally during write
        let trailer_crc = compute_file_crc32c(writer)?;  // Requires tracking
        let trailer = PackfileTrailer { crc32c: trailer_crc };
        trailer.serialize(writer)?;
        
        Ok(())
    }
    
    fn apply_delta_compression(&mut self) -> Result<()> {
        // Group by kind, sort by size
        // For each object, find similar base (same kind, size within 2x)
        // Compute zstd delta, if smaller than original → store as delta
        // This is O(n²) in worst case; limit to N=1000 objects
    }
}
```

#### `packfile/reader.rs` — Streaming Packfile Reader

```rust
use std::io::{Read, Seek, SeekFrom};
use chita_core::ObjectId;
use crate::{PackfileHeader, PackfileIndexEntry, PackfileTrailer, crc32c, delta};

pub struct PackfileReader<R: Read + Seek> {
    reader: R,
    header: PackfileHeader,
    index: Vec<PackfileIndexEntry>,
    trailer: PackfileTrailer,
    index_map: HashMap<ObjectId, usize>,  // object_id -> index position
}

impl<R: Read + Seek> PackfileReader<R> {
    pub fn new(mut reader: R) -> Result<Self> {
        // Read header (fixed size at start)
        let header = PackfileHeader::deserialize(&mut reader)?;
        if header.magic != *b"CHIT" || header.version != 1 {
            return Err(StorageError::InvalidPackfile("invalid header".into()));
        }
        
        // Seek to index
        reader.seek(SeekFrom::Start(header.index_offset))?;
        let mut index = Vec::with_capacity(header.object_count as usize);
        for _ in 0..header.object_count {
            index.push(PackfileIndexEntry::deserialize(&mut reader)?);
        }
        
        // Read trailer (at end - fixed size)
        let file_len = reader.seek(SeekFrom::End(0))?;
        let trailer_offset = file_len - std::mem::size_of::<PackfileTrailer>() as u64;
        reader.seek(SeekFrom::Start(trailer_offset))?;
        let trailer = PackfileTrailer::deserialize(&mut reader)?;
        
        // Build lookup map
        let mut index_map = HashMap::new();
        for (i, entry) in index.iter().enumerate() {
            index_map.insert(entry.object_id, i);
        }
        
        Ok(Self { reader, header, index, trailer, index_map })
    }
    
    pub fn verify_integrity(&mut self) -> Result<()> {
        // 1. Verify trailer CRC32C matches file content (excluding trailer)
        let computed = self.compute_file_crc32c()?;
        if computed != self.trailer.crc32c {
            return Err(StorageError::CrcMismatch("file trailer CRC32C mismatch".into()));
        }
        
        // 2. Verify each object's CRC32C
        for entry in &self.index {
            self.reader.seek(SeekFrom::Start(entry.offset))?;
            let mut compressed = vec![0u8; entry.size as usize];
            self.reader.read_exact(&mut compressed)?;
            let computed = crc32c(&compressed);
            if computed != entry.crc32c {
                return Err(StorageError::CrcMismatch(format!(
                    "object {} CRC32C mismatch", entry.object_id
                )));
            }
        }
        Ok(())
    }
    
    pub fn get_object(&mut self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        let idx = match self.index_map.get(id) {
            Some(&i) => i,
            None => return Ok(None),
        };
        let entry = &self.index[idx];
        
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut compressed = vec![0u8; entry.size as usize];
        self.reader.read_exact(&mut compressed)?;
        
        // Verify CRC32C
        if crc32c(&compressed) != entry.crc32c {
            return Err(StorageError::CrcMismatch("object CRC32C mismatch".into()));
        }
        
        // Decompress
        let data = zstd::decode_all(&compressed[..])?;
        
        // Apply delta if needed
        if entry.flags & 0x01 != 0 {
            let base_id = entry.base_object_id.ok_or(StorageError::InvalidPackfile("delta missing base".into()))?;
            let base_data = self.get_object(&base_id)?.ok_or(StorageError::InvalidPackfile("delta base not found".into()))?;
            return Ok(delta::apply_delta(&base_data, &data)?);
        }
        
        Ok(Some(data))
    }
    
    pub fn list_objects(&self) -> Vec<ObjectId> {
        self.index.iter().map(|e| e.object_id).collect()
    }
}
```

#### `crc32c.rs` — Hardware-Accelerated CRC32C

```rust
use crc32c::crc32c as crc32c_hw;

/// Compute CRC32C with hardware acceleration (SSE4.2/ARM NEON)
/// Falls back to software if hardware not available
pub fn crc32c(data: &[u8]) -> u32 {
    crc32c_hw(data)
}

/// Incremental CRC32C for streaming
pub struct Crc32cHasher {
    crc: u32,
}

impl Crc32cHasher {
    pub fn new() -> Self { Self { crc: 0 } }
    pub fn update(&mut self, data: &[u8]) { self.crc = crc32c_hw_extend(self.crc, data); }
    pub fn finalize(self) -> u32 { self.crc }
}

fn crc32c_hw_extend(crc: u32, data: &[u8]) -> u32 {
    // crc32c crate supports incremental via crc32c_append
    crc32c::crc32c_append(crc, data)
}
```

#### `packfile/delta.rs` — Delta Compression

```rust
use zstd::bulk::{compress, decompress};

/// Compute zstd-compressed delta between base and target
/// Returns compressed delta, or None if delta not smaller than compressed target
pub fn compute_delta(base: &[u8], target: &[u8]) -> Option<Vec<u8>> {
    // Simple approach: zstd compress target with base as dictionary
    // More sophisticated: use zstd's --train for dictionary, or xdelta-style diff
    let dict = zstd::dict::EncoderDictionary::from_bytes(base)?;
    let mut encoder = zstd::Encoder::with_dictionary(Vec::new(), 3, &dict)?;
    encoder.write_all(target)?;
    let compressed_delta = encoder.finish()?;
    
    // Compare with compressed target without dictionary
    let compressed_target = compress(target, 3)?;
    if compressed_delta.len() < compressed_target.len() {
        Some(compressed_delta)
    } else {
        None
    }
}

pub fn apply_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>> {
    let dict = zstd::dict::DecoderDictionary::from_bytes(base)?;
    let mut decoder = zstd::Decoder::with_dictionary(delta, &dict)?;
    let mut result = Vec::new();
    decoder.read_to_end(&mut result)?;
    Ok(result)
}
```

## Key Algorithms and Data Structures

### Packfile v1 Format

```
┌─────────────────────────────────────────────────────────────┐
│                    PACKFILE v1 FORMAT                        │
├─────────────────────────────────────────────────────────────┤
│ HEADER (fixed 24 bytes)                                      │
│   magic:     4 bytes  = b"CHIT"                              │
│   version:   4 bytes  = 1 (u32 LE)                           │
│   count:     4 bytes  = object count (u32 LE)                │
│   idx_off:   8 bytes  = index section offset (u64 LE)        │
│   data_off:  8 bytes  = data section offset (u64 LE, always 0)│
├─────────────────────────────────────────────────────────────┤
│ DATA SECTION (variable)                                      │
│   Object 0 compressed data                                   │
│   Object 1 compressed data                                   │
│   ...                                                        │
├─────────────────────────────────────────────────────────────┤
│ INDEX SECTION (variable, sorted by ObjectId)                 │
│   Entry 0:  ObjectId(32) + offset(8) + size(4) + crc32c(4)  │
│             + flags(1) + base_id(32 if flags&2)             │
│   Entry 1:  ...                                             │
│   ...                                                        │
├─────────────────────────────────────────────────────────────┤
│ TRAILER (fixed 4 bytes)                                      │
│   crc32c:    4 bytes  = CRC32C of entire file except trailer│
└─────────────────────────────────────────────────────────────┘

FLAGS (1 byte):
  bit 0 (0x01): is_delta
  bit 1 (0x02): has_base_object_id
  bits 2-7: reserved
```

### Delta Compression Algorithm

```
For each object (sorted by kind, then size):
  1. Find candidate base objects: same kind, size within [0.5x, 2x]
  2. For each candidate, compute zstd delta with base as dictionary
  3. Select base producing smallest compressed delta
  4. If delta < compressed_original: store as delta (flag=1, base_id=base)
  5. Else: store full compressed object (flag=0)

Complexity: O(n²) worst case, but limited by:
  - Max 1000 objects per packfile
  - Size bucketing reduces candidates
  - Early exit if delta not beneficial
```

### FsObjectStore Directory Layout

```
.chita/objects/
├── commit/
│   ├── ab/
│   │   └── cdef1234567890abcdef1234567890abcdef
│   └── cd/
│       └── ef1234567890abcdef1234567890abcdef
├── tree/
│   ├── 12/
│   │   └── 34567890abcdef1234567890abcdef1234
├── blob/
│   ├── 56/
│   │   └── 7890abcdef1234567890abcdef12345678
│   └── 90/
│       └── abcdef1234567890abcdef1234567890ab
└── tag/
    └── ...
```

## Integration Points

### Upstream (chita-core)
- Implements: `ObjectStore` trait
- Uses: `ObjectId`, `ObjectKind`, `ChitaError`

### Downstream (chita-repository, chita-storage, chita-cli)
- `Repository` uses `ObjectStore` for put/get/has/list
- `Storage` composes `ObjectStore` + `Index` + `Config`
- `CLI` commands: `chita object` (future), packfile import/export

### Dependency Graph

```
chita-core
    ↑
chita-object-store
    ↑
chita-storage, chita-repository, chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_fs_object_store_put_get` | Put blob → get returns same data |
| `test_fs_object_store_has` | Has returns true for existing, false for missing |
| `test_fs_object_store_delete` | Delete removes object; subsequent has=false |
| `test_fs_object_store_list_prefix` | List with prefix filters correctly |
| `test_rocksdb_object_store_put_get` | Same as FS but with RocksDB (feature-gated) |
| `test_object_id_domain_separation` | CommitId ≠ BlobId for identical data |
| `test_atomic_write_durability` | Kill mid-write → no partial files |
| `test_packfile_writer_reader_roundtrip` | Write N objects → read all → verify equality |
| `test_packfile_crc32c_detection` | Flip bit → verify_integrity detects |
| `test_packfile_delta_compression` | Similar objects produce smaller packfile |
| `test_packfile_streaming_large_object` | 100MB object → memory < 10MB |

### Property Tests (proptest)

```rust
proptest! {
    #[test]
    fn prop_fs_object_store_roundtrip(data in any::<Vec<u8>>(), kind in any::<ObjectKind>()) {
        let store = FsObjectStore::new(tempdir())?;
        let id = store.put(kind, &data)?;
        let retrieved = store.get(&id)?.unwrap();
        prop_assert_eq!(data, retrieved);
    }
    
    #[test]
    fn prop_object_id_deterministic(data in any::<Vec<u8>>(), kind in any::<ObjectKind>()) {
        let id1 = compute_object_id(kind, &data);
        let id2 = compute_object_id(kind, &data);
        prop_assert_eq!(id1, id2);
    }
    
    #[test]
    fn prop_packfile_roundtrip(objects in prop::collection::vec((any::<ObjectId>(), any::<Vec<u8>>()), 1..100)) {
        let mut writer = PackfileWriter::new();
        for (id, data) in &objects {
            writer.add_object(*id, data)?;
        }
        let mut buf = Vec::new();
        writer.finish(&mut buf)?;
        
        let mut reader = PackfileReader::new(std::io::Cursor::new(buf))?;
        reader.verify_integrity()?;
        
        for (id, data) in &objects {
            let retrieved = reader.get_object(id)?.unwrap();
            prop_assert_eq!(*data, retrieved);
        }
    }
    
    #[test]
    fn prop_delta_compression_benefit(base in any::<Vec<u8>>(), mut target in any::<Vec<u8>>()) {
        // Make target similar to base
        if target.len() > 10 { target[5] = target[5].wrapping_add(1); }
        let delta = compute_delta(&base, &target);
        if let Some(d) = delta {
            let compressed_target = zstd::encode_all(&target, 3)?;
            prop_assert!(d.len() <= compressed_target.len());
        }
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/object_store.rs
c.bench_function("fs_put_get_10mb", |b| {
    let store = FsObjectStore::new(tempdir())?;
    let data = vec![0u8; 10_000_000];
    b.iter(|| {
        let id = store.put(ObjectKind::Blob, black_box(&data)).unwrap();
        store.get(&id).unwrap()
    })
});

c.bench_function("rocksdb_put_get_10mb", |b| {
    #[cfg(feature = "rocksdb")]
    {
        let store = RocksDbObjectStore::new(tempdir())?;
        let data = vec![0u8; 10_000_000];
        b.iter(|| {
            let id = store.put(ObjectKind::Blob, black_box(&data)).unwrap();
            store.get(&id).unwrap()
        })
    }
});

c.bench_function("packfile_1000_objects", |b| {
    let objects: Vec<_> = (0..1000).map(|i| {
        let data = format!("object {}", i).into_bytes();
        let id = compute_object_id(ObjectKind::Blob, &data);
        (id, data)
    }).collect();
    
    b.iter(|| {
        let mut writer = PackfileWriter::new();
        writer.enable_delta_compression(true);
        for (id, data) in &objects {
            writer.add_object(*id, data).unwrap();
        }
        let mut buf = Vec::new();
        writer.finish(&mut buf).unwrap();
        buf
    })
});

c.bench_function("crc32c_10mb", |b| {
    let data = vec![0u8; 10_000_000];
    b.iter(|| crc32c(black_box(&data)))
});
```

**Targets**:
- FsObjectStore 10MB put/get: < 100ms
- RocksDbObjectStore 10MB put/get: < 50ms (feature-gated)
- Packfile 1000 objects (10KB avg): < 500ms with delta
- CRC32C 10MB: < 5ms (hardware accelerated)

### Integration Tests

- `tests/fs_object_store.rs`: Full FsObjectStore lifecycle
- `tests/rocksdb_object_store.rs`: Full RocksDbObjectStore lifecycle (feature-gated)
- `tests/packfile.rs`: PackfileWriter + PackfileReader end-to-end
- `tests/concurrent.rs`: Multi-threaded access to FsObjectStore/RocksDbObjectStore
- `tests/atomic_write.rs`: Simulated crash during write (temp file cleanup)

## Performance Considerations

### Memory Management

- **Streaming**: `add_object_streaming` / `get_object_streaming` bound memory to chunk size
- **PackfileWriter**: Accumulates compressed data in memory; for huge packfiles, write data section directly to file
- **PackfileReader**: Reads compressed chunks on demand; decompresses to caller-provided buffer

### I/O Patterns

- **FsObjectStore**: Sequential reads/writes per object; directory sharding prevents `readdir` overhead
- **RocksDB**: Batched writes via `WriteBatch`; column families isolate compaction
- **Packfile**: Sequential write (data then index); random read via index seek

### Concurrency

- **FsObjectStore**: File-level locking not needed (atomic write + immutable objects); `list` uses `read_dir`
- **RocksDB**: Thread-safe by design; MVCC via snapshots for consistent reads
- **Packfile**: Writer not thread-safe; Reader thread-safe for concurrent reads (immutable after construction)

## Migration/Compatibility Notes

### Packfile Format Versioning

- Header `version` field = 1
- Future versions: bump version, add optional fields to header/index entry
- Readers: reject unknown major version; tolerate unknown minor version

### Loose Object Format

- Format: `"kind size\0" + data` (Git-compatible loose object header)
- Stable; no versioning needed

### RocksDB Schema

- Column families fixed: commits, trees, blobs, tags
- Key: ObjectId (32 bytes); Value: loose object bytes
- Schema changes: new column family (additive only)

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Directory entry limit (FS) | Low | Medium | Sharding (256 dirs per kind) handles millions of objects |
| RocksDB compaction stall | Medium | High | Universal compaction; tune `max_background_jobs` |
| CRC32C false negative | Extremely Low | Critical | 32-bit CRC + per-object + trailer; hardware verified |
| Delta compression O(n²) | Medium | Medium | Limit packfile to 1000 objects; size bucketing |
| Atomic write on Windows | Medium | Medium | Use `tempfile::NamedTempFile::persist` (handles ReplaceFile) |
| Packfile index memory | Medium | High | Index in memory (~100 bytes/entry); 1000 entries = 100KB |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-object-store`*