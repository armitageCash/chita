//! Keypair generation, signing, and verification for Ed25519 identities.

use crate::error::{IdentityError, IdentityResult};
use ed25519_dalek::{Signature as Ed25519Signature, SigningKey, VerifyingKey, Signer};
use pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde::de::Error as DeError;
use serde::ser::Serializer;
use serde::Deserializer;
use std::fmt;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
use chita_core::crypto::{PeerId, SignatureAlgorithm, Signature as CoreSignature};

/// Private key with zeroize-on-drop semantics.
pub struct PrivateKey {
    inner: SigningKey,
}

impl ZeroizeOnDrop for PrivateKey {}

impl PrivateKey {
    /// Generate a new Ed25519 private key using cryptographically secure randomness.
    pub fn generate() -> Self {
        let mut csprng = OsRng;
        let mut secret_bytes = [0u8; 32];
        csprng.fill_bytes(&mut secret_bytes);
        let signing_key = SigningKey::from_bytes(&secret_bytes);
        secret_bytes.zeroize();
        Self { inner: signing_key }
    }

    /// Get the corresponding public key.
    pub fn public_key(&self) -> PublicKey {
        PublicKey {
            inner: self.inner.verifying_key(),
        }
    }

    /// Sign data with this private key.
    pub fn sign(&self, data: &[u8]) -> Signature {
        let sig: Ed25519Signature = self.inner.sign(data);
        Signature::new_ed25519(
            *self.inner.verifying_key().as_bytes(),
            sig.to_bytes(),
        )
    }

    /// Export private key to PKCS#8 PEM format.
    pub fn to_pem(&self) -> IdentityResult<String> {
        let pkcs8_bytes = self.inner.to_pkcs8_der()
            .map_err(|e| IdentityError::other(format!("Failed to encode PKCS#8: {}", e)))?;
        let pem = pem::encode(&pem::Pem {
            tag: "PRIVATE KEY".to_string(),
            contents: pkcs8_bytes.as_bytes().to_vec(),
        });
        Ok(pem)
    }

    /// Import private key from PKCS#8 PEM format.
    pub fn from_pem(pem_str: &str) -> IdentityResult<Self> {
        let pem_obj = pem::parse(pem_str)
            .map_err(|e| IdentityError::invalid_pem(0, 0, format!("Failed to parse PEM: {}", e)))?;
        
        if pem_obj.tag != "PRIVATE KEY" {
            return Err(IdentityError::invalid_pem(0, 0, "Expected PRIVATE KEY PEM tag"));
        }

        let signing_key = SigningKey::from_pkcs8_der(&pem_obj.contents)
            .map_err(|e| IdentityError::invalid_pem(0, 0, format!("Invalid PKCS#8: {}", e)))?;
        
        Ok(Self { inner: signing_key })
    }

    /// Get the raw signing key bytes (for advanced use cases).
    /// WARNING: This exposes key material. Use with extreme caution.
    pub fn to_bytes(&self) -> [u8; 32] {
        self.inner.to_bytes()
    }
}

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrivateKey")
            .field("inner", &"<zeroized>")
            .finish()
    }
}

impl Clone for PrivateKey {
    fn clone(&self) -> Self {
        let secret_bytes = Zeroizing::new(self.inner.to_bytes());
        Self {
            inner: SigningKey::from_bytes(&secret_bytes),
        }
    }
}

/// Public key for Ed25519 verification and DID:key derivation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKey {
    #[serde(with = "verifying_key_serde")]
    inner: VerifyingKey,
}

mod verifying_key_serde {
    use super::*;

    pub fn serialize<S>(key: &VerifyingKey, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(key.as_bytes())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> std::result::Result<VerifyingKey, D::Error>
    where
        D: Deserializer<'de>,
    {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|_| D::Error::custom("Ed25519 public key must be 32 bytes"))?;
        let key = VerifyingKey::from_bytes(&bytes).map_err(D::Error::custom)?;
        if key.is_weak() {
            return Err(D::Error::custom("Ed25519 public key must not be weak"));
        }
        Ok(key)
    }
}

impl PublicKey {
    /// Create a PublicKey from raw 32 bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> IdentityResult<Self> {
        let verifying_key = VerifyingKey::from_bytes(&bytes)
            .map_err(|_| IdentityError::other("Invalid public key bytes"))?;
        if verifying_key.is_weak() {
            return Err(IdentityError::other("Invalid weak public key bytes"));
        }
        Ok(Self { inner: verifying_key })
    }

    /// Get the raw public key bytes (32 bytes).
    pub fn to_bytes(&self) -> [u8; 32] {
        *self.inner.as_bytes()
    }

    /// Derive DID:key (PeerId) from this public key.
    pub fn to_did(&self) -> PeerId {
        PeerId::from_verifying_key(&self.inner)
    }

    /// Verify a signature against data.
    pub fn verify(&self, data: &[u8], signature: &Signature) -> bool {
        signature.public_key == self.to_bytes() && signature.verify(data).unwrap_or(false)
    }
}

/// Signature with algorithm, public key, and signature bytes.
/// Compatible with chita-core::crypto::Signature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    algorithm: SignatureAlgorithm,
    public_key: [u8; 32],
    #[serde(with = "signature_bytes_serde")]
    signature: [u8; 64],
}

mod signature_bytes_serde {
    use super::*;

