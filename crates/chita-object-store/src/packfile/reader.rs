//! Packfile reader with streaming support.

use super::crc32c::crc32c;
use super::{
    decode_loose_object, PackfileHeader, PackfileIndex, PackfileIndexEntry, PackfileTrailer,
    FLAG_IS_DELTA,
};
use chita_core::ids::ObjectId;
use chita_core::error::{ChitaError, Result};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Streaming packfile reader that reads objects on-demand without loading entire file.
pub struct PackfileReader {
    file: BufReader<File>,
    header: PackfileHeader,
    index_entries: Vec<PackfileIndexEntry>,
    trailer: PackfileTrailer,
    verified: bool,
}

impl PackfileReader {
    /// Open a packfile for reading.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(path)
            .map_err(|e| ChitaError::StorageError(format!("Failed to open packfile: {}", e)))?;
        let mut reader = BufReader::new(file);
        
        let header = PackfileHeader::read(&mut reader)?;
        header.verify()?;
        
        // Read index
        reader.seek(SeekFrom::Start(header.index_offset))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to index: {}", e)))?;
        
        let index = PackfileIndex::read(&mut reader, header.object_count)?;
        let index_entries = index.into_iter().collect();
        let trailer = PackfileTrailer::read(&mut reader)?;
        
        Ok(Self {
            file: reader,
            header,
            index_entries,
            trailer,
            verified: false,
        })
    }
    
    /// Verify the integrity of the entire packfile.
    pub fn verify_integrity(&mut self) -> Result<()> {
        if self.verified {
            return Ok(());
        }
        
        // Rewind to start
        self.file.seek(SeekFrom::Start(0))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to start: {}", e)))?;
        
        // Hash everything except trailer
        let total_size = self.file.get_ref().metadata()
            .map_err(|e| ChitaError::StorageError(format!("Failed to get file metadata: {}", e)))?.len();
        let data_size = total_size.checked_sub(PackfileTrailer::SIZE as u64)
            .ok_or_else(|| ChitaError::InvalidObject("Packfile is shorter than its trailer".into()))?;
        
        let mut remaining = data_size;
        let mut buffer = vec![0u8; 8192];
        let mut hasher = super::Crc32cHasher::new();
        
        while remaining > 0 {
            let to_read = std::cmp::min(buffer.len() as u64, remaining) as usize;
            self.file.read_exact(&mut buffer[..to_read])
                .map_err(|e| ChitaError::StorageError(format!("Failed to read for verification: {}", e)))?;
            hasher.update(&buffer[..to_read]);
            remaining -= to_read as u64;
        }
        
        let computed_crc = hasher.finalize();
        
        if computed_crc != self.trailer.crc32c {
            return Err(ChitaError::InvalidObject(format!(
                "Packfile CRC32C mismatch: expected {:08x}, got {:08x}",
                self.trailer.crc32c, computed_crc
            )));
        }
        
        // Also verify each object's CRC32C
        for entry in &self.index_entries {
            self.file.seek(SeekFrom::Start(entry.offset))
                .map_err(|e| ChitaError::StorageError(format!("Failed to seek to object: {}", e)))?;
            
            let mut obj_buffer = vec![0u8; entry.size as usize];
            self.file.read_exact(&mut obj_buffer)
                .map_err(|e| ChitaError::StorageError(format!("Failed to read object: {}", e)))?;
            
            let obj_crc = crc32c(&obj_buffer);
            if obj_crc != entry.crc32c {
                return Err(ChitaError::InvalidObject(format!(
                    "Object {} CRC32C mismatch: expected {:08x}, got {:08x}",
                    entry.object_id.to_hex(), entry.crc32c, obj_crc
                )));
            }
        }
        
        self.verified = true;
        Ok(())
    }
    
    /// Get an object by ID.
    pub fn get_object(&mut self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        // Binary search in sorted index
        let idx = self.index_entries.binary_search_by(|e| e.object_id.cmp(id));
        let idx = match idx {
            Ok(i) => i,
            Err(_) => return Ok(None),
        };
        
        let entry = &self.index_entries[idx];
        
        // Seek to object data
        self.file.seek(SeekFrom::Start(entry.offset))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to object: {}", e)))?;
        
        // Read compressed data
        let mut compressed = vec![0u8; entry.size as usize];
        self.file.read_exact(&mut compressed)
            .map_err(|e| ChitaError::StorageError(format!("Failed to read object data: {}", e)))?;
        
        // Verify object CRC32C
        let obj_crc = crc32c(&compressed);
        if obj_crc != entry.crc32c {
            return Err(ChitaError::InvalidObject(format!(
                "Object {} CRC32C mismatch during read", id.to_hex()
            )));
        }
        
        // Check if delta compressed
        if entry.flags & FLAG_IS_DELTA != 0 {
            return Err(ChitaError::NotImplemented("Delta object reading not fully implemented".into()));
        }
        
        // Decompress with zstd
        let decompressed = zstd::decode_all(&compressed[..])
            .map_err(|e| ChitaError::StorageError(format!("Zstd decompression failed: {}", e)))?;
        
        // Decode loose object format
        let (_kind, data) = decode_loose_object(&decompressed)?;
        
        Ok(Some(data))
    }
    
    /// Stream an object by ID (for large objects that don't fit in memory).
    pub fn get_object_streaming(&mut self, id: &ObjectId) -> Result<Option<PackfileObjectStream<'_>>> {
        let idx = self.index_entries.binary_search_by(|e| e.object_id.cmp(id));
        let idx = match idx {
            Ok(i) => i,
            Err(_) => return Ok(None),
        };
        
        let entry = self.index_entries[idx].clone();
        
        self.file.seek(SeekFrom::Start(entry.offset))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to object: {}", e)))?;
        
        Ok(Some(PackfileObjectStream {
            reader: self.file.by_ref(),
            bytes_remaining: u64::from(entry.size),
        }))
    }
    
    /// List all objects in the packfile.
    pub fn list_objects(&self) -> Vec<ObjectId> {
        self.index_entries.iter().map(|e| e.object_id).collect()
    }
    
    /// Get the packfile header.
    pub fn header(&self) -> &PackfileHeader {
        &self.header
    }
    
    /// Get the packfile trailer.
    pub fn trailer(&self) -> &PackfileTrailer {
        &self.trailer
    }
}

