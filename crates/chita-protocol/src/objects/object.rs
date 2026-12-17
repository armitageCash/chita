//! Object enum - polymorphic wrapper for Commit, Tree, Blob, Tag.

use crate::error::{Error, Result};
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Object type discriminant for CBOR encoding.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ObjectType {
    /// Commit object (discriminant 0)
    Commit = 0,
    /// Tree object (discriminant 1)
    Tree = 1,
    /// Blob object (discriminant 2)
    Blob = 2,
    /// Tag object (discriminant 3)
    Tag = 3,
}

impl ObjectType {
    /// Get the discriminant value.
    pub fn discriminant(&self) -> u8 {
        *self as u8
    }
}

/// Polymorphic object enum wrapping all Chita object types.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Object {
    /// Commit object
    Commit(crate::objects::Commit),
    /// Tree object
    Tree(crate::objects::Tree),
    /// Blob object
    Blob(crate::objects::Blob),
    /// Tag object
    Tag(crate::objects::Tag),
}

impl Object {
    /// Get the object type.
    pub fn object_type(&self) -> ObjectType {
        match self {
            Object::Commit(_) => ObjectType::Commit,
            Object::Tree(_) => ObjectType::Tree,
            Object::Blob(_) => ObjectType::Blob,
            Object::Tag(_) => ObjectType::Tag,
        }
    }

    /// Get the object ID (computed from content).
    pub fn id(&self) -> ObjectId {
        match self {
            Object::Commit(c) => c.id().into(),
            Object::Tree(t) => t.id().into(),
            Object::Blob(b) => b.id(),
            Object::Tag(t) => t.id().into(),
        }
    }

    /// Get the object as a Commit if it is one.
    pub fn as_commit(&self) -> Option<&crate::objects::Commit> {
        match self {
            Object::Commit(c) => Some(c),
            _ => None,
        }
    }

    /// Get the object as a Tree if it is one.
    pub fn as_tree(&self) -> Option<&crate::objects::Tree> {
        match self {
            Object::Tree(t) => Some(t),
            _ => None,
        }
    }

    /// Get the object as a Blob if it is one.
    pub fn as_blob(&self) -> Option<&crate::objects::Blob> {
        match self {
            Object::Blob(b) => Some(b),
            _ => None,
        }
    }

    /// Get the object as a Tag if it is one.
    pub fn as_tag(&self) -> Option<&crate::objects::Tag> {
        match self {
            Object::Tag(t) => Some(t),
            _ => None,
        }
    }

    /// Try to convert to Commit, consuming self.
    pub fn into_commit(self) -> Result<crate::objects::Commit> {
        match self {
            Object::Commit(c) => Ok(c),
            _ => Err(Error::InvalidObject("Object is not a Commit".to_string())),
        }
    }

    /// Try to convert to Tree, consuming self.
    pub fn into_tree(self) -> Result<crate::objects::Tree> {
        match self {
            Object::Tree(t) => Ok(t),
            _ => Err(Error::InvalidObject("Object is not a Tree".to_string())),
        }
    }

    /// Try to convert to Blob, consuming self.
    pub fn into_blob(self) -> Result<crate::objects::Blob> {
        match self {
            Object::Blob(b) => Ok(b),
            _ => Err(Error::InvalidObject("Object is not a Blob".to_string())),
        }
    }

    /// Try to convert to Tag, consuming self.
    pub fn into_tag(self) -> Result<crate::objects::Tag> {
        match self {
            Object::Tag(t) => Ok(t),
            _ => Err(Error::InvalidObject("Object is not a Tag".to_string())),
        }
    }

    /// Validate the object invariants.
    pub fn validate(&self) -> Result<()> {
        match self {
            Object::Commit(c) => c.validate(),
            Object::Tree(t) => t.validate(),
            Object::Blob(_) => Ok(()),
            Object::Tag(t) => t.validate(),
        }
    }
}

impl fmt::Display for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Object::Commit(c) => write!(f, "{}", c),
            Object::Tree(t) => write!(f, "{}", t),
            Object::Blob(b) => write!(f, "{}", b),
            Object::Tag(t) => write!(f, "{}", t),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::{Commit, Tree, Blob, Tag, TagType};
    use chita_core::crypto::AuthorInfo;
    use chita_core::ids::{BlobId, TreeId};
    use chrono::{TimeZone, Utc};

    fn test_author() -> AuthorInfo {
        AuthorInfo {
            name: "Test".to_string(),
            email: "test@example.com".to_string(),
            timestamp: Utc.with_ymd_and_hms(2024, 1, 15, 10, 30, 0).unwrap(),
            tz_offset: 0,
        }
    }

    #[test]
    fn test_object_type_discriminants() {
        assert_eq!(ObjectType::Commit.discriminant(), 0);
        assert_eq!(ObjectType::Tree.discriminant(), 1);
        assert_eq!(ObjectType::Blob.discriminant(), 2);
        assert_eq!(ObjectType::Tag.discriminant(), 3);
    }

    #[test]
    fn test_object_commit() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![],
            test_author(),
            test_author(),
            "Test".to_string(),
            None,
        );
        let obj = Object::Commit(commit);
        assert_eq!(obj.object_type(), ObjectType::Commit);
        assert!(obj.as_commit().is_some());
        assert!(obj.as_tree().is_none());
    }

    #[test]
    fn test_object_tree() {
        let tree = Tree::new(vec![]);
        let obj = Object::Tree(tree);
        assert_eq!(obj.object_type(), ObjectType::Tree);
        assert!(obj.as_tree().is_some());
    }

    #[test]
    fn test_object_blob() {
        let blob = Blob::new(vec![1, 2, 3]);
        let obj = Object::Blob(blob);
        assert_eq!(obj.object_type(), ObjectType::Blob);
        assert!(obj.as_blob().is_some());
    }

    #[test]
    fn test_object_tag() {
        let tag = Tag::new(
            BlobId::from_data(b"blob").into(),
            TagType::Lightweight,
            test_author(),
            "tag".to_string(),
            None,
        );
        let obj = Object::Tag(tag);
        assert_eq!(obj.object_type(), ObjectType::Tag);
        assert!(obj.as_tag().is_some());
    }

    #[test]
    fn test_object_id() {
        let blob = Blob::new(vec![1, 2, 3]);
        let obj = Object::Blob(blob.clone());
        assert_eq!(obj.id(), blob.id());
    }

    #[test]
    fn test_object_into_commit() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![],
            test_author(),
            test_author(),
            "Test".to_string(),
            None,
        );
        let obj = Object::Commit(commit.clone());
        let extracted = obj.into_commit().unwrap();
        assert_eq!(extracted, commit);
    }

    #[test]
    fn test_object_into_wrong_type_fails() {
        let blob = Blob::new(vec![1, 2, 3]);
        let obj = Object::Blob(blob);
        assert!(obj.into_commit().is_err());
    }
}