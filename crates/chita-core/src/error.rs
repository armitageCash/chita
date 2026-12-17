//! Error types for Chita.
//!
//! This module provides a unified error hierarchy for all Chita operations.

use crate::ids::ObjectId;
use thiserror::Error;

/// Unified error type for all Chita operations.
#[derive(Debug, Error)]
pub enum ChitaError {
    /// I/O error
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Serialization/deserialization error
    #[error("Serialization error: {0}")]
    Serialization(String),

    /// Invalid object data
    #[error("Invalid object: {0}")]
    InvalidObject(String),

    /// Object or reference not found
    #[error("Not found: {kind} with id {id}")]
    NotFound { kind: String, id: ObjectId },

    /// Invalid reference name
    #[error("Invalid reference: {0}")]
    InvalidRef(String),

    /// Signature verification failed
    #[error("Signature verification failed: {0}")]
    SignatureVerificationFailed(String),

    /// Identity-related error
    #[error("Identity error: {0}")]
    IdentityError(String),

    /// Storage error
    #[error("Storage error: {0}")]
    StorageError(String),

    /// Configuration error
    #[error("Configuration error: {0}")]
    ConfigError(String),

    /// Protocol error
    #[error("Protocol error: {0}")]
    ProtocolError(String),

    /// Operation is not implemented.
    #[error("Not implemented: {0}")]
    NotImplemented(String),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),
}

impl ChitaError {
    /// Create an InvalidObject error.
    pub fn invalid_object(msg: impl Into<String>) -> Self {
        Self::InvalidObject(msg.into())
    }

    /// Create a NotFound error.
    pub fn not_found(kind: impl Into<String>, id: ObjectId) -> Self {
        Self::NotFound {
            kind: kind.into(),
            id,
        }
    }

    /// Create an InvalidRef error.
    pub fn invalid_ref(msg: impl Into<String>) -> Self {
        Self::InvalidRef(msg.into())
    }

    /// Create a SignatureVerificationFailed error.
    pub fn signature_verification_failed(msg: impl Into<String>) -> Self {
        Self::SignatureVerificationFailed(msg.into())
    }

    /// Create an IdentityError error.
    pub fn identity_error(msg: impl Into<String>) -> Self {
        Self::IdentityError(msg.into())
    }

    /// Create a StorageError error.
    pub fn storage_error(msg: impl Into<String>) -> Self {
        Self::StorageError(msg.into())
    }

    /// Create a ConfigError error.
    pub fn config_error(msg: impl Into<String>) -> Self {
        Self::ConfigError(msg.into())
    }

    /// Create a ProtocolError error.
    pub fn protocol_error(msg: impl Into<String>) -> Self {
        Self::ProtocolError(msg.into())
    }

    /// Create an Internal error.
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
}

/// Result type alias for Chita operations.
pub type Result<T> = std::result::Result<T, ChitaError>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ObjectId;

    #[test]
    fn test_chita_error_display() {
        let err = ChitaError::invalid_object("test message");
        assert_eq!(err.to_string(), "Invalid object: test message");
    }

    #[test]
    fn test_chita_error_not_found() {
        let id = ObjectId::from_bytes([0x42; 32]);
        let err = ChitaError::not_found("commit", id);
        assert!(err.to_string().contains("Not found: commit with id"));
    }

    #[test]
    fn test_chita_error_from_io() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let err: ChitaError = io_err.into();
        assert!(matches!(err, ChitaError::Io(_)));
    }

    #[test]
    fn test_chita_error_not_implemented() {
        let err = ChitaError::NotImplemented("test operation".to_string());
        assert_eq!(err.to_string(), "Not implemented: test operation");
    }
}