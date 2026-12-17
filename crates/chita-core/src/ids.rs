//! Object identifiers with domain separation.
//!
//! This module provides content-addressable object identifiers using BLAKE3 hashing
//! with domain separation tags for different object types.

use blake3;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::Hash;
use std::str::FromStr;

/// Domain separation tags for different object types
pub const COMMIT_DOMAIN: &[u8] = b"chita/commit/v1";
pub const TREE_DOMAIN: &[u8] = b"chita/tree/v1";
pub const BLOB_DOMAIN: &[u8] = b"chita/blob/v1";
pub const TAG_DOMAIN: &[u8] = b"chita/tag/v1";

/// Hash content using keyed BLAKE3 with a key derived from the domain.
pub fn hash_with_domain(domain: &[u8], data: &[u8]) -> [u8; 32] {
    let key = derive_domain_key(domain);
    *blake3::keyed_hash(&key, data).as_bytes()
}

/// Derive a 32-byte BLAKE3 key from a domain separation tag.
pub fn derive_domain_key(domain: &[u8]) -> [u8; 32] {
    blake3::derive_key("chita domain key", domain)
}

/// A BLAKE3 hash (32 bytes) used as a content-addressable object identifier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectId([u8; 32]);

impl ObjectId {
    /// Create an ObjectId from raw 32 bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Get the raw bytes of the ObjectId.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Convert to a hex string (64 characters).
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    /// Parse an ObjectId from a hex string.
    pub fn from_hex(hex_str: &str) -> Result<Self, hex::FromHexError> {
        let bytes = hex::decode(hex_str)?;
        if bytes.len() != 32 {
            return Err(hex::FromHexError::InvalidStringLength);
        }
        let mut array = [0u8; 32];
        array.copy_from_slice(&bytes);
        Ok(Self(array))
    }
}

impl From<blake3::Hash> for ObjectId {
    fn from(hash: blake3::Hash) -> Self {
        Self(*hash.as_bytes())
    }
}

impl From<&blake3::Hash> for ObjectId {
    fn from(hash: &blake3::Hash) -> Self {
        Self(*hash.as_bytes())
    }
}

impl From<ObjectId> for [u8; 32] {
    fn from(id: ObjectId) -> Self {
        id.0
    }
}

impl AsRef<[u8]> for ObjectId {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({})", self.to_hex())
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

impl FromStr for ObjectId {
    type Err = hex::FromHexError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_hex(s)
    }
}

/// Macro to create newtype wrappers around ObjectId with domain separation.
macro_rules! define_object_id {
    ($name:ident, $domain:expr) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(ObjectId);

        impl $name {
            /// Create a new ID from raw data using domain-separated BLAKE3 hashing.
            pub fn from_data(data: &[u8]) -> Self {
                Self(ObjectId::from_bytes(hash_with_domain($domain, data)))
            }

            /// Get the raw bytes of the underlying ObjectId.
            pub fn as_bytes(&self) -> &[u8; 32] {
                self.0.as_bytes()
            }

            /// Convert to a hex string.
            pub fn to_hex(&self) -> String {
                self.0.to_hex()
            }

            /// Parse from a hex string.
            pub fn from_hex(hex_str: &str) -> Result<Self, hex::FromHexError> {
                Ok(Self(ObjectId::from_hex(hex_str)?))
            }
        }

        impl From<$name> for ObjectId {
            fn from(id: $name) -> ObjectId {
                id.0
            }
        }

        impl From<&$name> for ObjectId {
            fn from(id: &$name) -> ObjectId {
                id.0
            }
        }

        impl From<ObjectId> for $name {
            fn from(id: ObjectId) -> Self {
                Self(id)
            }
        }

        impl From<&ObjectId> for $name {
            fn from(id: &ObjectId) -> Self {
                Self(*id)
            }
        }

        impl AsRef<[u8]> for $name {
            fn as_ref(&self) -> &[u8] {
                self.0.as_ref()
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.to_hex())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.to_hex())
            }
        }

        impl FromStr for $name {
            type Err = hex::FromHexError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::from_hex(s)
            }
        }
    };
}

// Define the four object ID types with domain separation
define_object_id!(CommitId, COMMIT_DOMAIN);
define_object_id!(TreeId, TREE_DOMAIN);
define_object_id!(BlobId, BLOB_DOMAIN);
define_object_id!(TagId, TAG_DOMAIN);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_object_id_from_blake3_hash() {
        let data = b"test data";
        let hash = blake3::hash(data);
        let object_id = ObjectId::from(hash);

        assert_eq!(object_id.as_bytes().len(), 32);
        assert_eq!(object_id.as_bytes(), hash.as_bytes());
    }
}