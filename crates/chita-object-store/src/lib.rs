//! chita-object-store - Chita distributed VCS crate
//! 
//! Content-addressable object storage with filesystem and RocksDB backends,
//! plus packfile v1 format with delta compression and CRC32C integrity.

pub mod object_id;
pub mod fs;
pub mod packfile;

#[cfg(feature = "rocksdb")]
pub mod rocksdb;

pub use chita_core::{
    BlobId, ChitaError, CommitId, ObjectId, ObjectKind, TagId, TreeId,
};
pub use chita_core::traits::ObjectStore;
pub use object_id::{compute_object_id, encode_loose_object, decode_loose_object, LooseObjectError};