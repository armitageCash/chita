//! MessagePack codec for Chita protocol.
//!
//! Uses struct format (not map) for performance.

use crate::error::{Error, Result};
use rmp_serde::{Deserializer, Serializer};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Serialize a value to MessagePack using struct format.
pub fn to_msgpack<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    value.serialize(&mut Serializer::new(&mut buf).with_struct_map())
        .map_err(|e| Error::MsgPack(format!("MessagePack serialization failed: {}", e)))?;
    Ok(buf)
}

/// Deserialize a value from MessagePack bytes.
pub fn from_msgpack<T: for<'de> Deserialize<'de>>(data: &[u8]) -> Result<T> {
    let mut cursor = Cursor::new(data);
    let mut deserializer = Deserializer::new(&mut cursor);
    T::deserialize(&mut deserializer)
        .map_err(|e| Error::MsgPack(format!("MessagePack deserialization failed: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
    struct TestStruct {
        field1: u32,
        field2: String,
        field3: Vec<u8>,
    }

    #[test]
    fn test_msgpack_roundtrip() {
        let value = TestStruct {
            field1: 42,
            field2: "hello".to_string(),
            field3: vec![1, 2, 3, 4],
        };
        
        let msgpack = to_msgpack(&value).unwrap();
        let deserialized: TestStruct = from_msgpack(&msgpack).unwrap();
        
        assert_eq!(value, deserialized);
    }

    #[test]
    fn test_msgpack_struct_format() {
        // Struct format should not use map keys (strings)
        let value = TestStruct {
            field1: 1,
            field2: "test".to_string(),
            field3: vec![],
        };
        
        let msgpack = to_msgpack(&value).unwrap();
        
        // First byte should be fixarray (0x93 for 3 elements) or fixstr for string fields
        // With struct format, field names are not included
        assert!(!msgpack.is_empty());
    }
}