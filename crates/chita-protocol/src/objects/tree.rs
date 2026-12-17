//! Tree object - directory listing with sorted entries.

use crate::error::{Error, Result};
use crate::objects::TreeEntry;
use chita_core::ids::TreeId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A tree represents a directory listing with sorted entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    entries: Vec<TreeEntry>,
}

impl Tree {
    /// Create a new tree from entries.
    /// Entries will be sorted by name.
    pub fn new(mut entries: Vec<TreeEntry>) -> Self {
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Self { entries }
    }

    /// Create an empty tree.
    pub fn empty() -> Self {
        Self { entries: Vec::new() }
    }

    /// Get the tree entries (sorted by name).
    pub fn entries(&self) -> &[TreeEntry] {
        &self.entries
    }

    /// Get mutable reference to entries (caller must maintain sorted order).
    pub fn entries_mut(&mut self) -> &mut Vec<TreeEntry> {
        &mut self.entries
    }

    /// Add an entry to the tree, maintaining sorted order.
    pub fn add_entry(&mut self, entry: TreeEntry) -> Result<()> {
        // Validate name doesn't already exist
        if self.entries.iter().any(|e| e.name == entry.name) {
            return Err(Error::InvalidObject(format!("Duplicate entry name: {}", entry.name)));
        }
        
        // Insert in sorted position
        let pos = self.entries.binary_search_by(|e| e.name.cmp(&entry.name))
            .unwrap_or_else(|i| i);
        self.entries.insert(pos, entry);
        Ok(())
    }

    /// Remove an entry by name.
    pub fn remove_entry(&mut self, name: &str) -> Option<TreeEntry> {
        let pos = self.entries.iter().position(|e| e.name == name)?;
        Some(self.entries.remove(pos))
    }

    /// Get an entry by name.
    pub fn get_entry(&self, name: &str) -> Option<&TreeEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// Get the number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if the tree is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Compute the TreeId for this tree's content.
    pub fn id(&self) -> TreeId {
        use blake3;
        use chita_core::ids::{derive_domain_key, TREE_DOMAIN, ObjectId};
        
        // Serialize entries in canonical form for hashing
        let mut data = Vec::new();
        for entry in &self.entries {
            data.extend_from_slice(&(entry.mode.as_octal() as u32).to_le_bytes());
            data.extend_from_slice(entry.name.as_bytes());
            data.push(0); // null terminator
            data.extend_from_slice(entry.object_id.as_bytes());
        }
        
        let key = derive_domain_key(TREE_DOMAIN);
        let hash = blake3::keyed_hash(&key, &data);
        ObjectId::from(hash).into()
    }

    /// Validate tree invariants (sorted entries, no duplicates).
    pub fn validate(&self) -> Result<()> {
        // Check sorted order
        for i in 1..self.entries.len() {
            if self.entries[i-1].name >= self.entries[i].name {
                return Err(Error::InvalidObject("Tree entries must be sorted by name".to_string()));
            }
        }
        // Check no duplicates (already covered by sorted check, but explicit)
        for i in 1..self.entries.len() {
            if self.entries[i-1].name == self.entries[i].name {
                return Err(Error::InvalidObject("Tree entries must not have duplicate names".to_string()));
            }
        }
        // Validate each entry name
        for entry in &self.entries {
            TreeEntry::validate_name(&entry.name)?;
        }
        Ok(())
    }
}

impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Tree ({} entries):", self.entries.len())?;
        for entry in &self.entries {
            writeln!(f, "  {}", entry)?;
        }
        Ok(())
    }
}

impl Default for Tree {
    fn default() -> Self {
        Self::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::FileMode;
    use chita_core::ids::ObjectId;

    #[test]
    fn test_tree_new_sorts_entries() {
        let entries = vec![
            TreeEntry::new(FileMode::Regular, "zebra.txt".to_string(), ObjectId::from_bytes([0x01; 32])).unwrap(),
            TreeEntry::new(FileMode::Regular, "apple.txt".to_string(), ObjectId::from_bytes([0x02; 32])).unwrap(),
            TreeEntry::new(FileMode::Regular, "banana.txt".to_string(), ObjectId::from_bytes([0x03; 32])).unwrap(),
        ];
        let tree = Tree::new(entries);
        assert_eq!(tree.entries()[0].name, "apple.txt");
        assert_eq!(tree.entries()[1].name, "banana.txt");
        assert_eq!(tree.entries()[2].name, "zebra.txt");
    }

    #[test]
    fn test_tree_empty() {
        let tree = Tree::empty();
        assert!(tree.is_empty());
        assert_eq!(tree.len(), 0);
    }

    #[test]
    fn test_tree_add_entry() {
        let mut tree = Tree::empty();
        tree.add_entry(TreeEntry::new(FileMode::Regular, "file.txt".to_string(), ObjectId::from_bytes([0x42; 32])).unwrap()).unwrap();
        assert_eq!(tree.len(), 1);
    }

    #[test]
    fn test_tree_add_entry_duplicate_fails() {
        let mut tree = Tree::empty();
        let entry = TreeEntry::new(FileMode::Regular, "file.txt".to_string(), ObjectId::from_bytes([0x42; 32])).unwrap();
        tree.add_entry(entry).unwrap();
        let entry2 = TreeEntry::new(FileMode::Regular, "file.txt".to_string(), ObjectId::from_bytes([0x43; 32])).unwrap();
        assert!(tree.add_entry(entry2).is_err());
    }

    #[test]
    fn test_tree_validate() {
        let entries = vec![
            TreeEntry::new(FileMode::Regular, "a.txt".to_string(), ObjectId::from_bytes([0x01; 32])).unwrap(),
            TreeEntry::new(FileMode::Regular, "b.txt".to_string(), ObjectId::from_bytes([0x02; 32])).unwrap(),
        ];
        let tree = Tree::new(entries);
        assert!(tree.validate().is_ok());
    }

    #[test]
    fn test_tree_validate_unsorted_fails() {
        // Manually create unsorted tree (bypassing Tree::new)
        let entries = vec![
            TreeEntry::new(FileMode::Regular, "b.txt".to_string(), ObjectId::from_bytes([0x01; 32])).unwrap(),
            TreeEntry::new(FileMode::Regular, "a.txt".to_string(), ObjectId::from_bytes([0x02; 32])).unwrap(),
        ];
        let tree = Tree { entries };
        assert!(tree.validate().is_err());
    }
}