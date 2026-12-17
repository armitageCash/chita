//! Cryptographic primitives for Chita.
//!
//! This module provides signature handling, author information, peer identities,
//! and cryptographic algorithms.

use crate::error::ChitaError;
use ed25519_dalek::{Signature as Ed25519Signature, SigningKey, VerifyingKey, Verifier as DalekVerifier};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use chrono::{DateTime, Utc};

/// Supported signature algorithms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignatureAlgorithm {
    /// Ed25519 signature algorithm
    Ed25519,
    /// Ed25519ph (pre-hashed) signature algorithm
    Ed25519ph,
}

impl Default for SignatureAlgorithm {
    fn default() -> Self {
        Self::Ed25519
    }
}

impl fmt::Display for SignatureAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ed25519 => write!(f, "ed25519"),
            Self::Ed25519ph => write!(f, "ed25519ph"),
        }
    }
}

impl FromStr for SignatureAlgorithm {
    type Err = ChitaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "ed25519" => Ok(Self::Ed25519),
            "ed25519ph" => Ok(Self::Ed25519ph),
            _ => Err(ChitaError::InvalidObject(format!("Unknown signature algorithm: {}", s))),
        }
    }
}

/// A cryptographic signature with algorithm, public key, and signature bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// Signature algorithm used
    pub algorithm: SignatureAlgorithm,
    /// Public key bytes (32 bytes for Ed25519)
    pub public_key: Vec<u8>,
    /// Signature bytes (64 bytes for Ed25519)
    pub signature: Vec<u8>,
}

impl Signature {
    /// Create a new Ed25519 signature.
    pub fn new_ed25519(public_key: [u8; 32], signature: [u8; 64]) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519,
            public_key: public_key.to_vec(),
            signature: signature.to_vec(),
        }
    }

    /// Create a new Ed25519ph signature.
    pub fn new_ed25519ph(public_key: [u8; 32], signature: [u8; 64]) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519ph,
            public_key: public_key.to_vec(),
            signature: signature.to_vec(),
        }
    }

    /// Get the algorithm.
    pub fn algorithm(&self) -> SignatureAlgorithm {
        self.algorithm
    }

    /// Get the public key bytes.
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    /// Get the signature bytes.
    pub fn signature(&self) -> &[u8] {
        &self.signature
    }

    /// Verify this signature against data using the embedded public key.
    pub fn verify(&self, data: &[u8]) -> Result<bool, ChitaError> {
        match self.algorithm {
            SignatureAlgorithm::Ed25519 => {
                let pk_bytes: [u8; 32] = self.public_key.as_slice().try_into().map_err(|_| {
                    ChitaError::InvalidObject("Invalid public key length".to_string())
                })?;
                let verifying_key = VerifyingKey::from_bytes(&pk_bytes)
                    .map_err(|_| ChitaError::InvalidObject("Invalid public key".to_string()))?;
                let sig_bytes: [u8; 64] = self.signature.as_slice().try_into().map_err(|_| {
                    ChitaError::InvalidObject("Invalid signature length".to_string())
                })?;
                let signature = Ed25519Signature::from_bytes(&sig_bytes);
                Ok(verifying_key.verify(data, &signature).is_ok())
            }
            SignatureAlgorithm::Ed25519ph => {
                // For Ed25519ph, we need to hash the data first
                let hashed = blake3::hash(data);
                let pk_bytes: [u8; 32] = self.public_key.as_slice().try_into().map_err(|_| {
                    ChitaError::InvalidObject("Invalid public key length".to_string())
                })?;
                let verifying_key = VerifyingKey::from_bytes(&pk_bytes)
                    .map_err(|_| ChitaError::InvalidObject("Invalid public key".to_string()))?;
                let sig_bytes: [u8; 64] = self.signature.as_slice().try_into().map_err(|_| {
                    ChitaError::InvalidObject("Invalid signature length".to_string())
                })?;
                let signature = Ed25519Signature::from_bytes(&sig_bytes);
                Ok(verifying_key.verify(hashed.as_bytes(), &signature).is_ok())
            }
        }
    }
}

/// Author information for commits and tags.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorInfo {
    /// Author's name
    pub name: String,
    /// Author's email
    pub email: String,
    /// Timestamp of the action
    pub timestamp: DateTime<Utc>,
    /// Timezone offset in minutes from UTC
    pub tz_offset: i32,
}

impl Default for AuthorInfo {
    fn default() -> Self {
        Self {
            name: String::new(),
            email: String::new(),
            timestamp: Utc::now(),
            tz_offset: 0,
        }
    }
}

/// Peer identifier in DID:key format.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PeerId(String);

