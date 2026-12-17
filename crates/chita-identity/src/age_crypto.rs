//! Age encryption/decryption for keystore files.

use crate::error::{IdentityError, IdentityResult};
use age::{Decryptor, Encryptor};
use age::secrecy::SecretString;
use argon2::password_hash::{rand_core::OsRng, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use std::io::{Read, Write};
use zeroize::Zeroizing;

/// Argon2id parameters (OWASP recommended: m=65536, t=3, p=4)
const ARGON2_MEMORY: u32 = 65536;
const ARGON2_ITERATIONS: u32 = 3;
const ARGON2_PARALLELISM: u32 = 4;

/// Encrypt data with a passphrase using age (X25519 + ChaCha20Poly1305) 
/// and Argon2id key derivation.
pub fn encrypt_with_passphrase(data: &[u8], passphrase: &str) -> IdentityResult<Vec<u8>> {
    let salt = SaltString::generate(&mut OsRng);
    let age_passphrase = derive_age_passphrase(passphrase, &salt)?;
    let encryptor = Encryptor::with_user_passphrase(age_passphrase);
    let mut encrypted = Vec::new();
    {
        let mut writer = encryptor.wrap_output(&mut encrypted)
            .map_err(|e| IdentityError::io("memory", e))?;
        writer.write_all(data).map_err(|e| IdentityError::io("memory", e))?;
        writer.finish().map_err(|e| IdentityError::io("memory", e))?;
    }
    
    let mut result = Vec::new();
    result.extend_from_slice(salt.as_str().as_bytes());
    result.push(b'\n');
    result.extend_from_slice(&encrypted);
    
    Ok(result)
}

fn derive_age_passphrase(passphrase: &str, salt: &SaltString) -> IdentityResult<SecretString> {
    let params = Params::new(
        ARGON2_MEMORY,
        ARGON2_ITERATIONS,
        ARGON2_PARALLELISM,
        None,
    )
    .map_err(IdentityError::Argon2)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut derived = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(
            passphrase.as_bytes(),
            salt.as_str().as_bytes(),
            &mut derived[..],
        )
        .map_err(IdentityError::Argon2)?;
    Ok(SecretString::new(hex::encode(&derived[..]).into()))
}

/// Decrypt data with a passphrase using age and Argon2id.
pub fn decrypt_with_passphrase(encrypted_data: &[u8], passphrase: &str) -> IdentityResult<Vec<u8>> {
    let newline_pos = encrypted_data.iter().position(|&b| b == b'\n')
        .ok_or(IdentityError::DecryptionFailed)?;
    let salt_str = std::str::from_utf8(&encrypted_data[..newline_pos])
        .map_err(|_| IdentityError::DecryptionFailed)?;
    let salt = SaltString::from_b64(salt_str)
        .map_err(|_| IdentityError::DecryptionFailed)?;
    let encrypted = &encrypted_data[newline_pos + 1..];
    let age_passphrase = derive_age_passphrase(passphrase, &salt)?;
    let decryptor = Decryptor::new(encrypted).map_err(|_| IdentityError::DecryptionFailed)?;
    let identity = age::scrypt::Identity::new(age_passphrase);
    let mut decrypted = Vec::new();
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| IdentityError::DecryptionFailed)?;
    reader.read_to_end(&mut decrypted)
        .map_err(|e| IdentityError::io("memory", e))?;
    
    Ok(decrypted)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // Verify the parameters match OWASP recommendations
        assert_eq!(ARGON2_MEMORY, 65536);   // 64 MiB
        assert_eq!(ARGON2_ITERATIONS, 3);    // 3 iterations
        assert_eq!(ARGON2_PARALLELISM, 4);   // 4 threads
    }
}