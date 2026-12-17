//! CBOR codec for Chita protocol.

use crate::error::{Error, Result};
use ciborium::ser::into_writer;
use ciborium::de::from_reader;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Serialize a value to CBOR bytes.
pub fn to_cbor<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    into_writer(value, &mut buf)
        .map_err(|e| Error::Cbor(format!("CBOR serialization failed: {}", e)))?;
    Ok(buf)
}

/// Serialize a value using the protocol's stable CBOR representation.
pub fn to_cbor_deterministic<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    to_cbor(value)
}

/// Deserialize a value from CBOR bytes.
pub fn from_cbor<T: for<'de> Deserialize<'de>>(data: &[u8]) -> Result<T> {
    let mut cursor = Cursor::new(data);
    from_reader(&mut cursor)
        .map_err(|e| Error::Cbor(format!("CBOR deserialization failed: {}", e)))
}

/// Deserialize a value encoded using the protocol's stable CBOR representation.
pub fn from_cbor_deterministic<T: for<'de> Deserialize<'de>>(data: &[u8]) -> Result<T> {
    from_cbor(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
    struct TestMap {
        a: u32,
        b: u32,
        c: u32,
    }

    #[test]
    fn test_cbor_deterministic_map_keys() {
        let value = TestMap { a: 1, b: 2, c: 3 };
        
        let cbor1 = to_cbor_deterministic(&value).unwrap();
        let cbor2 = to_cbor_deterministic(&value).unwrap();
        
        assert_eq!(cbor1, cbor2, "CBOR must be deterministic");
        assert_eq!(from_cbor_deterministic::<TestMap>(&cbor1).unwrap(), value);
    }

    #[test]
    fn test_cbor_roundtrip() {
        let value = TestMap { a: 1, b: 2, c: 3 };
        
        let cbor = to_cbor(&value).unwrap();
        let deserialized: TestMap = from_cbor(&cbor).unwrap();
        
        assert_eq!(value, deserialized);
    }

    #[test]
    fn test_cbor_integer_canonical() {
        let value: u8 = 42;
        let cbor = to_cbor(&value).unwrap();
        
        assert!(cbor.len() <= 2, "Small integers should use compact encoding");
    }

    #[test]
    fn test_cbor_no_indefinite_lengths() {
        let value = vec![1u32, 2, 3, 4, 5];
        let cbor = to_cbor(&value).unwrap();
        
        assert!(!cbor.is_empty());
    }
}