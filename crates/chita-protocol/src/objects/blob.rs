//! Blob object - raw byte content.

use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A blob represents raw file content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blob {
    data: Vec<u8>,
}

impl Blob {
    /// Create a new blob from raw bytes.
    pub fn new(data: Vec<u8>) -> Self {
        Self { data }
    }

    /// Create a blob from a byte slice.
    pub fn from_slice(data: &[u8]) -> Self {
        Self { data: data.to_vec() }
    }

    /// Get the raw bytes of the blob.
    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// Get the length of the blob in bytes.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Check if the blob is empty.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Compute the BlobId for this blob's content.
    pub fn id(&self) -> ObjectId {
        use blake3;
        use chita_core::ids::{derive_domain_key, BLOB_DOMAIN};
        
        let key = derive_domain_key(BLOB_DOMAIN);
        let hash = blake3::keyed_hash(&key, &self.data);
        ObjectId::from(hash)
    }
}

impl fmt::Display for Blob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Blob({} bytes)", self.data.len())
    }
}

impl AsRef<[u8]> for Blob {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl From<Vec<u8>> for Blob {
    fn from(data: Vec<u8>) -> Self {
        Self::new(data)
    }
}

impl From<&[u8]> for Blob {
    fn from(data: &[u8]) -> Self {
        Self::from_slice(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blob_new() {
        let blob = Blob::new(vec![1, 2, 3]);
        assert_eq!(blob.as_bytes(), &[1, 2, 3]);
    }

    #[test]
    fn test_blob_from_slice() {
        let blob = Blob::from_slice(&[1, 2, 3]);
        assert_eq!(blob.as_bytes(), &[1, 2, 3]);
    }

    #[test]
    fn test_blob_empty() {
        let blob = Blob::new(vec![]);
        assert!(blob.is_empty());
        assert_eq!(blob.len(), 0);
    }

    #[test]
    fn test_blob_id_deterministic() {
        let blob1 = Blob::new(vec![1, 2, 3]);
        let blob2 = Blob::new(vec![1, 2, 3]);
        assert_eq!(blob1.id(), blob2.id());
    }

    #[test]
    fn test_blob_id_different_content() {
        let blob1 = Blob::new(vec![1, 2, 3]);
        let blob2 = Blob::new(vec![4, 5, 6]);
        assert_ne!(blob1.id(), blob2.id());
    }
}