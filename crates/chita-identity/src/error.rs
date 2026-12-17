//! Error types for chita-identity.

use std::path::PathBuf;
use thiserror::Error;

/// Result type alias for identity operations.
pub type IdentityResult<T> = Result<T, IdentityError>;

/// Errors that can occur in identity operations.
#[derive(Debug, Error)]
pub enum IdentityError {
    /// Identity not found in keystore.
    #[error("Identity '{name}' not found. Run `chita identity list` to see available identities.")]
    NotFound { name: String },

    /// Decryption failed (wrong passphrase or corrupted data).
    #[error("Decryption failed: incorrect passphrase or corrupted key file")]
    DecryptionFailed,

    /// Identity already exists.
    #[error("Identity '{name}' already exists. Use a different name or delete the existing one first.")]
    AlreadyExists { name: String },

    /// Invalid passphrase (empty, too weak, etc.).
    #[error("Invalid passphrase: {reason}")]
    InvalidPassphrase { reason: String },

    /// Invalid PEM format.
    #[error("Invalid PEM at line {line}, column {column}: {message}")]
    InvalidPem { line: usize, column: usize, message: String },

    /// I/O error with path context.
    #[error("I/O error at '{path}': {source}")]
    Io { path: PathBuf, source: std::io::Error },

    /// Age decryption error.
    #[error("Age decryption error: {0}")]
    AgeDecrypt(#[from] age::DecryptError),

    /// Argon2 error.
    #[error("Argon2 error: {0}")]
    Argon2(#[from] argon2::Error),

    /// Base64 decode error.
    #[error("Base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),

    /// Multibase decode error.
    #[error("Multibase decode error: {0}")]
    Multibase(#[from] multibase::Error),

    /// Ed25519 error.
    #[error("Ed25519 error: {0}")]
    Ed25519(#[from] ed25519_dalek::SignatureError),

    /// Serde JSON error.
    #[error("Serialization error: {0}")]
    SerdeJson(#[from] serde_json::Error),

    /// UTF-8 error.
    #[error("UTF-8 error: {0}")]
    Utf8(#[from] std::str::Utf8Error),

    /// PEM error.
    #[error("PEM error: {0}")]
    Pem(#[from] pem::PemError),

    /// Generic error with context.
    #[error("Identity error: {0}")]
    Other(String),
}

impl IdentityError {
    /// Create a NotFound error.
    pub fn not_found(name: impl Into<String>) -> Self {
        Self::NotFound { name: name.into() }
    }

    /// Create an AlreadyExists error.
    pub fn already_exists(name: impl Into<String>) -> Self {
        Self::AlreadyExists { name: name.into() }
    }

    /// Create an InvalidPassphrase error.
    pub fn invalid_passphrase(reason: impl Into<String>) -> Self {
        Self::InvalidPassphrase { reason: reason.into() }
    }

    /// Create an InvalidPem error.
    pub fn invalid_pem(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self::InvalidPem {
            line,
            column,
            message: message.into(),
        }
    }

    /// Create an Io error with path context.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    /// Create an Other error.
    pub fn other(msg: impl Into<String>) -> Self {
        Self::Other(msg.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_not_found_error() {
        let err = IdentityError::not_found("alice");
        assert!(err.to_string().contains("alice"));
        assert!(err.to_string().contains("identity list"));
    }

    #[test]
    fn test_decryption_failed_error() {
        let err = IdentityError::DecryptionFailed;
        assert!(err.to_string().to_lowercase().contains("decryption failed"));
        assert!(!err.to_string().contains("secret"));
    }

    #[test]
    fn test_already_exists_error() {
        let err = IdentityError::already_exists("bob");
        assert!(err.to_string().contains("bob"));
        assert!(err.to_string().contains("different name"));
    }

    #[test]
    fn test_invalid_passphrase_error() {
        let err = IdentityError::invalid_passphrase("too short");
        assert!(err.to_string().contains("too short"));
    }

    #[test]
    fn test_invalid_pem_error() {
        let err = IdentityError::invalid_pem(5, 10, "invalid base64");
        let msg = err.to_string();
        assert!(msg.contains("line 5"));
        assert!(msg.contains("column 10"));
        assert!(msg.contains("invalid base64"));
    }

    #[test]
    fn test_io_error() {
        let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied");
        let err = IdentityError::io("/path/to/file", io_err);
        let msg = err.to_string();
        assert!(msg.contains("/path/to/file"));
        assert!(msg.contains("access denied"));
    }

    #[test]
    fn test_identity_result_type() {
        fn returns_result() -> IdentityResult<()> {
            Ok(())
        }
        assert!(returns_result().is_ok());
    }
}