impl PeerId {
    /// Create a new PeerId from an Ed25519 verifying key.
    pub fn from_verifying_key(key: &VerifyingKey) -> Self {
        let key_bytes = key.as_bytes();
        // DID:key format for Ed25519: did:key:z + multibase(base58btc, 0xed + key_bytes)
        let mut prefixed = vec![0xed];
        prefixed.extend_from_slice(key_bytes);
        let encoded = multibase::encode(multibase::Base::Base58Btc, &prefixed);
        Self(format!("did:key:{}", encoded))
    }

    /// Create a PeerId from a DID:key string.
    pub fn from_did_key(did_key: &str) -> Result<Self, ChitaError> {
        if !did_key.starts_with("did:key:") {
            return Err(ChitaError::InvalidObject("Invalid DID:key format".to_string()));
        }
        // Validate it's a valid multibase encoding
        let _ = multibase::decode(&did_key[8..]).map_err(|_| {
            ChitaError::InvalidObject("Invalid multibase encoding in DID:key".to_string())
        })?;
        Ok(Self(did_key.to_string()))
    }

    /// Get the DID:key string.
    pub fn as_did_key(&self) -> &str {
        &self.0
    }

    /// Extract the Ed25519 verifying key from this PeerId.
    pub fn verifying_key(&self) -> Result<VerifyingKey, ChitaError> {
        let (_, decoded) = multibase::decode(&self.0[8..]).map_err(|_| {
            ChitaError::InvalidObject("Invalid multibase encoding".to_string())
        })?;
        if decoded.len() != 33 || decoded[0] != 0xed {
            return Err(ChitaError::InvalidObject("Invalid Ed25519 DID:key format".to_string()));
        }
        let key_bytes: [u8; 32] = decoded[1..].try_into().map_err(|_| {
            ChitaError::InvalidObject("Invalid key length".to_string())
        })?;
        VerifyingKey::from_bytes(&key_bytes).map_err(|_| {
            ChitaError::InvalidObject("Invalid verifying key".to_string())
        })
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for PeerId {
    type Err = ChitaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_did_key(s)
    }
}

/// Generate a new Ed25519 identity (signing key + peer ID).
pub fn generate_identity() -> (SigningKey, PeerId) {
    let mut csprng = OsRng;
    let mut secret_bytes = [0u8; 32];
    csprng.fill_bytes(&mut secret_bytes);
    let signing_key = SigningKey::from_bytes(&secret_bytes);
    let verifying_key = signing_key.verifying_key();
    let peer_id = PeerId::from_verifying_key(&verifying_key);
    (signing_key, peer_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signature_algorithm_display() {
        assert_eq!(SignatureAlgorithm::Ed25519.to_string(), "ed25519");
        assert_eq!(SignatureAlgorithm::Ed25519ph.to_string(), "ed25519ph");
    }

    #[test]
    fn test_signature_algorithm_parse() {
        assert_eq!("ed25519".parse::<SignatureAlgorithm>().unwrap(), SignatureAlgorithm::Ed25519);
        assert_eq!("ed25519ph".parse::<SignatureAlgorithm>().unwrap(), SignatureAlgorithm::Ed25519ph);
        assert!("invalid".parse::<SignatureAlgorithm>().is_err());
    }

    #[test]
    fn test_signature_creation_and_verification() {
        use ed25519_dalek::Signer;

        let (signing_key, _peer_id) = generate_identity();
        let data = b"test data";
        
        // Sign using the signing key
        let signature_bytes: Ed25519Signature = signing_key.sign(data);
        let signature = Signature::new_ed25519(
            *signing_key.verifying_key().as_bytes(),
            signature_bytes.to_bytes(),
        );
        
        // Verify using the signature's verify method
        assert!(signature.verify(data).unwrap());
        
        // Verify with wrong data fails
        assert!(!signature.verify(b"wrong data").unwrap());
    }

    #[test]
    fn test_peer_id_from_verifying_key() {
        let (signing_key, peer_id) = generate_identity();
        let verifying_key = signing_key.verifying_key();
        
        let peer_id2 = PeerId::from_verifying_key(&verifying_key);
        assert_eq!(peer_id, peer_id2);
    }

    #[test]
    fn test_peer_id_roundtrip() {
        let (signing_key, peer_id) = generate_identity();
        let did_key = peer_id.as_did_key();
        
        let parsed = PeerId::from_did_key(did_key).unwrap();
        assert_eq!(peer_id, parsed);
        
        let extracted_key = parsed.verifying_key().unwrap();
        assert_eq!(extracted_key, signing_key.verifying_key());
    }

    #[test]
    fn test_author_info_default() {
        let author = AuthorInfo::default();
        assert_eq!(author.name, "");
        assert_eq!(author.email, "");
        assert_eq!(author.tz_offset, 0);
    }
}