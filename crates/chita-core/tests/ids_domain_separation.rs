//! Tests for ObjectId, CommitId, TreeId, BlobId, TagId domain separation
//! REQ-CORE-001, REQ-CORE-002, NFR-CORE-003

use chita_core::ids::{ObjectId, CommitId, TreeId, BlobId, TagId, derive_domain_key};
use pretty_assertions::assert_eq;

#[test]
fn test_object_id_newtype_wraps_blake3_hash() {
    let data = b"test data";
    let hash = blake3::hash(data);
    let object_id = ObjectId::from(hash);
    
    // ObjectId should wrap the 32-byte BLAKE3 hash
    assert_eq!(object_id.as_bytes().len(), 32);
    assert_eq!(object_id.as_bytes(), hash.as_bytes());
}

#[test]
fn test_commit_id_domain_separation() {
    let data = b"commit data";
    let commit_id = CommitId::from_data(data);
    
    // CommitId should use domain tag "chita/commit/v1"
    let key = derive_domain_key(b"chita/commit/v1");
    let expected_hash = blake3::keyed_hash(&key, data);
    assert_eq!(commit_id.as_bytes(), expected_hash.as_bytes());
}

#[test]
fn test_tree_id_domain_separation() {
    let data = b"tree data";
    let tree_id = TreeId::from_data(data);
    
    // TreeId should use domain tag "chita/tree/v1"
    let key = derive_domain_key(b"chita/tree/v1");
    let expected_hash = blake3::keyed_hash(&key, data);
    assert_eq!(tree_id.as_bytes(), expected_hash.as_bytes());
}

#[test]
fn test_blob_id_domain_separation() {
    let data = b"blob data";
    let blob_id = BlobId::from_data(data);
    
    // BlobId should use domain tag "chita/blob/v1"
    let key = derive_domain_key(b"chita/blob/v1");
    let expected_hash = blake3::keyed_hash(&key, data);
    assert_eq!(blob_id.as_bytes(), expected_hash.as_bytes());
}

#[test]
fn test_tag_id_domain_separation() {
    let data = b"tag data";
    let tag_id = TagId::from_data(data);
    
    // TagId should use domain tag "chita/tag/v1"
    let key = derive_domain_key(b"chita/tag/v1");
    let expected_hash = blake3::keyed_hash(&key, data);
    assert_eq!(tag_id.as_bytes(), expected_hash.as_bytes());
}

#[test]
fn test_different_domains_produce_different_ids_for_same_data() {
    let data = b"same data";
    
    let commit_id = CommitId::from_data(data);
    let tree_id = TreeId::from_data(data);
    let blob_id = BlobId::from_data(data);
    let tag_id = TagId::from_data(data);
    
    // All should be different due to domain separation
    assert_ne!(commit_id.as_bytes(), tree_id.as_bytes());
    assert_ne!(commit_id.as_bytes(), blob_id.as_bytes());
    assert_ne!(commit_id.as_bytes(), tag_id.as_bytes());
    assert_ne!(tree_id.as_bytes(), blob_id.as_bytes());
    assert_ne!(tree_id.as_bytes(), tag_id.as_bytes());
    assert_ne!(blob_id.as_bytes(), tag_id.as_bytes());
}

#[test]
fn test_object_id_from_raw_bytes() {
    let bytes = [0x42u8; 32];
    let object_id = ObjectId::from_bytes(bytes);
    assert_eq!(object_id.as_bytes(), &bytes);
}

#[test]
fn test_object_id_hex_encoding() {
    let bytes = [0x42u8; 32];
    let object_id = ObjectId::from_bytes(bytes);
    let hex = object_id.to_hex();
    assert_eq!(hex.len(), 64); // 32 bytes = 64 hex chars
    assert_eq!(ObjectId::from_hex(&hex).unwrap(), object_id);
}

#[test]
fn test_object_id_equality_and_ordering() {
    let id1 = ObjectId::from_bytes([0x01u8; 32]);
    let id2 = ObjectId::from_bytes([0x01u8; 32]);
    let id3 = ObjectId::from_bytes([0x02u8; 32]);
    
    assert_eq!(id1, id2);
    assert_ne!(id1, id3);
    assert!(id1 < id3);
    assert!(id3 > id1);
}

#[test]
fn test_object_id_hash() {
    use std::collections::HashSet;
    
    let id1 = ObjectId::from_bytes([0x01u8; 32]);
    let id2 = ObjectId::from_bytes([0x02u8; 32]);
    
    let mut set = HashSet::new();
    set.insert(id1);
    set.insert(id2);
    
    assert_eq!(set.len(), 2);
    assert!(set.contains(&id1));
    assert!(set.contains(&id2));
}

#[test]
fn test_commit_id_from_object_id() {
    let commit_id = CommitId::from_data(b"test");
    let object_id: ObjectId = commit_id.into();
    
    assert_eq!(object_id.as_bytes(), commit_id.as_bytes());
}

#[test]
fn test_tree_id_from_object_id() {
    let tree_id = TreeId::from_data(b"test");
    let object_id: ObjectId = tree_id.into();
    
    assert_eq!(object_id.as_bytes(), tree_id.as_bytes());
}

#[test]
fn test_blob_id_from_object_id() {
    let blob_id = BlobId::from_data(b"test");
    let object_id: ObjectId = blob_id.into();
    
    assert_eq!(object_id.as_bytes(), blob_id.as_bytes());
}

#[test]
fn test_tag_id_from_object_id() {
    let tag_id = TagId::from_data(b"test");
    let object_id: ObjectId = tag_id.into();
    
    assert_eq!(object_id.as_bytes(), tag_id.as_bytes());
}

#[test]
fn test_object_id_serde_json() {
    let object_id = ObjectId::from_bytes([0x42u8; 32]);
    let json = serde_json::to_string(&object_id).unwrap();
    let deserialized: ObjectId = serde_json::from_str(&json).unwrap();
    assert_eq!(object_id, deserialized);
}

#[test]
fn test_object_id_serde_cbor() {
    let object_id = ObjectId::from_bytes([0x42u8; 32]);
    let cbor = serde_cbor::to_vec(&object_id).unwrap();
    let deserialized: ObjectId = serde_cbor::from_slice(&cbor).unwrap();
    assert_eq!(object_id, deserialized);
}

#[test]
fn test_object_id_serde_msgpack() {
    let object_id = ObjectId::from_bytes([0x42u8; 32]);
    let msgpack = rmp_serde::to_vec(&object_id).unwrap();
    let deserialized: ObjectId = rmp_serde::from_slice(&msgpack).unwrap();
    assert_eq!(object_id, deserialized);
}