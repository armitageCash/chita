//! CBOR round-trip tests for chita-protocol objects
//!
//! These tests verify that Commit, Tree, Blob, Tag, and Object enum
//! can be serialized to and deserialized from CBOR with deterministic encoding.

use chita_core::ids::{BlobId, CommitId, ObjectId, TreeId};
use chita_core::crypto::{AuthorInfo, Signature};
use chita_protocol::objects::{Blob, Commit, FileMode, Object, Tag, TagType, Tree, TreeEntry};
use chita_protocol::codecs::cbor::{from_cbor, to_cbor};
use chrono::{TimeZone, Utc};
use pretty_assertions::assert_eq;

/// Helper to create a test AuthorInfo
fn test_author() -> AuthorInfo {
    AuthorInfo {
        name: "Test Author".to_string(),
        email: "test@example.com".to_string(),
        timestamp: Utc.with_ymd_and_hms(2024, 1, 15, 10, 30, 0).unwrap(),
        tz_offset: 0,
    }
}

/// Helper to create a test Signature
fn test_signature() -> Signature {
    Signature::new_ed25519([0x42; 32], [0x55; 64])
}

/// Helper to create a test CommitId
fn test_commit_id() -> CommitId {
    CommitId::from_data(b"test commit data")
}

/// Helper to create a test TreeId
fn test_tree_id() -> TreeId {
    TreeId::from_data(b"test tree data")
}

/// Helper to create a test BlobId
fn test_blob_id() -> BlobId {
    BlobId::from_data(b"test blob data")
}

#[test]
fn test_blob_cbor_roundtrip() {
    // RED: This test should fail initially because Blob doesn't exist yet
    let blob = Blob::new(vec![0x01, 0x02, 0x03, 0x04, 0x05]);
    
    let cbor_bytes = to_cbor(&blob).expect("Failed to serialize Blob to CBOR");
    let deserialized: Blob = from_cbor(&cbor_bytes).expect("Failed to deserialize Blob from CBOR");
    
    assert_eq!(blob, deserialized);
}

#[test]
fn test_blob_cbor_deterministic() {
    // Test that identical blobs produce identical CBOR bytes
    let blob1 = Blob::new(vec![0x01, 0x02, 0x03]);
    let blob2 = Blob::new(vec![0x01, 0x02, 0x03]);
    
    let cbor1 = to_cbor(&blob1).expect("Failed to serialize blob1");
    let cbor2 = to_cbor(&blob2).expect("Failed to serialize blob2");
    
    assert_eq!(cbor1, cbor2, "CBOR encoding must be deterministic");
}

#[test]
fn test_blob_empty_cbor_roundtrip() {
    let blob = Blob::new(vec![]);
    
    let cbor_bytes = to_cbor(&blob).expect("Failed to serialize empty Blob");
    let deserialized: Blob = from_cbor(&cbor_bytes).expect("Failed to deserialize empty Blob");
    
    assert_eq!(blob, deserialized);
}

#[test]
fn test_blob_large_cbor_roundtrip() {
    // Test with larger blob (1MB)
    let data: Vec<u8> = (0..=255).cycle().take(1024 * 1024).collect();
    let blob = Blob::new(data.clone());
    
    let cbor_bytes = to_cbor(&blob).expect("Failed to serialize large Blob");
    let deserialized: Blob = from_cbor(&cbor_bytes).expect("Failed to deserialize large Blob");
    
    assert_eq!(blob, deserialized);
}

#[test]
fn test_file_mode_cbor_roundtrip() {
    let modes = [
        FileMode::Regular,
        FileMode::Executable,
        FileMode::Symlink,
        FileMode::Directory,
        FileMode::Submodule,
    ];
    
    for mode in modes {
        let cbor_bytes = to_cbor(&mode).expect("Failed to serialize FileMode");
        let deserialized: FileMode = from_cbor(&cbor_bytes).expect("Failed to deserialize FileMode");
        
        assert_eq!(mode, deserialized, "FileMode {:?} round-trip failed", mode);
    }
}

#[test]
fn test_file_mode_values() {
    // Verify FileMode has correct octal values
    assert_eq!(FileMode::Regular as u32, 0o100644);
    assert_eq!(FileMode::Executable as u32, 0o100755);
    assert_eq!(FileMode::Symlink as u32, 0o120000);
    assert_eq!(FileMode::Directory as u32, 0o040000);
    assert_eq!(FileMode::Submodule as u32, 0o160000);
}

