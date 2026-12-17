//! Packfile v1 format implementation.
//!
//! Packfile format v1:
//! - Header: magic(4) + version(4) + object_count(4) + index_offset(8) + data_offset(8)
//! - Index: sorted array of PackfileIndexEntry
//! - Data: concatenated object data (compressed with zstd, optional delta)
//! - Trailer: CRC32C of entire file except trailer (4 bytes)

pub mod header;
pub mod index;
pub mod trailer;
pub mod writer;
pub mod reader;
pub mod delta;
pub mod crc32c;

pub use header::PackfileHeader;
pub use index::{PackfileIndexEntry, PackfileIndex};
pub use trailer::PackfileTrailer;
pub use writer::PackfileWriter;
pub use reader::PackfileReader;
pub use writer::PackfileEntry;
pub use delta::{compute_delta, apply_delta};
pub use crc32c::{crc32c, Crc32cHasher};

use chita_core::traits::ObjectKind;
use chita_core::error::{ChitaError, Result};

/// Packfile magic bytes: "CHIT"
pub const PACKFILE_MAGIC: [u8; 4] = *b"CHIT";

/// Packfile version
pub const PACKFILE_VERSION: u32 = 1;

/// Flags for index entries
pub const FLAG_IS_DELTA: u8 = 0x01;
pub const FLAG_HAS_BASE: u8 = 0x02;

/// Encode a loose object for packfile storage
pub fn encode_loose_object(kind: ObjectKind, data: &[u8]) -> Vec<u8> {
    crate::encode_loose_object(kind, data)
}

/// Decode a loose object from packfile storage
pub fn decode_loose_object(data: &[u8]) -> Result<(ObjectKind, Vec<u8>)> {
    crate::decode_loose_object(data).map_err(|e| ChitaError::InvalidObject(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    

    #[test]
    fn test_packfile_magic() {
        assert_eq!(PACKFILE_MAGIC, *b"CHIT");
    }

    #[test]
    fn test_packfile_version() {
        assert_eq!(PACKFILE_VERSION, 1);
    }

    #[test]
    fn test_flags() {
        assert_eq!(FLAG_IS_DELTA, 0x01);
        assert_eq!(FLAG_HAS_BASE, 0x02);
    }
}