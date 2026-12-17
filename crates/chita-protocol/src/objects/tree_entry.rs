//! Tree entry - a single entry in a tree (file or directory).

use crate::error::{Error, Result};
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A single entry in a Tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeEntry {
    /// File mode (permissions/type)
    pub mode: crate::objects::FileMode,
    /// Entry name (UTF-8, no path separators, no "..")
    pub name: String,
    /// Object ID this entry points to
    pub object_id: ObjectId,
}

impl TreeEntry {
    /// Create a new tree entry.
    pub fn new(mode: crate::objects::FileMode, name: String, object_id: ObjectId) -> Result<Self> {
        Self::validate_name(&name)?;
        Ok(Self { mode, name, object_id })
    }

    /// Validate a tree entry name.
    pub fn validate_name(name: &str) -> Result<()> {
        if name.is_empty() {
            return Err(Error::InvalidObject("Tree entry name cannot be empty".to_string()));
        }
        if name.contains('/') {
            return Err(Error::InvalidObject("Tree entry name cannot contain path separator '/'".to_string()));
        }
        if name.contains("..") {
            return Err(Error::InvalidObject("Tree entry name cannot contain '..'".to_string()));
        }
        if name.chars().any(|c| c.is_control()) {
            return Err(Error::InvalidObject("Tree entry name cannot contain control characters".to_string()));
        }
        Ok(())
    }
}

impl fmt::Display for TreeEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.mode, self.name, self.object_id)
    }
}