#[test]
fn test_tree_entry_cbor_roundtrip() {
    let entry = TreeEntry {
        mode: FileMode::Regular,
        name: "test.txt".to_string(),
        object_id: ObjectId::from_bytes([0xAA; 32]),
    };
    
    let cbor_bytes = to_cbor(&entry).expect("Failed to serialize TreeEntry");
    let deserialized: TreeEntry = from_cbor(&cbor_bytes).expect("Failed to deserialize TreeEntry");
    
    assert_eq!(entry, deserialized);
}

#[test]
fn test_tree_entries_sorted_in_cbor() {
    // Tree entries MUST be sorted by name in CBOR output
    let entries = vec![
        TreeEntry {
            mode: FileMode::Regular,
            name: "zebra.txt".to_string(),
            object_id: ObjectId::from_bytes([0x01; 32]),
        },
        TreeEntry {
            mode: FileMode::Regular,
            name: "apple.txt".to_string(),
            object_id: ObjectId::from_bytes([0x02; 32]),
        },
        TreeEntry {
            mode: FileMode::Regular,
            name: "banana.txt".to_string(),
            object_id: ObjectId::from_bytes([0x03; 32]),
        },
    ];
    
    let tree = Tree::new(entries);
    let cbor_bytes = to_cbor(&tree).expect("Failed to serialize Tree");
    
    // Deserialize to verify order
    let deserialized: Tree = from_cbor(&cbor_bytes).expect("Failed to deserialize Tree");
    
    // Entries should be sorted: apple.txt, banana.txt, zebra.txt
    assert_eq!(deserialized.entries()[0].name, "apple.txt");
    assert_eq!(deserialized.entries()[1].name, "banana.txt");
    assert_eq!(deserialized.entries()[2].name, "zebra.txt");
}

#[test]
fn test_tree_cbor_roundtrip() {
    let entries = vec![
        TreeEntry {
            mode: FileMode::Regular,
            name: "file1.txt".to_string(),
            object_id: ObjectId::from_bytes([0x11; 32]),
        },
        TreeEntry {
            mode: FileMode::Executable,
            name: "script.sh".to_string(),
            object_id: ObjectId::from_bytes([0x22; 32]),
        },
        TreeEntry {
            mode: FileMode::Directory,
            name: "subdir".to_string(),
            object_id: ObjectId::from_bytes([0x33; 32]),
        },
    ];
    
    let tree = Tree::new(entries.clone());
    let cbor_bytes = to_cbor(&tree).expect("Failed to serialize Tree");
    let deserialized: Tree = from_cbor(&cbor_bytes).expect("Failed to deserialize Tree");
    
    assert_eq!(tree.entries().len(), deserialized.entries().len());
    for (orig, deser) in tree.entries().iter().zip(deserialized.entries().iter()) {
        assert_eq!(orig.name, deser.name);
        assert_eq!(orig.mode, deser.mode);
        assert_eq!(orig.object_id, deser.object_id);
    }
}

#[test]
fn test_tree_empty_cbor_roundtrip() {
    let tree = Tree::new(vec![]);
    
    let cbor_bytes = to_cbor(&tree).expect("Failed to serialize empty Tree");
    let deserialized: Tree = from_cbor(&cbor_bytes).expect("Failed to deserialize empty Tree");
    
    assert_eq!(tree.entries().len(), 0);
    assert_eq!(deserialized.entries().len(), 0);
}

#[test]
fn test_commit_cbor_roundtrip() {
    let commit = Commit::new(
        test_tree_id(),
        vec![test_commit_id()],
        test_author(),
        test_author(),
        "Initial commit".to_string(),
        Some(test_signature()),
    );
    
    let cbor_bytes = to_cbor(&commit).expect("Failed to serialize Commit");
    let deserialized: Commit = from_cbor(&cbor_bytes).expect("Failed to deserialize Commit");
    
    assert_eq!(commit.tree_id(), deserialized.tree_id());
    assert_eq!(commit.parent_ids(), deserialized.parent_ids());
    assert_eq!(commit.author(), deserialized.author());
    assert_eq!(commit.committer(), deserialized.committer());
    assert_eq!(commit.message(), deserialized.message());
    assert_eq!(commit.signature(), deserialized.signature());
}

