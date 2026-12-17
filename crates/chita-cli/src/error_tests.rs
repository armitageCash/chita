#[cfg(test)]
mod tests {
    use crate::error::{CliError, ExitCode};
    use std::path::PathBuf;

    #[test]
    fn test_cli_error_exit_codes() {
        let err = CliError::NotARepository {
            path: PathBuf::from("/tmp"),
        };
        assert_eq!(err.exit_code(), 127);

        let err = CliError::ConfigKeyUnknown {
            key: "unknown".to_string(),
            valid_keys: vec![],
        };
        assert_eq!(err.exit_code(), 2);

        let err = CliError::IdentityNotFound {
            name: "alice".to_string(),
        };
        assert_eq!(err.exit_code(), 1);

        let err = CliError::IdentityAlreadyExists {
            name: "alice".to_string(),
        };
        assert_eq!(err.exit_code(), 1);

        let err = CliError::PassphraseRequired;
        assert_eq!(err.exit_code(), 1);

        let err = CliError::InvalidRevision {
            revision: "abc".to_string(),
        };
        assert_eq!(err.exit_code(), 1);

        let err = CliError::WorkingTreeDirty;
        assert_eq!(err.exit_code(), 1);

        let err = CliError::NothingToCommit;
        assert_eq!(err.exit_code(), 1);

        let err = CliError::IoError {
            path: PathBuf::from("/tmp/file"),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "not found"),
        };
        assert_eq!(err.exit_code(), 1);

        let err = CliError::SerializationError {
            source: serde_json::Error::io(std::io::Error::new(std::io::ErrorKind::Other, "err")),
        };
        assert_eq!(err.exit_code(), 1);
    }

    #[test]
    fn test_cli_error_display() {
        let err = CliError::NotARepository {
            path: PathBuf::from("/home/user/project"),
        };
        let msg = err.to_string();
        assert!(msg.contains("not a chita repository"));
        assert!(msg.contains("/home/user/project"));
        assert!(msg.contains("chita init"));

        let err = CliError::ConfigKeyUnknown {
            key: "unknown.key".to_string(),
            valid_keys: vec!["user.name".to_string(), "user.email".to_string()],
        };
        let msg = err.to_string();
        assert!(msg.contains("unknown config key 'unknown.key'"));
        assert!(msg.contains("user.name"));
        assert!(msg.contains("user.email"));

        let err = CliError::IdentityNotFound {
            name: "alice".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("identity 'alice' not found"));
        assert!(msg.contains("chita identity list"));

        let err = CliError::IdentityAlreadyExists {
            name: "bob".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("identity 'bob' already exists"));

        let err = CliError::PassphraseRequired;
        let msg = err.to_string();
        assert!(msg.contains("passphrase required"));
        assert!(msg.contains("CHITA_KEYSTORE_PASS"));
        assert!(msg.contains("--passphrase"));

        let err = CliError::InvalidRevision {
            revision: "abc123".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("revision 'abc123' not found"));
        assert!(msg.contains("chita log"));

        let err = CliError::WorkingTreeDirty;
        let msg = err.to_string();
        assert!(msg.contains("working tree has unstaged changes"));
        assert!(msg.contains("chita add"));

        let err = CliError::NothingToCommit;
        let msg = err.to_string();
        assert!(msg.contains("nothing to commit"));
    }

    #[test]
    fn test_exit_code_from_std_error() {
        // Test that we can convert from std errors
        let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "permission denied");
        let cli_err: CliError = io_err.into();
        assert_eq!(cli_err.exit_code(), 1);

        let json_err =
            serde_json::Error::io(std::io::Error::new(std::io::ErrorKind::Other, "json err"));
        let cli_err: CliError = json_err.into();
        assert_eq!(cli_err.exit_code(), 1);
    }

    #[test]
    fn test_exit_code_enum() {
        assert_eq!(ExitCode::Success as i32, 0);
        assert_eq!(ExitCode::GeneralError as i32, 1);
        assert_eq!(ExitCode::UsageError as i32, 2);
        assert_eq!(ExitCode::NotARepository as i32, 127);
        assert_eq!(ExitCode::Sigint as i32, 130);
    }
}
