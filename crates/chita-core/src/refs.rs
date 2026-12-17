//! Reference naming for Chita.
//!
//! This module provides validated branch names and reference names.

use crate::error::{ChitaError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A validated branch name.
///
/// Rules:
/// - Must be valid UTF-8
/// - No control characters
/// - No leading or trailing whitespace
/// - No ".." sequences
/// - Cannot be empty
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BranchName(String);

impl BranchName {
    /// Create a new BranchName, validating the input.
    pub fn new(name: impl Into<String>) -> Result<Self> {
        let name = name.into();
        Self::validate(&name)?;
        Ok(Self(name))
    }

    /// Get the branch name as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Validate a branch name.
    fn validate(name: &str) -> Result<()> {
        if name.is_empty() {
            return Err(ChitaError::invalid_ref("Branch name cannot be empty"));
        }

        // Check for control characters
        if name.chars().any(|c| c.is_control()) {
            return Err(ChitaError::invalid_ref("Branch name cannot contain control characters"));
        }

        // Check for leading/trailing whitespace
        if name != name.trim() {
            return Err(ChitaError::invalid_ref("Branch name cannot have leading or trailing whitespace"));
        }

        // Check for ".." sequences
        if name.contains("..") {
            return Err(ChitaError::invalid_ref("Branch name cannot contain '..' sequences"));
        }

        // Check for ASCII control characters more explicitly
        if name.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(ChitaError::invalid_ref("Branch name cannot contain control characters"));
        }

        Ok(())
    }
}

impl fmt::Display for BranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for BranchName {
    type Err = ChitaError;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

impl AsRef<str> for BranchName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A validated reference name.
///
/// Rules:
/// - Must start with "refs/"
/// - Must be valid UTF-8
/// - No control characters
/// - No leading or trailing whitespace
/// - No ".." sequences
/// - Must follow refs/(heads|tags|remotes)/... pattern
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RefName(String);

impl RefName {
    /// Create a new RefName, validating the input.
    pub fn new(name: impl Into<String>) -> Result<Self> {
        let name = name.into();
        Self::validate(&name)?;
        Ok(Self(name))
    }

    /// Create a RefName for a branch (refs/heads/...).
    pub fn branch(branch: &BranchName) -> Self {
        Self(format!("refs/heads/{}", branch.as_str()))
    }

    /// Create a RefName for a tag (refs/tags/...).
    pub fn tag(tag: &str) -> Result<Self> {
        // Validate tag name (similar to branch but without "refs/" prefix)
        if tag.is_empty() {
            return Err(ChitaError::invalid_ref("Tag name cannot be empty"));
        }
        if tag.chars().any(|c| c.is_control()) {
            return Err(ChitaError::invalid_ref("Tag name cannot contain control characters"));
        }
        if tag != tag.trim() {
            return Err(ChitaError::invalid_ref("Tag name cannot have leading or trailing whitespace"));
        }
        if tag.contains("..") {
            return Err(ChitaError::invalid_ref("Tag name cannot contain '..' sequences"));
        }
        Ok(Self(format!("refs/tags/{}", tag)))
    }

    /// Create a RefName for a remote (refs/remotes/...).
    pub fn remote(remote: &str, branch: &BranchName) -> Result<Self> {
        if remote.is_empty() {
            return Err(ChitaError::invalid_ref("Remote name cannot be empty"));
        }
        if remote.chars().any(|c| c.is_control()) {
            return Err(ChitaError::invalid_ref("Remote name cannot contain control characters"));
        }
        if remote != remote.trim() {
            return Err(ChitaError::invalid_ref("Remote name cannot have leading or trailing whitespace"));
        }
        if remote.contains("..") {
            return Err(ChitaError::invalid_ref("Remote name cannot contain '..' sequences"));
        }
        Ok(Self(format!("refs/remotes/{}/{}", remote, branch.as_str())))
    }

    /// Get the reference name as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Get the short name (without "refs/" prefix).
    pub fn short_name(&self) -> &str {
        self.0.strip_prefix("refs/").unwrap_or(&self.0)
    }

    /// Check if this is a branch reference (refs/heads/...).
    pub fn is_branch(&self) -> bool {
        self.0.starts_with("refs/heads/")
    }

    /// Check if this is a tag reference (refs/tags/...).
    pub fn is_tag(&self) -> bool {
        self.0.starts_with("refs/tags/")
    }

    /// Check if this is a remote reference (refs/remotes/...).
    pub fn is_remote(&self) -> bool {
        self.0.starts_with("refs/remotes/")
    }

    /// Get the branch name if this is a branch reference.
    pub fn branch_name(&self) -> Option<BranchName> {
        self.0.strip_prefix("refs/heads/").and_then(|s| BranchName::new(s).ok())
    }

    /// Get the tag name if this is a tag reference.
    pub fn tag_name(&self) -> Option<&str> {
        self.0.strip_prefix("refs/tags/")
    }

