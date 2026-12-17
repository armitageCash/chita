//! Response payload types.

use crate::error::{Error, Result};
use crate::objects::Object;
use chita_core::ids::ObjectId;
use chita_core::refs::RefName;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Response payload variants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ResponsePayload {
    /// Objects returned in response
    Objects {
        /// Objects in response
        objects: Vec<Object>,
    },
    /// Acknowledgment
    Ack {
        /// Whether the request succeeded
        success: bool,
        /// Optional message
        message: String,
    },
    /// Reference update notification
    RefUpdate {
        /// Reference name
        ref_name: RefName,
        /// Old object ID (if any)
        old_oid: Option<ObjectId>,
        /// New object ID
        new_oid: ObjectId,
    },
    /// Error response
    Error {
        /// Error code
        code: u32,
        /// Error message
        message: String,
    },
}

impl ResponsePayload {
    /// Validate the response payload.
    pub fn validate(&self) -> Result<()> {
        match self {
            ResponsePayload::Objects { objects } => {
                for obj in objects {
                    obj.validate()?;
                }
            }
            ResponsePayload::Ack { success, message } => {
                if !success && message.is_empty() {
                    return Err(Error::InvalidMessage("Failed ack must have a message".to_string()));
                }
            }
            ResponsePayload::RefUpdate { ref_name: _, old_oid, new_oid } => {
                if let Some(old) = old_oid {
                    if *old == *new_oid {
                        return Err(Error::InvalidMessage("RefUpdate old_oid and new_oid must differ".to_string()));
                    }
                }
            }
            ResponsePayload::Error { code: _, message } => {
                if message.is_empty() {
                    return Err(Error::InvalidMessage("Error must have a message".to_string()));
                }
            }
        }
        Ok(())
    }
}

impl fmt::Display for ResponsePayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResponsePayload::Objects { objects } => {
                write!(f, "Objects({} items)", objects.len())
            }
            ResponsePayload::Ack { success, message } => {
                write!(f, "Ack(success={}, msg={})", success, message)
            }
            ResponsePayload::RefUpdate { ref_name, old_oid, new_oid } => {
                write!(f, "RefUpdate({}, {} -> {})", ref_name, 
                    old_oid.map(|o| o.to_string()).unwrap_or_else(|| "none".to_string()),
                    new_oid)
            }
            ResponsePayload::Error { code, message } => {
                write!(f, "Error(code={}, msg={})", code, message)
            }
        }
    }
}