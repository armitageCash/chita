//! Error types for chita-protocol.

use chita_core::error::ChitaError;
use thiserror::Error;

/// Protocol-specific error types.
#[derive(Debug, Error)]
pub enum Error {
    /// Serialization error
    #[error("Serialization error: {0}")]
    Serialization(String),

    /// Deserialization error
    #[error("Deserialization error: {0}")]
    Deserialization(String),

    /// Invalid object data
    #[error("Invalid object: {0}")]
    InvalidObject(String),

    /// CBOR encoding/decoding error
    #[error("CBOR error: {0}")]
    Cbor(String),

    /// MessagePack encoding/decoding error
    #[error("MessagePack error: {0}")]
    MsgPack(String),

    /// JSON encoding/decoding error
    #[error("JSON error: {0}")]
    Json(String),

    /// Protocol version mismatch
    #[error("Protocol version mismatch: expected {expected}, got {actual}")]
    ProtocolVersionMismatch { expected: u32, actual: u32 },

    /// Invalid protocol message
    #[error("Invalid protocol message: {0}")]
    InvalidMessage(String),

    /// IO error
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    /// Chita core error
    #[error("Core error: {0}")]
    Core(#[from] ChitaError),
}

/// Result type alias for protocol operations.
pub type Result<T> = std::result::Result<T, Error>;

impl From<ciborium::ser::Error<std::io::Error>> for Error {
    fn from(err: ciborium::ser::Error<std::io::Error>) -> Self {
        Error::Cbor(err.to_string())
    }
}

impl From<ciborium::de::Error<std::io::Error>> for Error {
    fn from(err: ciborium::de::Error<std::io::Error>) -> Self {
        Error::Cbor(err.to_string())
    }
}

impl From<rmp_serde::encode::Error> for Error {
    fn from(err: rmp_serde::encode::Error) -> Self {
        Error::MsgPack(err.to_string())
    }
}

impl From<rmp_serde::decode::Error> for Error {
    fn from(err: rmp_serde::decode::Error) -> Self {
        Error::MsgPack(err.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::Json(err.to_string())
    }
}