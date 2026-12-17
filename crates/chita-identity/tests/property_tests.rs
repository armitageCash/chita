//! Property-based tests for chita-identity.

use chita_identity::keypair::{generate_keypair, sign, verify, PrivateKey, PublicKey};
use chita_identity::age_crypto::{decrypt_with_passphrase, encrypt_with_passphrase};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    #[test]
    fn test_sign_verify_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let (private, public) = generate_keypair();
        let signature = sign(&data, &private);
        let result = verify(&data, &signature, &public);
        prop_assert!(result);
    }

    #[test]
    fn test_sign_verify_different_keys(data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let (private_a, _public_a) = generate_keypair();
        let (_, public_b) = generate_keypair();
        
        let signature = sign(&data, &private_a);
        let result = verify(&data, &signature, &public_b);
        prop_assert!(!result);
    }

    #[test]
    fn test_sign_verify_wrong_data(
        data1 in proptest::collection::vec(any::<u8>(), 0..1024),
        data2 in proptest::collection::vec(any::<u8>(), 0..1024),
    ) {
        prop_assume!(data1 != data2);
        
        let (private, public) = generate_keypair();
        let signature = sign(&data1, &private);
        let result = verify(&data2, &signature, &public);
        prop_assert!(!result);
    }

    #[test]
    fn test_private_key_clone_produces_same_signatures(
        data in proptest::collection::vec(any::<u8>(), 0..1024),
    ) {
        let private = PrivateKey::generate();
        let cloned = private.clone();
        
        let sig1 = sign(&data, &private);
        let sig2 = sign(&data, &cloned);
        
        prop_assert_eq!(sig1.signature_bytes(), sig2.signature_bytes());
    }

    #[test]
    fn test_pem_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let private = PrivateKey::generate();
        let pem = private.to_pem().unwrap();
        let imported = PrivateKey::from_pem(&pem).unwrap();
        
        let sig1 = sign(&data, &private);
        let sig2 = sign(&data, &imported);
        
        prop_assert_eq!(sig1.signature_bytes(), sig2.signature_bytes());
    }

    #[test]
    fn test_age_encryption_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let passphrase = "property-test-passphrase";
        let encrypted = encrypt_with_passphrase(&data, passphrase).unwrap();
        let decrypted = decrypt_with_passphrase(&encrypted, passphrase).unwrap();
        
        prop_assert_eq!(decrypted, data);
    }

    #[test]
    fn test_age_wrong_passphrase_fails(data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let passphrase = "correct-passphrase";
        let wrong_passphrase = "wrong-passphrase";
        
        let encrypted = encrypt_with_passphrase(&data, passphrase).unwrap();
        let result = decrypt_with_passphrase(&encrypted, wrong_passphrase);
        
        prop_assert!(result.is_err());
    }

    #[test]
    fn test_did_derivation_consistency(_case in 0u8..1) {
        let (_, public) = generate_keypair();
        let did1 = public.to_did();
        let did2 = public.to_did();
        
        prop_assert_eq!(did1, did2);
    }

    #[test]
    fn test_public_key_from_bytes_roundtrip(_case in 0u8..1) {
        let (_, public) = generate_keypair();
        let bytes = public.to_bytes();
        let restored = PublicKey::from_bytes(bytes).unwrap();
        
        prop_assert_eq!(public, restored);
    }
}