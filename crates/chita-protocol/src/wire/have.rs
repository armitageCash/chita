//! Have message - list of objects the sender has.

use crate::error::{Error, Result};
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Have message - list of object IDs the sender has available.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Have {
    /// Object IDs available
    pub object_ids: Vec<ObjectId>,
}

impl Have {
    /// Create a new Have message.
    pub fn new(object_ids: Vec<ObjectId>) -> Self {
        Self { object_ids }
    }

    /// Validate the Have message.
    pub fn validate(&self) -> Result<()> {
        if self.object_ids.is_empty() {
            return Err(Error::InvalidMessage("Have must have at least one object ID".to_string()));
        }
        Ok(())
    }
}

impl fmt::Display for Have {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Have({} objects)", self.object_ids.len())
    }
}