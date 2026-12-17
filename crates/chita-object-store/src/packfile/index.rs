//! Packfile index structures.

use chita_core::ids::ObjectId;
use chita_core::error::{ChitaError, Result};
use std::io::{Read, Write};

/// Packfile index entry.
/// 
/// Layout (little-endian):
/// - object_id: 32 bytes
/// - offset: u64
/// - size: u32 (compressed size)
/// - crc32c: u32
/// - flags: u8
/// - base_object_id: Option<ObjectId> (32 bytes if present, 0 bytes if not)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackfileIndexEntry {
    pub object_id: ObjectId,
    pub offset: u64,
    pub size: u32,
    pub crc32c: u32,
    pub flags: u8,
    pub base_object_id: Option<ObjectId>,
}

impl PackfileIndexEntry {
    /// Size of the fixed part of the entry (32 + 8 + 4 + 4 + 1 = 49 bytes)
    /// Plus 32 bytes if has_base flag is set.
    pub const FIXED_SIZE: usize = 49;

    /// Create a new index entry.
    pub fn new(object_id: ObjectId, offset: u64, size: u32, crc32c: u32, flags: u8, base_object_id: Option<ObjectId>) -> Self {
        Self {
            object_id,
            offset,
            size,
            crc32c,
            flags,
            base_object_id,
        }
    }

    /// Check if this entry is a delta.
    pub fn is_delta(&self) -> bool {
        self.flags & super::FLAG_IS_DELTA != 0
    }

    /// Check if this entry has a base object.
    pub fn has_base(&self) -> bool {
        self.flags & super::FLAG_HAS_BASE != 0
    }

    /// Calculate the total size of this entry when serialized.
    pub fn serialized_size(&self) -> usize {
        Self::FIXED_SIZE + if self.has_base() { 32 } else { 0 }
    }

    /// Write the entry to a writer.
    pub fn write<W: Write>(&self, writer: &mut W) -> Result<()> {
        writer.write_all(self.object_id.as_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.offset.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.size.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&self.crc32c.to_le_bytes()).map_err(ChitaError::Io)?;
        writer.write_all(&[self.flags]).map_err(ChitaError::Io)?;
        
        if let Some(base_id) = self.base_object_id {
            writer.write_all(base_id.as_bytes()).map_err(ChitaError::Io)?;
        }
        
        Ok(())
    }

    /// Read an entry from a reader.
    pub fn read<R: Read>(reader: &mut R) -> Result<Self> {
        let mut object_id_bytes = [0u8; 32];
        reader.read_exact(&mut object_id_bytes).map_err(ChitaError::Io)?;
        let object_id = ObjectId::from_bytes(object_id_bytes);

        let mut offset_bytes = [0u8; 8];
        reader.read_exact(&mut offset_bytes).map_err(ChitaError::Io)?;
        let offset = u64::from_le_bytes(offset_bytes);

        let mut size_bytes = [0u8; 4];
        reader.read_exact(&mut size_bytes).map_err(ChitaError::Io)?;
        let size = u32::from_le_bytes(size_bytes);

        let mut crc32c_bytes = [0u8; 4];
        reader.read_exact(&mut crc32c_bytes).map_err(ChitaError::Io)?;
        let crc32c = u32::from_le_bytes(crc32c_bytes);

        let mut flags_bytes = [0u8; 1];
        reader.read_exact(&mut flags_bytes).map_err(ChitaError::Io)?;
        let flags = flags_bytes[0];

        let base_object_id = if flags & super::FLAG_HAS_BASE != 0 {
            let mut base_id_bytes = [0u8; 32];
            reader.read_exact(&mut base_id_bytes).map_err(ChitaError::Io)?;
            Some(ObjectId::from_bytes(base_id_bytes))
        } else {
            None
        };

        Ok(Self {
            object_id,
            offset,
            size,
            crc32c,
            flags,
            base_object_id,
        })
    }
}

/// Packfile index - a sorted collection of index entries.
#[derive(Debug, Clone, Default)]
pub struct PackfileIndex {
    entries: Vec<PackfileIndexEntry>,
}

impl PackfileIndex {
    /// Create a new empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an index from entries (will sort by object_id).
    pub fn from_entries(mut entries: Vec<PackfileIndexEntry>) -> Self {
        entries.sort_by(|a, b| a.object_id.cmp(&b.object_id));
        Self { entries }
    }

    /// Add an entry to the index (maintains sorted order).
    pub fn add(&mut self, entry: PackfileIndexEntry) {
        // Insert in sorted position
        let pos = self.entries.binary_search_by(|e| e.object_id.cmp(&entry.object_id))
            .unwrap_or_else(|i| i);
        self.entries.insert(pos, entry);
    }

    /// Get all entries.
    pub fn entries(&self) -> &[PackfileIndexEntry] {
        &self.entries
    }

    /// Get the number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if index is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Find an entry by object ID (binary search).
    pub fn find(&self, id: &ObjectId) -> Option<&PackfileIndexEntry> {
        self.entries.binary_search_by(|e| e.object_id.cmp(id))
            .ok()
            .map(|i| &self.entries[i])
    }

    /// Get an entry by index.
    pub fn get(&self, index: usize) -> Option<&PackfileIndexEntry> {
        self.entries.get(index)
    }

    /// Calculate total serialized size of the index.
    pub fn serialized_size(&self) -> usize {
        self.entries.iter().map(|e| e.serialized_size()).sum()
    }

    /// Write the entire index to a writer.
    pub fn write<W: Write>(&self, writer: &mut W) -> Result<()> {
        for entry in &self.entries {
            entry.write(writer)?;
        }
        Ok(())
    }

