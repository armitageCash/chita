//! Commit object - a snapshot in the history.

use crate::error::{Error, Result};
use chita_core::crypto::{AuthorInfo, Signature};
use chita_core::ids::{CommitId, TreeId};
use hex;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A commit represents a snapshot in the repository history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    tree_id: TreeId,
    parent_ids: Vec<CommitId>,
    author: AuthorInfo,
    committer: AuthorInfo,
    message: String,
    signature: Option<Signature>,
}

impl Commit {
    /// Create a new commit.
    pub fn new(
        tree_id: TreeId,
        parent_ids: Vec<CommitId>,
        author: AuthorInfo,
        committer: AuthorInfo,
        message: String,
        signature: Option<Signature>,
    ) -> Self {
        Self {
            tree_id,
            parent_ids,
            author,
            committer,
            message,
            signature,
        }
    }

    /// Get the tree ID.
    pub fn tree_id(&self) -> TreeId {
        self.tree_id
    }

    /// Get the parent commit IDs.
    pub fn parent_ids(&self) -> &[CommitId] {
        &self.parent_ids
    }

    /// Get the author info.
    pub fn author(&self) -> &AuthorInfo {
        &self.author
    }

    /// Get the committer info.
    pub fn committer(&self) -> &AuthorInfo {
        &self.committer
    }

    /// Get the commit message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Get the signature if present.
    pub fn signature(&self) -> Option<&Signature> {
        self.signature.as_ref()
    }

    pub fn signing_data(&self) -> Result<Vec<u8>> {
        let unsigned = Self::new(
            self.tree_id,
            self.parent_ids.clone(),
            self.author.clone(),
            self.committer.clone(),
            self.message.clone(),
            None,
        );
        crate::to_cbor(&unsigned).map_err(|error| Error::InvalidObject(error.to_string()))
    }

    /// Check if this is a root commit (no parents).
    pub fn is_root(&self) -> bool {
        self.parent_ids.is_empty()
    }

    /// Compute the CommitId for this commit's content.
    pub fn id(&self) -> CommitId {
        use chita_core::ids::{hash_with_domain, ObjectId, COMMIT_DOMAIN};

        let encoded =
            crate::to_cbor(self).expect("serializing a commit to an in-memory buffer must succeed");
        ObjectId::from_bytes(hash_with_domain(COMMIT_DOMAIN, &encoded)).into()
    }

    /// Validate commit invariants.
    pub fn validate(&self) -> Result<()> {
        // Root commit must have no parents
        if self.is_root() && !self.parent_ids.is_empty() {
            return Err(Error::InvalidObject(
                "Root commit must have no parents".to_string(),
            ));
        }

        // Non-root commit must have at least one parent
        if !self.is_root() && self.parent_ids.is_empty() {
            return Err(Error::InvalidObject(
                "Non-root commit must have at least one parent".to_string(),
            ));
        }

        // Message should not be empty
        if self.message.trim().is_empty() {
            return Err(Error::InvalidObject(
                "Commit message cannot be empty".to_string(),
            ));
        }

        Ok(())
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Commit {}", self.id())?;
        writeln!(f, "Tree: {}", self.tree_id)?;
        for parent in &self.parent_ids {
            writeln!(f, "Parent: {}", parent)?;
        }
        writeln!(
            f,
            "Author: {} <{}> {}",
            self.author.name, self.author.email, self.author.timestamp
        )?;
        writeln!(
            f,
            "Committer: {} <{}> {}",
            self.committer.name, self.committer.email, self.committer.timestamp
        )?;
        writeln!(f)?;
        writeln!(f, "    {}", self.message.replace('\n', "\n    "))?;
        if let Some(sig) = &self.signature {
            writeln!(
                f,
                "Signature: {} ({})",
                sig.algorithm,
                hex::encode(&sig.signature[..8.min(sig.signature.len())])
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::crypto::{AuthorInfo, Signature};
    use chita_core::ids::{CommitId, TreeId};
    use chrono::{TimeZone, Utc};

    fn test_author() -> AuthorInfo {
        AuthorInfo {
            name: "Test Author".to_string(),
            email: "test@example.com".to_string(),
            timestamp: Utc.with_ymd_and_hms(2024, 1, 15, 10, 30, 0).unwrap(),
            tz_offset: 0,
        }
    }

    fn test_signature() -> Signature {
        Signature::new_ed25519([0x42; 32], [0x55; 64])
    }

    #[test]
    fn test_commit_new() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![],
            test_author(),
            test_author(),
            "Initial commit".to_string(),
            None,
        );
        assert!(commit.is_root());
        assert_eq!(commit.parent_ids().len(), 0);
    }

    #[test]
    fn test_commit_with_parents() {
        let parent = CommitId::from_data(b"parent");
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![parent],
            test_author(),
            test_author(),
            "Child commit".to_string(),
            None,
        );
        assert!(!commit.is_root());
        assert_eq!(commit.parent_ids().len(), 1);
    }

    #[test]
    fn test_commit_id_deterministic() {
        let commit1 = Commit::new(
            TreeId::from_data(b"tree"),
            vec![CommitId::from_data(b"parent")],
            test_author(),
            test_author(),
            "Test commit".to_string(),
            Some(test_signature()),
        );
        let commit2 = Commit::new(
            TreeId::from_data(b"tree"),
            vec![CommitId::from_data(b"parent")],
            test_author(),
            test_author(),
            "Test commit".to_string(),
            Some(test_signature()),
        );
        assert_eq!(commit1.id(), commit2.id());
    }

    #[test]
    fn test_commit_validate_root_no_parents() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![],
            test_author(),
            test_author(),
            "Root commit".to_string(),
            None,
        );
        assert!(commit.validate().is_ok());
    }

    #[test]
    fn test_commit_validate_non_root_has_parents() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![CommitId::from_data(b"parent")],
            test_author(),
            test_author(),
            "Child commit".to_string(),
            None,
        );
        assert!(commit.validate().is_ok());
    }

    #[test]
    fn test_commit_validate_non_root_with_parents_passes() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![CommitId::from_data(b"parent")],
            test_author(),
            test_author(),
            "Non-root commit with parent".to_string(),
            None,
        );
        // Non-root commit with parents should be valid
        assert!(commit.validate().is_ok());
    }

    #[test]
    fn test_commit_validate_empty_message_fails() {
        let commit = Commit::new(
            TreeId::from_data(b"tree"),
            vec![],
            test_author(),
            test_author(),
            "   ".to_string(),
            None,
        );
        assert!(commit.validate().is_err());
    }
}
