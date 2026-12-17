//! Packfile trailer with CRC32C.

use chita_core::error::{ChitaError, Result};
use std::io::{Read, Write};

/// Packfile trailer containing CRC32C of the entire file except the trailer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackfileTrailer {
    pub crc32c: u32,
}

impl PackfileTrailer {
    /// Size of the trailer in bytes (4 bytes for CRC32C)
    pub const SIZE: usize = 4;

    /// Create a new trailer with the given CRC32C.
    pub fn new(crc32c: u32) -> Self {
        Self { crc32c }
    }

    /// Write the trailer to a writer.
    pub fn write<W: Write>(&self, writer: &mut W) -> Result<()> {
        writer.write_all(&self.crc32c.to_le_bytes()).map_err(ChitaError::Io)?;
        Ok(())
    }

    /// Read the trailer from a reader (at the end of the file).
    pub fn read<R: Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        // Seek to 4 bytes from the end
        let len = reader.stream_position().map_err(ChitaError::Io)?;
        reader.seek(std::io::SeekFrom::End(-(Self::SIZE as i64))).map_err(ChitaError::Io)?;
        
        let mut crc32c_bytes = [0u8; 4];
        reader.read_exact(&mut crc32c_bytes).map_err(ChitaError::Io)?;
        let crc32c = u32::from_le_bytes(crc32c_bytes);
        
        // Restore position
        reader.seek(std::io::SeekFrom::Start(len)).map_err(ChitaError::Io)?;
        
        Ok(Self { crc32c })
    }

    /// Read trailer from the last 4 bytes of a byte slice.
    pub fn read_from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < Self::SIZE {
            return Err(ChitaError::Serialization(
                format!("Not enough bytes for trailer: need {}, got {}", Self::SIZE, bytes.len())
            ));
        }
        
        let crc32c_bytes = &bytes[bytes.len() - Self::SIZE..];
        let crc32c = u32::from_le_bytes([crc32c_bytes[0], crc32c_bytes[1], crc32c_bytes[2], crc32c_bytes[3]]);
        
        Ok(Self { crc32c })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_trailer_write_read() {
        let trailer = PackfileTrailer::new(0x12345678);
        let mut buf = Vec::new();
        trailer.write(&mut buf).unwrap();
        
        assert_eq!(buf.len(), PackfileTrailer::SIZE);
        assert_eq!(buf, [0x78, 0x56, 0x34, 0x12]); // little-endian
        
        let mut cursor = Cursor::new(&buf);
        let read_trailer = PackfileTrailer::read(&mut cursor).unwrap();
        
        assert_eq!(trailer, read_trailer);
    }

    #[test]
    fn test_trailer_read_from_bytes() {
        let mut data = vec![0, 1, 2, 3, 4, 5, 6, 7];
        // Append trailer
        data.extend_from_slice(&0x12345678u32.to_le_bytes());
        
        let trailer = PackfileTrailer::read_from_bytes(&data).unwrap();
        assert_eq!(trailer.crc32c, 0x12345678);
    }

    #[test]
    fn test_trailer_read_from_bytes_too_short() {
        let data = vec![0, 1, 2]; // Only 3 bytes
        let result = PackfileTrailer::read_from_bytes(&data);
        
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), ChitaError::Serialization(_)));
    }
}