//! Unit tests for keypair module.

use chita_identity::keypair::{generate_keypair, PrivateKey, PublicKey, Signature, verify};
use chita_identity::error::IdentityError;
use pretty_assertions::assert_eq;

#[test]
fn test_generate_keypair() {
    let (private, public) = generate_keypair();
    let _ = private.to_bytes();
    let _ = public.to_bytes();
}

#[test]
fn test_private_key_zeroize_on_drop() {
    fn assert_zeroize_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    assert_zeroize_on_drop::<PrivateKey>();
}

#[test]
fn test_private_key_public_key_derivation() {
    let private = PrivateKey::generate();
    let public = private.public_key();
    assert_eq!(private.public_key().to_bytes(), public.to_bytes());
}

#[test]
fn test_sign_verify_roundtrip() {
    let (private, public) = generate_keypair();
    let data = b"hello world";
    
    let signature = private.sign(data);
    assert_eq!(signature.algorithm(), chita_core::crypto::SignatureAlgorithm::Ed25519);
    
    assert!(public.verify(data, &signature));
    assert!(verify(data, &signature, &public));
}

#[test]
fn test_verify_fails_with_wrong_data() {
    let (private, public) = generate_keypair();
    let signature = private.sign(b"correct data");
    
    assert!(!public.verify(b"wrong data", &signature));
    assert!(!verify(b"wrong data", &signature, &public));
}

#[test]
fn test_verify_fails_with_wrong_key() {
    let (private_a, _) = generate_keypair();
    let (_, public_b) = generate_keypair();
    
    let signature = private_a.sign(b"test data");
    
    assert!(!public_b.verify(b"test data", &signature));
    assert!(!verify(b"test data", &signature, &public_b));
}

#[test]
fn test_pem_export_import_roundtrip() {
    let private = PrivateKey::generate();
    let original_public = private.public_key();
    
    let pem = private.to_pem().expect("Failed to export PEM");
    assert!(pem.contains("BEGIN PRIVATE KEY"));
    assert!(pem.contains("END PRIVATE KEY"));
    
    let imported = PrivateKey::from_pem(&pem).expect("Failed to import PEM");
    let imported_public = imported.public_key();
    
    let data = b"test data for PEM roundtrip";
    let sig1 = private.sign(data);
    let sig2 = imported.sign(data);
    
    assert_eq!(sig1.signature_bytes(), sig2.signature_bytes());
    assert_eq!(original_public.to_bytes(), imported_public.to_bytes());
    assert_eq!(original_public.to_did(), imported_public.to_did());
}

#[test]
fn test_pem_import_invalid_tag() {
    let invalid_pem = "-----BEGIN PUBLIC KEY-----\ninvalid\n-----END PUBLIC KEY-----";
    let result = PrivateKey::from_pem(invalid_pem);
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), IdentityError::InvalidPem { .. }));
}

#[test]
fn test_pem_import_invalid_base64() {
    let invalid_pem = "-----BEGIN PRIVATE KEY-----\n!!!invalid!!!\n-----END PRIVATE KEY-----";
    let result = PrivateKey::from_pem(invalid_pem);
    assert!(result.is_err());
}

#[test]
fn test_signature_algorithm() {
    let (private, _) = generate_keypair();
    let signature = private.sign(b"test");
    assert_eq!(signature.algorithm(), chita_core::crypto::SignatureAlgorithm::Ed25519);
}

#[test]
fn test_signature_to_from_core() {
    let (private, public) = generate_keypair();
    let data = b"test data";
    let signature = private.sign(data);
    
    let core_sig = signature.to_core();
    let restored = Signature::from_core(&core_sig).expect("Failed to convert from core");
    
    assert_eq!(signature, restored);
    assert!(public.verify(data, &restored));
}

#[test]
fn test_public_key_from_bytes() {
    let (_, public) = generate_keypair();
    let bytes = public.to_bytes();
    let restored = PublicKey::from_bytes(bytes).expect("Failed to create from bytes");
    assert_eq!(public, restored);
}

#[test]
fn test_public_key_from_bytes_invalid() {
    let result = PublicKey::from_bytes([0u8; 32]);
    assert!(result.is_err());
}

#[test]
fn test_did_derivation() {
    let (_, public) = generate_keypair();
    let did = public.to_did();
    let did_str = did.as_did_key();
    
    assert!(did_str.starts_with("did:key:z"));
    
    let extracted = did.verifying_key().expect("Failed to extract verifying key");
    assert_eq!(*extracted.as_bytes(), public.to_bytes());
}

#[test]
fn test_private_key_clone() {
    let private = PrivateKey::generate();
    let cloned = private.clone();
    
    let data = b"clone test";
    assert_eq!(private.sign(data).signature_bytes(), cloned.sign(data).signature_bytes());
}