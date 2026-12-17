//! Packfile writer with streaming support.

use super::crc32c::{crc32c, Crc32cHasher};
use super::delta::compute_delta;
use super::{
    PackfileHeader, PackfileIndex, PackfileIndexEntry, PackfileTrailer, FLAG_HAS_BASE,
    FLAG_IS_DELTA,
};
use chita_core::ids::ObjectId;
use chita_core::traits::ObjectKind;
use chita_core::error::{ChitaError, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Entry to be written to packfile
pub struct PackfileEntry {
    pub id: ObjectId,
    pub kind: ObjectKind,
    pub data: Vec<u8>,
    pub base_id: Option<ObjectId>, // For delta compression
}

/// Streaming packfile writer that writes directly to file without buffering all data in memory.
pub struct PackfileWriter {
    file: File,
    index_entries: Vec<PackfileIndexEntry>,
    data_start_pos: u64,
    object_count: u32,
}

impl PackfileWriter {
    /// Create a new packfile writer at the given path.
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
            .map_err(|e| ChitaError::StorageError(format!("Failed to create packfile: {}", e)))?;
        let header = PackfileHeader::new(0, 0, PackfileHeader::SIZE as u64);
        header.write(&mut file)?;
        let data_start_pos = PackfileHeader::SIZE as u64;
        
        Ok(Self {
            file,
            index_entries: Vec::new(),
            data_start_pos,
            object_count: 0,
        })
    }
    
    /// Add an object to the packfile. Compresses and writes immediately (streaming).
    pub fn add_object(&mut self, entry: PackfileEntry) -> Result<()> {
        // Encode object as loose format: "kind size\0" + data
        let loose_data = crate::encode_loose_object(entry.kind, &entry.data);
        
        // Try delta compression if base_id provided (requires base object data)
        let (compressed_data, flags, base_object_id) = if let Some(base_id) = entry.base_id {
            // For delta compression, we need the base object data
            // This is a placeholder - in real implementation, we'd fetch from object store
            let base_data = Vec::new(); // Would need object store access
            if base_data.is_empty() {
                // Skip delta if no base data available
                let compressed = zstd::encode_all(&loose_data[..], 3)
                    .map_err(|e| ChitaError::StorageError(format!("Zstd compression failed: {}", e)))?;
                (compressed, 0, None)
            } else {
                let delta_data = compute_delta(&base_data, &loose_data)?;
                (delta_data, FLAG_IS_DELTA | FLAG_HAS_BASE, Some(base_id))
            }
        } else {
            // Compress with zstd
            let compressed = zstd::encode_all(&loose_data[..], 3)
                .map_err(|e| ChitaError::StorageError(format!("Zstd compression failed: {}", e)))?;
            (compressed, 0, None)
        };
        
        // Calculate CRC32C of compressed data
        let obj_crc32c = crc32c(&compressed_data);
        
        // Write compressed data to file
        let offset = self.file.stream_position()
            .map_err(|e| ChitaError::StorageError(format!("Failed to get file position: {}", e)))?;
        
        self.file.write_all(&compressed_data)
            .map_err(|e| ChitaError::StorageError(format!("Failed to write object data: {}", e)))?;
        
        // Record index entry
        let compressed_size = u32::try_from(compressed_data.len()).map_err(|_| {
            ChitaError::StorageError("Compressed object exceeds packfile format limit".to_string())
        })?;
        let index_entry = PackfileIndexEntry::new(
            entry.id,
            offset,
            compressed_size,
            obj_crc32c,
            flags,
            base_object_id,
        );
        
        self.index_entries.push(index_entry);
        self.object_count = self.object_count.checked_add(1).ok_or_else(|| {
            ChitaError::StorageError("Packfile object count exceeds format limit".to_string())
        })?;
        
        Ok(())
    }
    
    /// Finish writing the packfile: write index, trailer, and update header.
    pub fn finish(mut self) -> Result<()> {
        // Write index
        let index_offset = self.file.stream_position()
            .map_err(|e| ChitaError::StorageError(format!("Failed to get index offset: {}", e)))?;
        
        let index = PackfileIndex::from_entries(self.index_entries);
        let mut index_data = Vec::with_capacity(index.serialized_size());
        index.write(&mut index_data)?;
        self.file.write_all(&index_data)
            .map_err(|e| ChitaError::StorageError(format!("Failed to write index: {}", e)))?;
        let data_end = self.file.stream_position()
            .map_err(|e| ChitaError::StorageError(format!("Failed to get packfile size: {}", e)))?;
        
        let header = PackfileHeader::new(self.object_count, index_offset, self.data_start_pos);
        self.file.seek(SeekFrom::Start(0))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to header: {}", e)))?;
        header.write(&mut self.file)?;
        self.file.flush()
            .map_err(|e| ChitaError::StorageError(format!("Failed to flush packfile: {}", e)))?;

        self.file.seek(SeekFrom::Start(0))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek for checksum: {}", e)))?;
        let mut hasher = Crc32cHasher::new();
        let mut remaining = data_end;
        let mut buffer = vec![0u8; 8192];
        while remaining > 0 {
            let to_read = std::cmp::min(buffer.len() as u64, remaining) as usize;
            self.file.read_exact(&mut buffer[..to_read])
                .map_err(|e| ChitaError::StorageError(format!("Failed to read for checksum: {}", e)))?;
            hasher.update(&buffer[..to_read]);
            remaining -= to_read as u64;
        }

        let trailer = PackfileTrailer::new(hasher.finalize());
        self.file.seek(SeekFrom::Start(data_end))
            .map_err(|e| ChitaError::StorageError(format!("Failed to seek to trailer: {}", e)))?;
        trailer.write(&mut self.file)?;
        self.file.flush()
            .map_err(|e| ChitaError::StorageError(format!("Failed to flush packfile: {}", e)))?;
        
        Ok(())
    }
    
    /// Get the number of objects written
    pub fn object_count(&self) -> u32 {
        self.object_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::traits::ObjectKind;
    use tempfile::tempdir;
    
    #[test]
    fn test_packfile_writer_basic() {
        let temp_dir = tempdir().unwrap();
        let packfile_path = temp_dir.path().join("test.pack");
        
        let mut writer = PackfileWriter::create(&packfile_path).unwrap();
        
        let id1 = crate::compute_object_id(ObjectKind::Blob, b"object 1");
        writer.add_object(PackfileEntry {
            id: id1,
            kind: ObjectKind::Blob,
            data: b"Hello, world!".to_vec(),
            base_id: None,
        }).unwrap();
        
        let id2 = crate::compute_object_id(ObjectKind::Blob, b"object 2");
        writer.add_object(PackfileEntry {
            id: id2,
            kind: ObjectKind::Blob,
            data: b"Another object".to_vec(),
            base_id: None,
        }).unwrap();
        
        writer.finish().unwrap();
        
        // Verify file exists
        assert!(packfile_path.exists());
    }
}