//! Error types for chita-repository.

use chita_core::error::ChitaError;
use chita_storage::error::StorageError;
use thiserror::Error;

/// Repository-specific errors.
#[derive(Error, Debug)]
pub enum RepositoryError {
    #[error("Repository not found at path: {path}")]
    NotFound { path: String },

    #[error("Repository already exists at path: {path}")]
    AlreadyExists { path: String },

    #[error("Invalid reference: {details}")]
    InvalidRef { details: String },

    #[error("Unborn branch: {branch}")]
    UnbornBranch { branch: String },

    #[error("Not on a branch (detached HEAD)")]
    NotOnBranch,

    #[error("Uncommitted changes would be overwritten: {details}")]
    UncommittedChanges { details: String },

    #[error("Merge conflict detected: {details}")]
    Conflict { details: String },

    #[error("Nothing to commit")]
    NothingToCommit,

    #[error("Merge in progress")]
    MergeInProgress,

    #[error("No merge in progress")]
    NoMergeInProgress,

    #[error("Invalid revision spec: {spec}")]
    InvalidRevSpec { spec: String },

    #[error("Object not found: {id}")]
    ObjectNotFound { id: String },

    #[error("Invalid object: {details}")]
    InvalidObject { details: String },

    #[error("IO error: {details}")]
    Io { details: String },

    #[error("Storage error: {0}")]
    Storage(#[from] StorageError),

    #[error("Core error: {0}")]
    Core(#[from] ChitaError),

    #[error("Protocol error: {0}")]
    Protocol(#[from] chita_protocol::Error),

    #[error("Anyhow error: {0}")]
    Anyhow(#[from] anyhow::Error),
}

/// Result type for repository operations.
pub type Result<T> = std::result::Result<T, RepositoryError>;