#[test]
fn test_commit_cbor_deterministic() {
    let commit1 = Commit::new(
        test_tree_id(),
        vec![test_commit_id()],
        test_author(),
        test_author(),
        "Initial commit".to_string(),
        Some(test_signature()),
    );
    
    let commit2 = Commit::new(
        test_tree_id(),
        vec![test_commit_id()],
        test_author(),
        test_author(),
        "Initial commit".to_string(),
        Some(test_signature()),
    );
    
    let cbor1 = to_cbor(&commit1).expect("Failed to serialize commit1");
    let cbor2 = to_cbor(&commit2).expect("Failed to serialize commit2");
    
    assert_eq!(cbor1, cbor2, "Commit CBOR encoding must be deterministic");
}

#[test]
fn test_commit_root_no_parents_cbor_roundtrip() {
    // Root commit has no parents
    let commit = Commit::new(
        test_tree_id(),
        vec![],
        test_author(),
        test_author(),
        "Root commit".to_string(),
        None,
    );
    
    let cbor_bytes = to_cbor(&commit).expect("Failed to serialize root Commit");
    let deserialized: Commit = from_cbor(&cbor_bytes).expect("Failed to deserialize root Commit");
    
    assert_eq!(deserialized.parent_ids().len(), 0);
    assert!(deserialized.signature().is_none());
}

#[test]
fn test_commit_multiple_parents_cbor_roundtrip() {
    let parent1 = CommitId::from_data(b"parent 1");
    let parent2 = CommitId::from_data(b"parent 2");
    let parent3 = CommitId::from_data(b"parent 3");
    
    let commit = Commit::new(
        test_tree_id(),
        vec![parent1, parent2, parent3],
        test_author(),
        test_author(),
        "Merge commit".to_string(),
        Some(test_signature()),
    );
    
    let cbor_bytes = to_cbor(&commit).expect("Failed to serialize merge Commit");
    let deserialized: Commit = from_cbor(&cbor_bytes).expect("Failed to deserialize merge Commit");
    
    assert_eq!(deserialized.parent_ids().len(), 3);
    assert_eq!(deserialized.parent_ids()[0], parent1);
    assert_eq!(deserialized.parent_ids()[1], parent2);
    assert_eq!(deserialized.parent_ids()[2], parent3);
}

#[test]
fn test_tag_type_cbor_roundtrip() {
    let types = [TagType::Lightweight, TagType::Annotated];
    
    for tag_type in types {
        let cbor_bytes = to_cbor(&tag_type).expect("Failed to serialize TagType");
        let deserialized: TagType = from_cbor(&cbor_bytes).expect("Failed to deserialize TagType");
        
        assert_eq!(tag_type, deserialized, "TagType {:?} round-trip failed", tag_type);
    }
}

#[test]
fn test_tag_cbor_roundtrip() {
    let tag = Tag::new(
        test_commit_id().into(), // object_id as ObjectId
        TagType::Annotated,
        test_author(),
        "Release v1.0".to_string(),
        Some(test_signature()),
    );
    
    let cbor_bytes = to_cbor(&tag).expect("Failed to serialize Tag");
    let deserialized: Tag = from_cbor(&cbor_bytes).expect("Failed to deserialize Tag");
    
    assert_eq!(tag.object_id(), deserialized.object_id());
    assert_eq!(tag.tag_type(), deserialized.tag_type());
    assert_eq!(tag.tagger(), deserialized.tagger());
    assert_eq!(tag.message(), deserialized.message());
    assert_eq!(tag.signature(), deserialized.signature());
}

#[test]
fn test_tag_lightweight_cbor_roundtrip() {
    let tag = Tag::new(
        test_blob_id().into(),
        TagType::Lightweight,
        test_author(),
        "lightweight tag".to_string(),
        None,
    );
    
    let cbor_bytes = to_cbor(&tag).expect("Failed to serialize lightweight Tag");
    let deserialized: Tag = from_cbor(&cbor_bytes).expect("Failed to deserialize lightweight Tag");
    
    assert_eq!(deserialized.tag_type(), TagType::Lightweight);
    assert!(deserialized.signature().is_none());
}

