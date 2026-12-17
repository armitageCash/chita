//! Unit tests for identity module.

use chita_identity::identity::{generate_identity, Identity};
use chita_identity::keypair::PrivateKey;
use pretty_assertions::assert_eq;

#[test]
fn test_generate_identity() {
    let identity = generate_identity("alice").expect("Failed to generate identity");
    
    assert_eq!(identity.name(), "alice");
    assert!(identity.peer_id().as_did_key().starts_with("did:key:z"));
    assert!(identity.created_at() <= chrono::Utc::now());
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
    
    std::thread::sleep(std::time::Duration::from_millis(10));
    identity.touch();
    
    assert!(identity.last_used() > original_last_used);
}

#[test]
fn test_identity_serialization() {
    let identity = generate_identity("dave").expect("Failed to generate identity");
    
    let json = serde_json::to_string(&identity).expect("Failed to serialize");
    let restored: Identity = serde_json::from_str(&json).expect("Failed to deserialize");
    
    assert_eq!(identity, restored);
}

#[test]
fn test_identity_unique_ids() {
    let id1 = generate_identity("eve").expect("Failed to generate identity");
    let id2 = generate_identity("eve").expect("Failed to generate identity");
    
    assert_ne!(id1.id, id2.id);
}

#[test]
fn test_identity_from_private_key() {
    let private_key = PrivateKey::generate();
    let identity = Identity::new("test-identity", &private_key);
    
    assert_eq!(identity.name(), "test-identity");
    assert_eq!(identity.peer_id(), &private_key.public_key().to_did());
    assert_eq!(identity.public_key().to_bytes(), private_key.public_key().to_bytes());
    assert!(identity.last_used().is_some());
}