//! Request payload types.

use crate::error::{Error, Result};
use crate::objects::Object;
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Request payload variants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum RequestPayload {
    /// Fetch objects from peer
    FetchObjects {
        /// Objects we want
        want: Vec<ObjectId>,
        /// Objects we already have
        have: Vec<ObjectId>,
    },
    /// Push objects to peer
    PushObjects {
        /// Objects to push
        objects: Vec<Object>,
    },
    /// Subscribe to reference updates
    SubscribeRefs {
        /// Reference patterns to subscribe to
        patterns: Vec<String>,
    },
    /// Unsubscribe from reference updates
    UnsubscribeRefs {
        /// Reference patterns to unsubscribe from
        patterns: Vec<String>,
    },
}

impl RequestPayload {
    /// Validate the request payload.
    pub fn validate(&self) -> Result<()> {
        match self {
            RequestPayload::FetchObjects { want, have: _ } => {
                if want.is_empty() {
                    return Err(Error::InvalidMessage("FetchObjects must have at least one wanted object".to_string()));
                }
            }
            RequestPayload::PushObjects { objects } => {
                if objects.is_empty() {
                    return Err(Error::InvalidMessage("PushObjects must have at least one object".to_string()));
                }
                for obj in objects {
                    obj.validate()?;
                }
            }
            RequestPayload::SubscribeRefs { patterns } => {
                if patterns.is_empty() {
                    return Err(Error::InvalidMessage("SubscribeRefs must have at least one pattern".to_string()));
                }
            }
            RequestPayload::UnsubscribeRefs { patterns } => {
                if patterns.is_empty() {
                    return Err(Error::InvalidMessage("UnsubscribeRefs must have at least one pattern".to_string()));
                }
            }
        }
        Ok(())
    }
}

impl fmt::Display for RequestPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RequestPayload::FetchObjects { want, have } => {
                write!(f, "FetchObjects(want={}, have={})", want.len(), have.len())
            }
            RequestPayload::PushObjects { objects } => {
                write!(f, "PushObjects({} objects)", objects.len())
            }
            RequestPayload::SubscribeRefs { patterns } => {
                write!(f, "SubscribeRefs({:?})", patterns)
            }
            RequestPayload::UnsubscribeRefs { patterns } => {
                write!(f, "UnsubscribeRefs({:?})", patterns)
            }
        }
    }
}