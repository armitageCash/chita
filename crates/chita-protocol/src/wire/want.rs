//! Want message - request for objects.

use crate::error::{Error, Result};
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Want message - list of object IDs the sender wants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Want {
    /// Object IDs being requested
    pub object_ids: Vec<ObjectId>,
}

impl Want {
    /// Create a new Want message.
    pub fn new(object_ids: Vec<ObjectId>) -> Self {
        Self { object_ids }
    }

    /// Validate the Want message.
    pub fn validate(&self) -> Result<()> {
        if self.object_ids.is_empty() {
            return Err(Error::InvalidMessage("Want must have at least one object ID".to_string()));
        }
        Ok(())
    }
}

impl fmt::Display for Want {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Want({} objects)", self.object_ids.len())
    }
}