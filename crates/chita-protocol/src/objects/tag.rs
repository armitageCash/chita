//! Tag object - annotated or lightweight tag.

use crate::error::{Error, Result};
use chita_core::crypto::{AuthorInfo, Signature};
use chita_core::ids::{ObjectId, TagId};
use serde::{Deserialize, Serialize};
use std::fmt;
use hex;

/// A tag references an object with optional annotation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    object_id: ObjectId,
    tag_type: crate::objects::TagType,
    tagger: AuthorInfo,
    message: String,
    signature: Option<Signature>,
}

impl Tag {
    /// Create a new tag.
    pub fn new(
        object_id: ObjectId,
        tag_type: crate::objects::TagType,
        tagger: AuthorInfo,
        message: String,
        signature: Option<Signature>,
    ) -> Self {
        Self {
            object_id,
            tag_type,
            tagger,
            message,
            signature,
        }
    }

    /// Get the tagged object ID.
    pub fn object_id(&self) -> ObjectId {
        self.object_id
    }

    /// Get the tag type.
    pub fn tag_type(&self) -> crate::objects::TagType {
        self.tag_type
    }

    /// Get the tagger info.
    pub fn tagger(&self) -> &AuthorInfo {
        &self.tagger
    }

    /// Get the tag message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Get the signature if present.
    pub fn signature(&self) -> Option<&Signature> {
        self.signature.as_ref()
    }

    /// Check if this is an annotated tag.
    pub fn is_annotated(&self) -> bool {
        matches!(self.tag_type, crate::objects::TagType::Annotated)
    }

    /// Check if this is a lightweight tag.
    pub fn is_lightweight(&self) -> bool {
        matches!(self.tag_type, crate::objects::TagType::Lightweight)
    }

    /// Compute the TagId for this tag's content.
    pub fn id(&self) -> TagId {
        use blake3;
        use chita_core::ids::{derive_domain_key, TAG_DOMAIN, ObjectId};
        
        let mut data = Vec::new();
        data.extend_from_slice(self.object_id.as_bytes());
        data.push(self.tag_type as u8);
        data.extend_from_slice(self.tagger.name.as_bytes());
        data.push(0);
        data.extend_from_slice(self.tagger.email.as_bytes());
        data.push(0);
        data.extend_from_slice(&self.tagger.timestamp.timestamp().to_le_bytes());
        data.extend_from_slice(&self.tagger.tz_offset.to_le_bytes());
        data.extend_from_slice(self.message.as_bytes());
        data.push(0);
        if let Some(sig) = &self.signature {
            data.push(1);
            data.extend_from_slice(&(sig.algorithm as u8).to_le_bytes());
            data.extend_from_slice(&sig.public_key);
            data.extend_from_slice(&sig.signature);
        } else {
            data.push(0);
        }
        
        let key = derive_domain_key(TAG_DOMAIN);
        let hash = blake3::keyed_hash(&key, &data);
        ObjectId::from(hash).into()
    }

    /// Validate tag invariants.
    pub fn validate(&self) -> Result<()> {
        if self.message.trim().is_empty() {
            return Err(Error::InvalidObject("Tag message cannot be empty".to_string()));
        }
        
        // Annotated tags should have a tagger
        if self.is_annotated() && self.tagger.name.is_empty() {
            return Err(Error::InvalidObject("Annotated tag must have a tagger".to_string()));
        }
        
        Ok(())
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Tag {}", self.id())?;
        writeln!(f, "Object: {}", self.object_id)?;
        writeln!(f, "Type: {}", self.tag_type)?;
        writeln!(f, "Tagger: {} <{}> {}", self.tagger.name, self.tagger.email, self.tagger.timestamp)?;
        writeln!(f)?;
        writeln!(f, "    {}", self.message.replace('\n', "\n    "))?;
        if let Some(sig) = &self.signature {
            writeln!(f, "Signature: {} ({})", sig.algorithm, hex::encode(&sig.signature[..8.min(sig.signature.len())]))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::crypto::{AuthorInfo, Signature};
    use chita_core::ids::BlobId;
    use chrono::{TimeZone, Utc};

    fn test_author() -> AuthorInfo {
        AuthorInfo {
            name: "Test Tagger".to_string(),
            email: "tagger@example.com".to_string(),
            timestamp: Utc.with_ymd_and_hms(2024, 1, 15, 10, 30, 0).unwrap(),
            tz_offset: 0,
        }
    }

    fn test_signature() -> Signature {
        Signature::new_ed25519([0x42; 32], [0x55; 64])
    }

    #[test]
    fn test_tag_annotated() {
        let tag = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Annotated,
            test_author(),
            "Release v1.0".to_string(),
            Some(test_signature()),
        );
        assert!(tag.is_annotated());
        assert!(!tag.is_lightweight());
        assert!(tag.signature().is_some());
    }

    #[test]
    fn test_tag_lightweight() {
        let tag = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Lightweight,
            test_author(),
            "lightweight".to_string(),
            None,
        );
        assert!(!tag.is_annotated());
        assert!(tag.is_lightweight());
        assert!(tag.signature().is_none());
    }

    #[test]
    fn test_tag_id_deterministic() {
        let tag1 = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Annotated,
            test_author(),
            "Test tag".to_string(),
            Some(test_signature()),
        );
        let tag2 = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Annotated,
            test_author(),
            "Test tag".to_string(),
            Some(test_signature()),
        );
        assert_eq!(tag1.id(), tag2.id());
    }

    #[test]
    fn test_tag_validate_annotated_with_tagger() {
        let tag = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Annotated,
            test_author(),
            "Test tag".to_string(),
            None,
        );
        assert!(tag.validate().is_ok());
    }

    #[test]
    fn test_tag_validate_empty_message_fails() {
        let tag = Tag::new(
            BlobId::from_data(b"blob").into(),
            crate::objects::TagType::Annotated,
            test_author(),
            "   ".to_string(),
            None,
        );
        assert!(tag.validate().is_err());
    }
}