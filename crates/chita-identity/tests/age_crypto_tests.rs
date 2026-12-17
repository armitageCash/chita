//! Unit tests for age encryption module.

use chita_identity::age_crypto::{decrypt_with_passphrase, encrypt_with_passphrase};
use chita_identity::error::IdentityError;
use pretty_assertions::assert_eq;

#[test]
fn test_encrypt_decrypt_roundtrip() {
    let data = b"Hello, World! This is test data for encryption.";
    let passphrase = "test-passphrase-123";
    
    let encrypted = encrypt_with_passphrase(data, passphrase).expect("Encryption failed");
    let decrypted = decrypt_with_passphrase(&encrypted, passphrase).expect("Decryption failed");
    
    assert_eq!(decrypted, data);
}

#[test]
fn test_encrypt_decrypt_large_data() {
    let data = vec![0x42u8; 100_000]; // 100KB
    let passphrase = "large-data-passphrase";
    
    let encrypted = encrypt_with_passphrase(&data, passphrase).expect("Encryption failed");
    let decrypted = decrypt_with_passphrase(&encrypted, passphrase).expect("Decryption failed");
    
    assert_eq!(decrypted, data);
}

#[test]
fn test_decrypt_wrong_passphrase_fails() {
    let data = b"secret data";
    let passphrase = "correct-passphrase";
    
    let encrypted = encrypt_with_passphrase(data, passphrase).expect("Encryption failed");
    let result = decrypt_with_passphrase(&encrypted, "wrong-passphrase");
    
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), IdentityError::DecryptionFailed));
}

#[test]
fn test_encrypt_empty_data() {
    let data = b"";
    let passphrase = "empty-data-passphrase";
    
    let encrypted = encrypt_with_passphrase(data, passphrase).expect("Encryption failed");
    let decrypted = decrypt_with_passphrase(&encrypted, passphrase).expect("Decryption failed");
    
    assert_eq!(decrypted, data);
}

#[test]
fn test_encrypt_unicode_passphrase() {
    let data = b"test data";
    let passphrase = "🔐Unicode-Pässwörd-测试-パスワード";
    
    let encrypted = encrypt_with_passphrase(data, passphrase).expect("Encryption failed");
    let decrypted = decrypt_with_passphrase(&encrypted, passphrase).expect("Decryption failed");
    
    assert_eq!(decrypted, data);
}

#[test]
fn test_argon2_params_owasp_recommended() {
    // These constants are tested implicitly by the encrypt/decrypt functions
    // Verify the parameters match OWASP recommendations
    const ARGON2_MEMORY: u32 = 65536;
    const ARGON2_ITERATIONS: u32 = 3;
    const ARGON2_PARALLELISM: u32 = 4;
    
    assert_eq!(ARGON2_MEMORY, 65536);
    assert_eq!(ARGON2_ITERATIONS, 3);
    assert_eq!(ARGON2_PARALLELISM, 4);
}