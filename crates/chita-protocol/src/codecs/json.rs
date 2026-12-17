//! JSON codec for Chita protocol.
//!
//! Uses hex encoding for ObjectId fields in human-readable formats.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json;
use serde::ser::Serializer;
use serde::de::Deserializer;
use hex;

/// Serialize a value to JSON bytes.
pub fn to_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(value)
        .map_err(|e| Error::Json(format!("JSON serialization failed: {}", e)))?;
    Ok(json)
}

/// Deserialize a value from JSON bytes.
pub fn from_json<T: for<'de> Deserialize<'de>>(data: &[u8]) -> Result<T> {
    serde_json::from_slice(data)
        .map_err(|e| Error::Json(format!("JSON deserialization failed: {}", e)))
}

/// Serialize a value to pretty JSON string.
pub fn to_json_pretty<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string_pretty(value)
        .map_err(|e| Error::Json(format!("JSON pretty serialization failed: {}", e)))
}

/// Deserialize a value from JSON string.
pub fn from_json_str<T: for<'de> Deserialize<'de>>(data: &str) -> Result<T> {
    serde_json::from_str(data)
        .map_err(|e| Error::Json(format!("JSON deserialization failed: {}", e)))
}

/// Serialize ObjectId as hex string.
pub fn serialize_object_id_hex<S>(
    bytes: &[u8; 32],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&hex::encode(bytes))
}

/// Deserialize ObjectId from hex string.
pub fn deserialize_object_id_hex<'de, D>(
    deserializer: D,
) -> std::result::Result<[u8; 32], D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    let bytes = hex::decode(&s).map_err(serde::de::Error::custom)?;
    if bytes.len() != 32 {
        return Err(serde::de::Error::custom("ObjectId must be 32 bytes"));
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

/// Serialize Vec<ObjectId> as array of hex strings.
pub fn serialize_object_id_vec_hex<S>(
    ids: &[[u8; 32]],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let hex_strings: Vec<String> = ids.iter().map(|b| hex::encode(b)).collect();
    serializer.collect_seq(hex_strings)
}

/// Deserialize Vec<ObjectId> from array of hex strings.
pub fn deserialize_object_id_vec_hex<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<[u8; 32]>, D::Error>
where
    D: Deserializer<'de>,
{
    let hex_strings: Vec<String> = Vec::deserialize(deserializer)?;
    let mut result = Vec::with_capacity(hex_strings.len());
    for s in hex_strings {
        let bytes = hex::decode(&s).map_err(serde::de::Error::custom)?;
        if bytes.len() != 32 {
            return Err(serde::de::Error::custom("ObjectId must be 32 bytes"));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        result.push(arr);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
    struct TestStruct {
        id: u64,
        name: String,
        data: Vec<u8>,
    }

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct ObjectIdWrapper {
        #[serde(
            serialize_with = "serialize_object_id_hex",
            deserialize_with = "deserialize_object_id_hex"
        )]
        id: [u8; 32],
    }

    #[test]
    fn test_json_roundtrip() {
        let value = TestStruct {
            id: 42,
            name: "test".to_string(),
            data: vec![1, 2, 3],
        };
        
        let json = to_json(&value).unwrap();
        let deserialized: TestStruct = from_json(&json).unwrap();
        
        assert_eq!(value, deserialized);
    }

    #[test]
    fn test_json_pretty() {
        let value = TestStruct {
            id: 1,
            name: "pretty".to_string(),
            data: vec![],
        };
        
        let pretty = to_json_pretty(&value).unwrap();
        assert!(pretty.contains('\n'));
        assert!(pretty.contains("  "));
        
        let deserialized: TestStruct = from_json_str(&pretty).unwrap();
        assert_eq!(value, deserialized);
    }

    #[test]
    fn test_object_id_helpers_use_hex_and_round_trip() {
        let value = ObjectIdWrapper { id: [0xab; 32] };

        let json = to_json(&value).unwrap();

        assert_eq!(
            String::from_utf8(json.clone()).unwrap(),
            format!("{{\"id\":\"{}\"}}", "ab".repeat(32))
        );
        assert_eq!(from_json::<ObjectIdWrapper>(&json).unwrap(), value);
    }

    #[test]
    fn test_object_id_helper_rejects_wrong_length() {
        let result = from_json::<ObjectIdWrapper>(br#"{"id":"ab"}"#);

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("32 bytes"));
    }
}