//! Error types for the CLI

use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CliError {
    #[error("fatal: not a chita repository (or any parent up to mount point)\n{path}\n\nHint: run 'chita init' to create a new repository")]
    NotARepository { path: PathBuf },

    #[error("error: unknown config key '{key}'\n\nValid keys:\n  {valid_keys:?}\n\nHint: run 'chita config --help' for more information")]
    ConfigKeyUnknown {
        key: String,
        valid_keys: Vec<String>,
    },

    #[error("error: identity '{name}' not found\n\nHint: run 'chita identity list' to see available identities")]
    IdentityNotFound { name: String },

    #[error("error: identity '{name}' already exists\n\nHint: use a different name or delete the existing identity first")]
    IdentityAlreadyExists { name: String },

    #[error("error: passphrase required for keystore operation\n\nHint: set CHITA_KEYSTORE_PASS environment variable or use --passphrase flag")]
    PassphraseRequired,

    #[error("error: revision '{revision}' not found\n\nHint: run 'chita log' to see available revisions")]
    InvalidRevision { revision: String },

    #[error("error: working tree has unstaged changes\n\nHint: run 'chita add' to stage changes, or 'chita commit -a' to auto-stage")]
    WorkingTreeDirty,

    #[error("error: nothing to commit, working tree clean")]
    NothingToCommit,

    #[error("error: I/O error for path '{}': {}", path.display(), source)]
    IoError {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("error: I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("error: serialization failed: {source}")]
    SerializationError {
        #[from]
        source: serde_json::Error,
    },

    #[error("{0}")]
    ArgumentError(#[from] clap::Error),

    #[error("error: configuration parse failed: {source}")]
    ConfigParseError {
        #[from]
        source: toml::de::Error,
    },

    #[error("error: configuration serialization failed: {source}")]
    ConfigSerializationError {
        #[from]
        source: toml::ser::Error,
    },

    #[error("error: {message}")]
    Generic { message: String },

    #[error("error: invalid argument: {message}")]
    InvalidArgument { message: String },

    #[error("error: repository error: {source}")]
    RepositoryError {
        #[from]
        source: chita_repository::RepositoryError,
    },

    #[error("error: identity error: {source}")]
    IdentityError {
        #[from]
        source: chita_identity::IdentityError,
    },

    #[error("error: config error: {source}")]
    ConfigError {
        #[from]
        source: chita_core::ChitaError,
    },
}

pub type Result<T> = std::result::Result<T, CliError>;

impl CliError {
    /// Get the exit code for this error
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::NotARepository { .. } => 127,
            CliError::ConfigKeyUnknown { .. } => 2,
            CliError::InvalidArgument { .. } | CliError::ArgumentError(_) => 2,
            _ => 1,
        }
    }
}

/// Exit codes used by the CLI
#[repr(i32)]
pub enum ExitCode {
    Success = 0,
    GeneralError = 1,
    UsageError = 2,
    NotARepository = 127,
    Sigint = 130,
}

impl From<CliError> for ExitCode {
    fn from(err: CliError) -> Self {
        match err.exit_code() {
            0 => ExitCode::Success,
            1 => ExitCode::GeneralError,
            2 => ExitCode::UsageError,
            127 => ExitCode::NotARepository,
            130 => ExitCode::Sigint,
            _ => ExitCode::GeneralError,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exit_codes() {
        assert_eq!(
            CliError::NotARepository {
                path: PathBuf::from("/tmp")
            }
            .exit_code(),
            127
        );
        assert_eq!(
            CliError::ConfigKeyUnknown {
                key: "x".to_string(),
                valid_keys: vec![]
            }
            .exit_code(),
            2
        );
        assert_eq!(
            CliError::IdentityNotFound {
                name: "a".to_string()
            }
            .exit_code(),
            1
        );
        assert_eq!(CliError::PassphraseRequired.exit_code(), 1);
    }

    #[test]
    fn test_error_display() {
        let err = CliError::NotARepository {
            path: PathBuf::from("/home/user/project"),
        };
        let msg = err.to_string();
        assert!(msg.contains("not a chita repository"));
        assert!(msg.contains("chita init"));
    }
}
