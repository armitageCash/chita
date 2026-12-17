//! Identity management: combines keypair with metadata.

use crate::error::IdentityResult;
use crate::keypair::{PrivateKey, PublicKey};
use chita_core::crypto::PeerId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

/// An identity with metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Unique identifier for this identity.
    pub id: Uuid,
    /// Human-readable name.
    pub name: String,
    /// Peer ID in DID:key format.
    pub peer_id: PeerId,
    /// Public key.
    pub public_key: PublicKey,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last used timestamp.
    pub last_used: Option<DateTime<Utc>>,
}

impl Identity {
    /// Create a new identity from a private key.
    pub fn new(name: impl Into<String>, private_key: &PrivateKey) -> Self {
        let public_key = private_key.public_key();
        let peer_id = public_key.to_did();
        let now = Utc::now();
        
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            peer_id,
            public_key,
            created_at: now,
            last_used: Some(now),
        }
    }

    /// Get the identity name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Get the peer ID.
    pub fn peer_id(&self) -> &PeerId {
        &self.peer_id
    }

    /// Get the public key.
    pub fn public_key(&self) -> &PublicKey {
        &self.public_key
    }

    /// Get the creation time.
    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// Get the last used time.
    pub fn last_used(&self) -> Option<DateTime<Utc>> {
        self.last_used
    }

    /// Update the last used timestamp.
    pub fn touch(&mut self) {
        self.last_used = Some(Utc::now());
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.peer_id.as_did_key())
    }
}

/// Generate a new identity with the given name.
pub fn generate_identity(name: &str) -> IdentityResult<Identity> {
    let private_key = PrivateKey::generate();
    Ok(Identity::new(name, &private_key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_generate_identity() {
        let identity = generate_identity("alice").expect("Failed to generate identity");
        
        assert_eq!(identity.name(), "alice");
        assert!(identity.peer_id().as_did_key().starts_with("did:key:z"));
        assert!(identity.created_at() <= Utc::now());
        assert!(identity.last_used().is_some());
    }

    #[test]
    fn test_identity_display() {
        let identity = generate_identity("bob").expect("Failed to generate identity");
        let display = format!("{}", identity);
        assert!(display.contains("bob"));
        assert!(display.contains("did:key:z"));
    }

    #[test]
    fn test_identity_touch() {
        let mut identity = generate_identity("carol").expect("Failed to generate identity");
        let original_last_used = identity.last_used();
        
        // Small delay to ensure timestamp changes
        std::thread::sleep(std::time::Duration::from_millis(10));
        identity.touch();
        
        assert!(identity.last_used() > original_last_used);
    }

    #[test]
    fn test_identity_serialization() {
        let identity = generate_identity("dave").expect("Failed to generate identity");
        
        // Serialize to JSON
        let json = serde_json::to_string(&identity).expect("Failed to serialize");
        
        // Deserialize back
        let restored: Identity = serde_json::from_str(&json).expect("Failed to deserialize");
        
        assert_eq!(identity, restored);
    }

    #[test]
    fn test_identity_unique_ids() {
        let id1 = generate_identity("eve").expect("Failed to generate identity");
        let id2 = generate_identity("eve").expect("Failed to generate identity");
        
        // Same name but different UUIDs
        assert_ne!(id1.id, id2.id);
    }
}