/// Streaming reader for a single packfile object.
pub struct PackfileObjectStream<'a> {
    reader: &'a mut std::io::BufReader<File>,
    bytes_remaining: u64,
}

impl<'a> Read for PackfileObjectStream<'a> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.bytes_remaining == 0 {
            return Ok(0);
        }
        
        let to_read = std::cmp::min(buf.len() as u64, self.bytes_remaining) as usize;
        let n = self.reader.read(&mut buf[..to_read])?;
        self.bytes_remaining -= n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packfile::{PackfileEntry, PackfileWriter};
    use chita_core::traits::ObjectKind;
    use tempfile::tempdir;
    
    #[test]
    fn test_packfile_reader_basic() {
        let temp_dir = tempdir().unwrap();
        let packfile_path = temp_dir.path().join("test.pack");
        
        // Create a test packfile first
        {
            let mut writer = PackfileWriter::create(&packfile_path).unwrap();
            
            let id1 = crate::compute_object_id(ObjectKind::Blob, b"object 1");
            writer.add_object(PackfileEntry {
                id: id1,
                kind: ObjectKind::Blob,
                data: b"Hello, world!".to_vec(),
                base_id: None,
            }).unwrap();
            
            writer.finish().unwrap();
        }
        
        // Now read it back
        let mut reader = PackfileReader::open(&packfile_path).unwrap();
        reader.verify_integrity().unwrap();
        
        let obj = reader
            .get_object(&crate::compute_object_id(ObjectKind::Blob, b"object 1"))
            .unwrap()
            .unwrap();
        assert_eq!(obj, b"Hello, world!");
        
        // Non-existent object
        let obj = reader
            .get_object(&crate::compute_object_id(ObjectKind::Blob, b"nonexistent"))
            .unwrap();
        assert!(obj.is_none());
        
        // List objects
        let objects = reader.list_objects();
        assert_eq!(objects.len(), 1);
    }
}