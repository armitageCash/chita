//! Object ID computation with domain separation.

use chita_core::ids::ObjectId;
use chita_core::traits::ObjectKind;

/// Domain separation tags for different object types
const COMMIT_DOMAIN: &str = "chita/commit/v1";
const TREE_DOMAIN: &str = "chita/tree/v1";
const BLOB_DOMAIN: &str = "chita/blob/v1";
const TAG_DOMAIN: &str = "chita/tag/v1";

/// Compute ObjectId using keyed BLAKE3 with domain separation.
pub fn compute_object_id(kind: ObjectKind, data: &[u8]) -> ObjectId {
    let domain = match kind {
        ObjectKind::Commit => COMMIT_DOMAIN,
        ObjectKind::Tree => TREE_DOMAIN,
        ObjectKind::Blob => BLOB_DOMAIN,
        ObjectKind::Tag => TAG_DOMAIN,
    };
    ObjectId::from_bytes(chita_core::ids::hash_with_domain(domain.as_bytes(), data))
}

/// Encode a loose object: "kind size\0" + data
pub fn encode_loose_object(kind: ObjectKind, data: &[u8]) -> Vec<u8> {
    let kind_str = kind.as_str();
    let header = format!("{} {}\0", kind_str, data.len());
    let mut result = Vec::with_capacity(header.len() + data.len());
    result.extend_from_slice(header.as_bytes());
    result.extend_from_slice(data);
    result
}

/// Decode a loose object: parse "kind size\0" header, return (kind, content)
pub fn decode_loose_object(data: &[u8]) -> Result<(ObjectKind, Vec<u8>), LooseObjectError> {
    // Find the null terminator
    let null_pos = data.iter().position(|&b| b == 0).ok_or(LooseObjectError::MissingNullTerminator)?;
    
    // Parse header
    let header = std::str::from_utf8(&data[..null_pos]).map_err(|_| LooseObjectError::InvalidUtf8)?;
    let parts: Vec<&str> = header.split(' ').collect();
    if parts.len() != 2 {
        return Err(LooseObjectError::InvalidHeaderFormat);
    }
    
    let kind = match parts[0] {
        "commit" => ObjectKind::Commit,
        "tree" => ObjectKind::Tree,
        "blob" => ObjectKind::Blob,
        "tag" => ObjectKind::Tag,
        _ => return Err(LooseObjectError::UnknownKind(parts[0].to_string())),
    };
    
    let size: usize = parts[1].parse().map_err(|_| LooseObjectError::InvalidSize)?;
    
    // Verify we have enough data
    let content_start = null_pos + 1;
    if data.len() < content_start + size {
        return Err(LooseObjectError::TruncatedData {
            expected: size,
            actual: data.len() - content_start,
        });
    }
    
    let content = data[content_start..content_start + size].to_vec();
    Ok((kind, content))
}

#[derive(Debug, thiserror::Error)]
pub enum LooseObjectError {
    #[error("missing null terminator in loose object header")]
    MissingNullTerminator,
    #[error("invalid UTF-8 in loose object header")]
    InvalidUtf8,
    #[error("invalid header format: expected 'kind size'")]
    InvalidHeaderFormat,
    #[error("unknown object kind: {0}")]
    UnknownKind(String),
    #[error("invalid size in header")]
    InvalidSize,
    #[error("truncated data: expected {expected} bytes, got {actual}")]
    TruncatedData { expected: usize, actual: usize },
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::traits::ObjectKind;

    #[test]
    fn test_compute_object_id_blob() {
        let data = b"hello world";
        let id = compute_object_id(ObjectKind::Blob, data);
        
        // Verify it's a valid ObjectId (32 bytes)
        assert_eq!(id.as_bytes().len(), 32);
        assert_eq!(id, chita_core::ids::BlobId::from_data(data).into());
    }

    #[test]
    fn test_compute_object_id_domain_separation() {
        let data = b"identical content";
        
        let commit_id = compute_object_id(ObjectKind::Commit, data);
        let blob_id = compute_object_id(ObjectKind::Blob, data);
        let tree_id = compute_object_id(ObjectKind::Tree, data);
        let tag_id = compute_object_id(ObjectKind::Tag, data);
        
        // All should be different due to domain separation
        assert_ne!(commit_id, blob_id, "Commit and Blob IDs should differ for same data");
        assert_ne!(commit_id, tree_id, "Commit and Tree IDs should differ for same data");
        assert_ne!(commit_id, tag_id, "Commit and Tag IDs should differ for same data");
        assert_ne!(blob_id, tree_id, "Blob and Tree IDs should differ for same data");
        assert_ne!(blob_id, tag_id, "Blob and Tag IDs should differ for same data");
        assert_ne!(tree_id, tag_id, "Tree and Tag IDs should differ for same data");
    }

    #[test]
    fn test_compute_object_id_consistency() {
        let data = b"test content";
        
        let id1 = compute_object_id(ObjectKind::Blob, data);
        let id2 = compute_object_id(ObjectKind::Blob, data);
        
        assert_eq!(id1, id2, "Same data and kind should produce same ObjectId");
    }

    #[test]
    fn test_compute_object_id_different_data() {
        let id1 = compute_object_id(ObjectKind::Blob, b"data 1");
        let id2 = compute_object_id(ObjectKind::Blob, b"data 2");
        
        assert_ne!(id1, id2, "Different data should produce different ObjectIds");
    }

    #[test]
    fn test_encode_loose_object() {
        let data = b"hello world";
        let encoded = encode_loose_object(ObjectKind::Blob, data);
        
        // Should start with "blob 11\0"
        assert!(encoded.starts_with(b"blob 11\0"));
        assert_eq!(&encoded[8..], data);
    }

    #[test]
    fn test_decode_loose_object() {
        let data = b"hello world";
        let encoded = encode_loose_object(ObjectKind::Blob, data);
        
        let (kind, content) = decode_loose_object(&encoded).unwrap();
        
        assert_eq!(kind, ObjectKind::Blob);
        assert_eq!(content, data);
    }

    #[test]
    fn test_decode_loose_object_all_kinds() {
        let test_data = b"test content";
        
        for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
            let encoded = encode_loose_object(kind, test_data);
            let (decoded_kind, content) = decode_loose_object(&encoded).unwrap();
            
            assert_eq!(decoded_kind, kind);
            assert_eq!(content, test_data);
        }
    }

    #[test]
    fn test_decode_loose_object_missing_null_terminator() {
        let invalid = b"blob 11 hello world"; // missing \0
        let result = decode_loose_object(invalid);
        
        assert!(matches!(result, Err(LooseObjectError::MissingNullTerminator)));
    }

    #[test]
    fn test_decode_loose_object_invalid_size() {
        let invalid = b"blob notanumber\0hello";
        let result = decode_loose_object(invalid);
        
        assert!(matches!(result, Err(LooseObjectError::InvalidSize)));
    }

    #[test]
    fn test_decode_loose_object_unknown_kind() {
        let invalid = b"unknown 5\0hello";
        let result = decode_loose_object(invalid);
        
        assert!(matches!(result, Err(LooseObjectError::UnknownKind(_))));
    }

    #[test]
    fn test_decode_loose_object_truncated() {
        let data = b"hello world";
        let mut encoded = encode_loose_object(ObjectKind::Blob, data);
        encoded.truncate(encoded.len() - 3); // Remove some data
        
        let result = decode_loose_object(&encoded);
        
        assert!(matches!(result, Err(LooseObjectError::TruncatedData { .. })));
    }
}