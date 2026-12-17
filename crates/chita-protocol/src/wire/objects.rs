//! Objects message - transfer of objects.

use crate::error::{Error, Result};
use crate::objects::Object;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Objects message - batch of objects being transferred.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objects {
    /// Objects being transferred
    pub objects: Vec<Object>,
}

impl Objects {
    /// Create a new Objects message.
    pub fn new(objects: Vec<Object>) -> Self {
        Self { objects }
    }

    /// Validate the Objects message.
    pub fn validate(&self) -> Result<()> {
        if self.objects.is_empty() {
            return Err(Error::InvalidMessage("Objects must contain at least one object".to_string()));
        }
        for obj in &self.objects {
            obj.validate()?;
        }
        Ok(())
    }
}

impl fmt::Display for Objects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Objects({} items)", self.objects.len())
    }
}