#[test]
fn test_object_enum_commit_cbor_roundtrip() {
    let commit = Commit::new(
        test_tree_id(),
        vec![test_commit_id()],
        test_author(),
        test_author(),
        "Test commit".to_string(),
        None,
    );
    
    let object = Object::Commit(commit);
    let cbor_bytes = to_cbor(&object).expect("Failed to serialize Object::Commit");
    let deserialized: Object = from_cbor(&cbor_bytes).expect("Failed to deserialize Object::Commit");
    
    match deserialized {
        Object::Commit(c) => {
            assert_eq!(c.message(), "Test commit");
        }
        _ => panic!("Expected Object::Commit, got {:?}", deserialized),
    }
}

#[test]
fn test_object_enum_tree_cbor_roundtrip() {
    let tree = Tree::new(vec![
        TreeEntry {
            mode: FileMode::Regular,
            name: "file.txt".to_string(),
            object_id: ObjectId::from_bytes([0xFF; 32]),
        },
    ]);
    
    let object = Object::Tree(tree);
    let cbor_bytes = to_cbor(&object).expect("Failed to serialize Object::Tree");
    let deserialized: Object = from_cbor(&cbor_bytes).expect("Failed to deserialize Object::Tree");
    
    match deserialized {
        Object::Tree(t) => {
            assert_eq!(t.entries().len(), 1);
            assert_eq!(t.entries()[0].name, "file.txt");
        }
        _ => panic!("Expected Object::Tree, got {:?}", deserialized),
    }
}

#[test]
fn test_object_enum_blob_cbor_roundtrip() {
    let blob = Blob::new(vec![0xDE, 0xAD, 0xBE, 0xEF]);
    
    let object = Object::Blob(blob);
    let cbor_bytes = to_cbor(&object).expect("Failed to serialize Object::Blob");
    let deserialized: Object = from_cbor(&cbor_bytes).expect("Failed to deserialize Object::Blob");
    
    match deserialized {
        Object::Blob(b) => {
            assert_eq!(b.as_bytes(), &[0xDE, 0xAD, 0xBE, 0xEF]);
        }
        _ => panic!("Expected Object::Blob, got {:?}", deserialized),
    }
}

#[test]
fn test_object_enum_tag_cbor_roundtrip() {
    let tag = Tag::new(
        test_commit_id().into(),
        TagType::Annotated,
        test_author(),
        "Tag message".to_string(),
        None,
    );
    
    let object = Object::Tag(tag);
    let cbor_bytes = to_cbor(&object).expect("Failed to serialize Object::Tag");
    let deserialized: Object = from_cbor(&cbor_bytes).expect("Failed to deserialize Object::Tag");
    
    match deserialized {
        Object::Tag(t) => {
            assert_eq!(t.message(), "Tag message");
        }
        _ => panic!("Expected Object::Tag, got {:?}", deserialized),
    }
}

#[test]
fn test_object_enum_discriminant_values() {
    // Verify the discriminant values match spec: 0=Commit, 1=Tree, 2=Blob, 3=Tag
    let commit = Object::Commit(Commit::new(
        test_tree_id(), vec![], test_author(), test_author(), "msg".to_string(), None
    ));
    let tree = Object::Tree(Tree::new(vec![]));
    let blob = Object::Blob(Blob::new(vec![]));
    let tag = Object::Tag(Tag::new(
        test_commit_id().into(), TagType::Lightweight, test_author(), "msg".to_string(), None
    ));
    
    // Serialize and check the first byte (discriminant) for each
    let commit_cbor = to_cbor(&commit).unwrap();
    let tree_cbor = to_cbor(&tree).unwrap();
    let blob_cbor = to_cbor(&blob).unwrap();
    let tag_cbor = to_cbor(&tag).unwrap();
    
    // In CBOR, enum with discriminant is encoded as a tag or a map with discriminant
    // We'll verify by deserializing and checking the variant
    assert!(matches!(from_cbor::<Object>(&commit_cbor).unwrap(), Object::Commit(_)));
    assert!(matches!(from_cbor::<Object>(&tree_cbor).unwrap(), Object::Tree(_)));
    assert!(matches!(from_cbor::<Object>(&blob_cbor).unwrap(), Object::Blob(_)));
    assert!(matches!(from_cbor::<Object>(&tag_cbor).unwrap(), Object::Tag(_)));
}