    /// Read index entries from a reader (requires knowing count).
    pub fn read<R: Read>(reader: &mut R, count: u32) -> Result<Self> {
        let mut entries = Vec::with_capacity(count as usize);
        for _ in 0..count {
            entries.push(PackfileIndexEntry::read(reader)?);
        }
        Ok(Self { entries })
    }

    /// Iterate over entries.
    pub fn iter(&self) -> std::slice::Iter<'_, PackfileIndexEntry> {
        self.entries.iter()
    }
}

impl IntoIterator for PackfileIndex {
    type Item = PackfileIndexEntry;
    type IntoIter = std::vec::IntoIter<PackfileIndexEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a> IntoIterator for &'a PackfileIndex {
    type Item = &'a PackfileIndexEntry;
    type IntoIter = std::slice::Iter<'a, PackfileIndexEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::ids::ObjectId;
    use std::io::Cursor;

    #[test]
    fn test_index_entry_write_read() {
        let id = ObjectId::from_bytes([0x42; 32]);
        let entry = PackfileIndexEntry::new(id, 1000, 500, 0x12345678, 0, None);
        
        let mut buf = Vec::new();
        entry.write(&mut buf).unwrap();
        
        assert_eq!(buf.len(), PackfileIndexEntry::FIXED_SIZE);
        
        let mut cursor = Cursor::new(&buf);
        let read_entry = PackfileIndexEntry::read(&mut cursor).unwrap();
        
        assert_eq!(entry, read_entry);
    }

    #[test]
    fn test_index_entry_with_base() {
        let id = ObjectId::from_bytes([0x42; 32]);
        let base_id = ObjectId::from_bytes([0x24; 32]);
        let entry = PackfileIndexEntry::new(id, 1000, 500, 0x12345678, crate::packfile::FLAG_IS_DELTA | crate::packfile::FLAG_HAS_BASE, Some(base_id));
        
        let mut buf = Vec::new();
        entry.write(&mut buf).unwrap();
        
        assert_eq!(buf.len(), PackfileIndexEntry::FIXED_SIZE + 32);
        
        let mut cursor = Cursor::new(&buf);
        let read_entry = PackfileIndexEntry::read(&mut cursor).unwrap();
        
        assert_eq!(entry, read_entry);
        assert!(read_entry.is_delta());
        assert!(read_entry.has_base());
        assert_eq!(read_entry.base_object_id, Some(base_id));
    }

    #[test]
    fn test_index_sorting() {
        let id1 = ObjectId::from_bytes([0x11; 32]);
        let id2 = ObjectId::from_bytes([0x22; 32]);
        let id3 = ObjectId::from_bytes([0x33; 32]);
        
        let entries = vec![
            PackfileIndexEntry::new(id2, 0, 0, 0, 0, None),
            PackfileIndexEntry::new(id1, 0, 0, 0, 0, None),
            PackfileIndexEntry::new(id3, 0, 0, 0, 0, None),
        ];
        
        let index = PackfileIndex::from_entries(entries);
        
        assert_eq!(index.entries[0].object_id, id1);
        assert_eq!(index.entries[1].object_id, id2);
        assert_eq!(index.entries[2].object_id, id3);
    }

    #[test]
    fn test_index_find() {
        let id1 = ObjectId::from_bytes([0x11; 32]);
        let id2 = ObjectId::from_bytes([0x22; 32]);
        
        let index = PackfileIndex::from_entries(vec![
            PackfileIndexEntry::new(id1, 100, 50, 0, 0, None),
            PackfileIndexEntry::new(id2, 200, 60, 0, 0, None),
        ]);
        
        let found = index.find(&id1).unwrap();
        assert_eq!(found.offset, 100);
        
        let found = index.find(&id2).unwrap();
        assert_eq!(found.offset, 200);
        
        let not_found = index.find(&ObjectId::from_bytes([0x33; 32]));
        assert!(not_found.is_none());
    }

    #[test]
    fn test_index_add_maintains_order() {
        let id1 = ObjectId::from_bytes([0x11; 32]);
        let id2 = ObjectId::from_bytes([0x22; 32]);
        let id3 = ObjectId::from_bytes([0x33; 32]);
        
        let mut index = PackfileIndex::new();
        index.add(PackfileIndexEntry::new(id2, 0, 0, 0, 0, None));
        index.add(PackfileIndexEntry::new(id1, 0, 0, 0, 0, None));
        index.add(PackfileIndexEntry::new(id3, 0, 0, 0, 0, None));
        
        assert_eq!(index.entries[0].object_id, id1);
        assert_eq!(index.entries[1].object_id, id2);
        assert_eq!(index.entries[2].object_id, id3);
    }

    #[test]
    fn test_index_round_trip_with_optional_base_ids() {
        let base_id = ObjectId::from_bytes([0x24; 32]);
        let index = PackfileIndex::from_entries(vec![
            PackfileIndexEntry::new(
                ObjectId::from_bytes([0x42; 32]),
                100,
                50,
                7,
                crate::packfile::FLAG_IS_DELTA | crate::packfile::FLAG_HAS_BASE,
                Some(base_id),
            ),
            PackfileIndexEntry::new(
                ObjectId::from_bytes([0x11; 32]),
                200,
                60,
                9,
                0,
                None,
            ),
        ]);
        let mut bytes = Vec::new();
        index.write(&mut bytes).unwrap();

        let decoded = PackfileIndex::read(&mut Cursor::new(bytes), 2).unwrap();

        assert_eq!(decoded.entries(), index.entries());
    }
}