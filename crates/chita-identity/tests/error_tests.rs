use chita_identity::error::{IdentityError, IdentityResult};

#[test]
fn test_identity_error_not_found() {
    let err = IdentityError::NotFound { name: "alice".to_string() };
    assert!(err.to_string().contains("alice"));
    assert!(err.to_string().contains("identity list"));
}

#[test]
fn test_identity_error_decryption_failed() {
    let err = IdentityError::DecryptionFailed;
    assert!(err.to_string().to_lowercase().contains("decryption failed"));
    // Should not leak key material
    assert!(!err.to_string().contains("secret"));
    assert!(!err.to_string().contains("test-passphrase-123"));
}

#[test]
fn test_identity_error_already_exists() {
    let err = IdentityError::AlreadyExists { name: "bob".to_string() };
    assert!(err.to_string().contains("bob"));
    assert!(err.to_string().contains("different name") || err.to_string().contains("--force"));
}

#[test]
fn test_identity_error_invalid_passphrase() {
    let err = IdentityError::InvalidPassphrase { reason: "too short".to_string() };
    assert!(err.to_string().contains("too short"));
}

#[test]
fn test_identity_error_invalid_pem() {
    let err = IdentityError::InvalidPem { line: 5, column: 10, message: "invalid base64".to_string() };
    let msg = err.to_string();
    assert!(msg.contains("line 5"));
    assert!(msg.contains("column 10"));
    assert!(msg.contains("invalid base64"));
}

#[test]
fn test_identity_error_io() {
    let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied");
    let err = IdentityError::Io { path: "/path/to/file".into(), source: io_err };
    let msg = err.to_string();
    assert!(msg.contains("/path/to/file"));
    assert!(msg.contains("access denied"));
}

#[test]
fn test_identity_result_type_alias() {
    fn returns_result() -> IdentityResult<()> {
        Ok(())
    }
    assert!(returns_result().is_ok());
}