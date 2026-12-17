//! Hello message - protocol handshake.

use crate::error::{Error, Result};
use chita_core::crypto::PeerId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Hello message for protocol handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Protocol version
    pub version: u32,
    /// Peer identifier
    pub peer_id: PeerId,
    /// Supported capabilities
    pub capabilities: Vec<String>,
}

impl Hello {
    /// Create a new Hello message.
    pub fn new(version: u32, peer_id: PeerId, capabilities: Vec<String>) -> Self {
        Self {
            version,
            peer_id,
            capabilities,
        }
    }

    /// Create a Hello with current protocol version.
    pub fn v1(peer_id: PeerId, capabilities: Vec<String>) -> Self {
        Self::new(crate::codecs::PROTOCOL_VERSION, peer_id, capabilities)
    }

    /// Validate the Hello message.
    pub fn validate(&self) -> Result<()> {
        if self.version != crate::codecs::PROTOCOL_VERSION {
            return Err(Error::ProtocolVersionMismatch {
                expected: crate::codecs::PROTOCOL_VERSION,
                actual: self.version,
            });
        }
        if self.capabilities.is_empty() {
            return Err(Error::InvalidMessage("Hello must have at least one capability".to_string()));
        }
        Ok(())
    }
}

impl fmt::Display for Hello {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Hello(v{}, peer={}, caps={:?})", self.version, self.peer_id, self.capabilities)
    }
}