    pub fn serialize<S>(bytes: &[u8; 64], serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(bytes)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> std::result::Result<[u8; 64], D::Error>
    where
        D: Deserializer<'de>,
    {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        bytes
            .try_into()
            .map_err(|_| D::Error::custom("Ed25519 signature must be 64 bytes"))
    }
}

impl Signature {
    /// Create a new Ed25519 signature.
    pub fn new_ed25519(public_key: [u8; 32], signature: [u8; 64]) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519,
            public_key,
            signature,
        }
    }

    /// Get the signature algorithm.
    pub fn algorithm(&self) -> SignatureAlgorithm {
        self.algorithm
    }

    /// Get the public key bytes.
    pub fn public_key(&self) -> &[u8; 32] {
        &self.public_key
    }

    /// Get the signature bytes.
    pub fn signature_bytes(&self) -> &[u8; 64] {
        &self.signature
    }

    /// Verify this signature against data.
    pub fn verify(&self, data: &[u8]) -> IdentityResult<bool> {
        let verifying_key = VerifyingKey::from_bytes(&self.public_key)
            .map_err(|_| IdentityError::other("Invalid public key in signature"))?;
        let ed_sig = Ed25519Signature::from_bytes(&self.signature);
        Ok(verifying_key.verify_strict(data, &ed_sig).is_ok())
    }

    /// Convert to chita-core Signature.
    pub fn to_core(&self) -> CoreSignature {
        CoreSignature::new_ed25519(self.public_key, self.signature)
    }

    /// Create from chita-core Signature.
    pub fn from_core(core: &CoreSignature) -> IdentityResult<Self> {
        if core.algorithm != SignatureAlgorithm::Ed25519 {
            return Err(IdentityError::other("Only Ed25519 signatures supported"));
        }
        let pk: [u8; 32] = core.public_key.as_slice().try_into()
            .map_err(|_| IdentityError::other("Invalid public key length"))?;
        let sig: [u8; 64] = core.signature.as_slice().try_into()
            .map_err(|_| IdentityError::other("Invalid signature length"))?;
        Ok(Self::new_ed25519(pk, sig))
    }
}

/// Generate a new Ed25519 keypair.
pub fn generate_keypair() -> (PrivateKey, PublicKey) {
    let private = PrivateKey::generate();
    let public = private.public_key();
    (private, public)
}

/// Sign data with a private key.
pub fn sign(data: &[u8], private_key: &PrivateKey) -> Signature {
    private_key.sign(data)
}

/// Verify data against a signature and public key.
pub fn verify(data: &[u8], signature: &Signature, public_key: &PublicKey) -> bool {
    public_key.verify(data, signature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_generate_keypair() {
        let (private, public) = generate_keypair();
        // Just verify they're created without panic
        let _ = private.to_bytes();
        let _ = public.to_bytes();
    }

    #[test]
    fn test_private_key_zeroize_on_drop() {
        // This test verifies the ZeroizeOnDrop trait is implemented
        // The actual zeroization happens on drop, which we can't directly test
        // but we can verify the trait bound is satisfied
        fn assert_zeroize_on_drop<T: ZeroizeOnDrop>() {}
        assert_zeroize_on_drop::<PrivateKey>();
    }

    #[test]
    fn test_private_key_public_key_derivation() {
        let private = PrivateKey::generate();
        let public = private.public_key();
        
        // Verify the public key matches
        let derived = private.inner.verifying_key();
        assert_eq!(public.to_bytes(), *derived.as_bytes());
    }

    #[test]
    fn test_sign_verify_roundtrip() {
        let (private, public) = generate_keypair();
        let data = b"hello world";
        
        let signature = private.sign(data);
        assert_eq!(signature.algorithm(), SignatureAlgorithm::Ed25519);
        
        // Verify using public key
        assert!(public.verify(data, &signature));
        
        // Verify using standalone function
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
        let (private_a, _public_a) = generate_keypair();
        let (_, public_b) = generate_keypair();
        
        let signature = private_a.sign(b"test data");
        
        // Should fail with different public key
        assert!(!public_b.verify(b"test data", &signature));
        assert!(!verify(b"test data", &signature, &public_b));
    }

    #[test]
    fn test_pem_export_import_roundtrip() {
        let private = PrivateKey::generate();
        let original_public = private.public_key();
        
        // Export to PEM
        let pem = private.to_pem().expect("Failed to export PEM");
        assert!(pem.contains("BEGIN PRIVATE KEY"));
        assert!(pem.contains("END PRIVATE KEY"));
        
        // Import from PEM
        let imported = PrivateKey::from_pem(&pem).expect("Failed to import PEM");
        let imported_public = imported.public_key();
        
        // Verify they produce identical signatures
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
        assert_eq!(signature.algorithm(), SignatureAlgorithm::Ed25519);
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
        
        // Verify we can extract the verifying key back
        let extracted = did.verifying_key().expect("Failed to extract verifying key");
        assert_eq!(*extracted.as_bytes(), public.to_bytes());
    }

    #[test]
    fn test_private_key_clone() {
        let private = PrivateKey::generate();
        let cloned = private.clone();
        
        // Both should produce same signatures
        let data = b"clone test";
        assert_eq!(private.sign(data).signature_bytes(), cloned.sign(data).signature_bytes());
    }
}