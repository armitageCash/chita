//! Serialization traits for chita-protocol.
//!
//! Provides unified Serialize and Deserialize traits with format-specific methods.

use crate::codecs::{from_cbor, from_json, from_msgpack, to_cbor, to_json, to_msgpack};
use crate::error::Result;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Trait for serializing to multiple formats.
pub trait SerializeExt: Serialize + Sized {
    /// Serialize to CBOR (deterministic encoding).
    fn to_cbor(&self) -> Result<Vec<u8>> {
        to_cbor(self)
    }

    /// Serialize to MessagePack (struct format).
    fn to_msgpack(&self) -> Result<Vec<u8>> {
        to_msgpack(self)
    }

    /// Serialize to JSON.
    fn to_json(&self) -> Result<Vec<u8>> {
        to_json(self)
    }
}

/// Trait for deserializing from multiple formats.
pub trait DeserializeExt: for<'de> Deserialize<'de> + Sized {
    /// Deserialize from CBOR.
    fn from_cbor(data: &[u8]) -> Result<Self> {
        from_cbor(data)
    }

    /// Deserialize from MessagePack.
    fn from_msgpack(data: &[u8]) -> Result<Self> {
        from_msgpack(data)
    }

    /// Deserialize from JSON.
    fn from_json(data: &[u8]) -> Result<Self> {
        from_json(data)
    }
}

/// Trait for ObjectId hex serialization/deserialization.
/// Implement this on types that contain ObjectId fields to enable hex encoding in JSON.
pub trait ObjectIdHex: Sized {
    fn serialize_object_id<S>(
        &self,
        _serializer: S,
    ) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // Default implementation - no-op
        Err(serde::ser::Error::custom("not implemented"))
    }

    fn deserialize_object_id<'de, D>(
        _deserializer: D,
    ) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Err(serde::de::Error::custom("not implemented"))
    }
}

// Blanket implementations for all types that implement serde's Serialize/Deserialize
impl<T: Serialize + Sized> SerializeExt for T {}
impl<T: for<'de> Deserialize<'de> + Sized> DeserializeExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::Blob;

    #[test]
    fn test_serialize_ext_blob() {
        let blob = Blob::new(vec![1, 2, 3]);
        let cbor = blob.to_cbor().unwrap();
        let msgpack = blob.to_msgpack().unwrap();
        let json = blob.to_json().unwrap();
        
        assert!(!cbor.is_empty());
        assert!(!msgpack.is_empty());
        assert!(!json.is_empty());
    }

    #[test]
    fn test_deserialize_ext_blob() {
        let blob = Blob::new(vec![1, 2, 3]);
        let cbor = blob.to_cbor().unwrap();
        let deserialized: Blob = Blob::from_cbor(&cbor).unwrap();
        assert_eq!(blob, deserialized);
    }

    #[test]
    fn test_serialize_ext_all_formats() {
        let blob = Blob::new(vec![1, 2, 3]);
        
        let cbor = blob.to_cbor().unwrap();
        let msgpack = blob.to_msgpack().unwrap();
        let json = blob.to_json().unwrap();
        
        let _: Blob = Blob::from_cbor(&cbor).unwrap();
        let _: Blob = Blob::from_msgpack(&msgpack).unwrap();
        let _: Blob = Blob::from_json(&json).unwrap();
    }
}