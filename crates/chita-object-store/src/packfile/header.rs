//! Packfile v1 header.

use chita_core::error::{ChitaError, Result};
use std::io::{Read, Write};

/// Packfile v1 header structure.
/// 
/// Layout (little-endian):
/// - magic: 4 bytes (b"CHIT")
/// - version: u32 (1)
/// - object_count: u32
/// - index_offset: u64
/// - data_offset: u64
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackfileHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub object_count: u32,
    pub index_offset: u64,
    pub data_offset: u64,
}

impl PackfileHeader {
    /// Size of the header in bytes (4 + 4 + 4 + 8 + 8 = 28)
    pub const SIZE: usize = 28;

    /// Create a new packfile header.
    pub fn new(object_count: u32, index_offset: u64, data_offset: u64) -> Self {
        Self {
            magic: super::PACKFILE_MAGIC,
            version: super::PACKFILE_VERSION,
            object_count,
            index_offset,
            data_offset,
        }
    }

    /// Write the header to a writer.
    pub fn write<W: Write>(&self, writer: &mut W) -> Result<()> {
        writer.write_all(&self.magic).map_err(ChitaError::Io)?;
        writer.write_all(&self.version.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.object_count.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.index_offset.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.data_offset.to_le_bytes()).map_err(ChitaError::Io)?;
        Ok(())
    }

    /// Read the header from a reader.
    pub fn read<R: Read>(reader: &mut R) -> Result<Self> {
        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic).map_err(ChitaError::Io)?;
        
        if magic != super::PACKFILE_MAGIC {
            return Err(ChitaError::Serialization(
                format!("Invalid packfile magic: expected CHIT, got {:?}", magic)
            ));
        }

        let mut version_bytes = [0u8; 4];
        reader.read_exact(&mut version_bytes).map_err(ChitaError::Io)?;
        let version = u32::from_le_bytes(version_bytes);
        
        if version != super::PACKFILE_VERSION {
            return Err(ChitaError::Serialization(
                format!("Unsupported packfile version: {}", version)
            ));
        }

        let mut object_count_bytes = [0u8; 4];
        reader.read_exact(&mut object_count_bytes).map_err(ChitaError::Io)?;
        let object_count = u32::from_le_bytes(object_count_bytes);

        let mut index_offset_bytes = [0u8; 8];
        reader.read_exact(&mut index_offset_bytes).map_err(ChitaError::Io)?;
        let index_offset = u64::from_le_bytes(index_offset_bytes);

        let mut data_offset_bytes = [0u8; 8];
        reader.read_exact(&mut data_offset_bytes).map_err(ChitaError::Io)?;
        let data_offset = u64::from_le_bytes(data_offset_bytes);

        Ok(Self {
            magic,
            version,
            object_count,
            index_offset,
            data_offset,
        })
    }

    /// Verify the header magic and version.
    pub fn verify(&self) -> Result<()> {
        if self.magic != super::PACKFILE_MAGIC {
            return Err(ChitaError::Serialization("Invalid packfile magic".to_string()));
        }
        if self.version != super::PACKFILE_VERSION {
            return Err(ChitaError::Serialization(
                format!("Unsupported packfile version: {}", self.version)
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_header_write_read() {
        let header = PackfileHeader::new(10, 1000, 2000);
        let mut buf = Vec::new();
        header.write(&mut buf).unwrap();
        
        assert_eq!(buf.len(), PackfileHeader::SIZE);
        
        let mut cursor = Cursor::new(&buf);
        let read_header = PackfileHeader::read(&mut cursor).unwrap();
        
        assert_eq!(header, read_header);
    }

    #[test]
    fn test_header_invalid_magic() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"WRONG"); // Wrong magic
        buf.extend_from_slice(&1u32.to_le_bytes()); // version
        buf.extend_from_slice(&0u32.to_le_bytes()); // object_count
        buf.extend_from_slice(&0u64.to_le_bytes()); // index_offset
        buf.extend_from_slice(&0u64.to_le_bytes()); // data_offset
        
        let mut cursor = Cursor::new(&buf);
        let result = PackfileHeader::read(&mut cursor);
        
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), ChitaError::Serialization(_)));
    }

    #[test]
    fn test_header_invalid_version() {
        let mut buf = Vec::new();
        buf.extend_from_slice(crate::packfile::PACKFILE_MAGIC.as_slice());
        buf.extend_from_slice(&999u32.to_le_bytes()); // Wrong version
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.extend_from_slice(&0u64.to_le_bytes());
        
        let mut cursor = Cursor::new(&buf);
        let result = PackfileHeader::read(&mut cursor);
        
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), ChitaError::Serialization(_)));
    }

    #[test]
    fn test_header_verify() {
        let header = PackfileHeader::new(5, 100, 200);
        assert!(header.verify().is_ok());
        
        let mut bad_header = header;
        bad_header.magic = *b"BAD!";
        assert!(bad_header.verify().is_err());
        
        let mut bad_header = header;
        bad_header.version = 999;
        assert!(bad_header.verify().is_err());
    }
}