    /// Validate a reference name.
    fn validate(name: &str) -> Result<()> {
        if name.is_empty() {
            return Err(ChitaError::invalid_ref("Reference name cannot be empty"));
        }

        // Must start with "refs/"
        if !name.starts_with("refs/") {
            return Err(ChitaError::invalid_ref("Reference name must start with 'refs/'"));
        }

        // Check for control characters
        if name.chars().any(|c| c.is_control()) {
            return Err(ChitaError::invalid_ref("Reference name cannot contain control characters"));
        }

        // Check for leading/trailing whitespace
        if name != name.trim() {
            return Err(ChitaError::invalid_ref("Reference name cannot have leading or trailing whitespace"));
        }

        // Check for ".." sequences
        if name.contains("..") {
            return Err(ChitaError::invalid_ref("Reference name cannot contain '..' sequences"));
        }

        // Check for valid ref structure
        let after_refs = &name[5..]; // Skip "refs/"
        if after_refs.is_empty() {
            return Err(ChitaError::invalid_ref("Reference name must have a category after 'refs/'"));
        }

        let parts: Vec<&str> = after_refs.split('/').collect();
        if parts.len() < 2 {
            return Err(ChitaError::invalid_ref("Reference name must have at least category and name"));
        }

        // Validate category
        match parts[0] {
            "heads" | "tags" | "remotes" => {}
            _ => return Err(ChitaError::invalid_ref("Invalid reference category")),
        }

        // For remotes, need at least remote/branch
        if parts[0] == "remotes" && parts.len() < 3 {
            return Err(ChitaError::invalid_ref("Remote reference must have remote and branch name"));
        }

        Ok(())
    }
}

impl fmt::Display for RefName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for RefName {
    type Err = ChitaError;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

impl AsRef<str> for RefName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<BranchName> for RefName {
    fn from(branch: BranchName) -> Self {
        Self::branch(&branch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_branch_name_valid() {
        assert!(BranchName::new("main").is_ok());
        assert!(BranchName::new("feature/new").is_ok());
        assert!(BranchName::new("bugfix/issue-123").is_ok());
        assert!(BranchName::new("release_v1.0").is_ok());
    }

    #[test]
    fn test_branch_name_invalid() {
        assert!(BranchName::new("").is_err());
        assert!(BranchName::new(" refs/heads/main").is_err()); // leading space
        assert!(BranchName::new("main ").is_err()); // trailing space
        assert!(BranchName::new("feature..name").is_err()); // .. sequence
        assert!(BranchName::new("feature\nname").is_err()); // control char
        assert!(BranchName::new("feature\tname").is_err()); // control char
        assert!(BranchName::new("feature/..name").is_err()); // .. sequence
    }

    #[test]
    fn test_ref_name_valid() {
        assert!(RefName::new("refs/heads/main").is_ok());
        assert!(RefName::new("refs/heads/feature/new").is_ok());
        assert!(RefName::new("refs/tags/v1.0.0").is_ok());
        assert!(RefName::new("refs/remotes/origin/main").is_ok());
    }

    #[test]
    fn test_ref_name_invalid() {
        assert!(RefName::new("").is_err());
        assert!(RefName::new("main").is_err()); // missing refs/
        assert!(RefName::new("refs/heads/main ").is_err()); // trailing space
        assert!(RefName::new(" refs/heads/main").is_err()); // leading space
        assert!(RefName::new("refs/heads/feature..name").is_err()); // .. sequence
        assert!(RefName::new("refs/invalid/main").is_err()); // invalid category
        assert!(RefName::new("refs/remotes/origin").is_err()); // missing branch
    }

    #[test]
    fn test_ref_name_branch() {
        let branch = BranchName::new("main").unwrap();
        let ref_name = RefName::branch(&branch);
        assert_eq!(ref_name.as_str(), "refs/heads/main");
        assert!(ref_name.is_branch());
        assert!(!ref_name.is_tag());
        assert!(!ref_name.is_remote());
        assert_eq!(ref_name.branch_name().unwrap(), branch);
    }

    #[test]
    fn test_ref_name_tag() {
        let ref_name = RefName::tag("v1.0.0").unwrap();
        assert_eq!(ref_name.as_str(), "refs/tags/v1.0.0");
        assert!(ref_name.is_tag());
        assert_eq!(ref_name.tag_name(), Some("v1.0.0"));
    }

    #[test]
    fn test_ref_name_remote() {
        let branch = BranchName::new("main").unwrap();
        let ref_name = RefName::remote("origin", &branch).unwrap();
        assert_eq!(ref_name.as_str(), "refs/remotes/origin/main");
        assert!(ref_name.is_remote());
    }

    #[test]
    fn test_ref_name_short_name() {
        let ref_name = RefName::new("refs/heads/main").unwrap();
        assert_eq!(ref_name.short_name(), "heads/main");
    }

    #[test]
    fn test_branch_name_from_str() {
        let branch: BranchName = "main".parse().unwrap();
        assert_eq!(branch.as_str(), "main");
    }

    #[test]
    fn test_ref_name_from_str() {
        let ref_name: RefName = "refs/heads/main".parse().unwrap();
        assert_eq!(ref_name.as_str(), "refs/heads/main");
    }
}