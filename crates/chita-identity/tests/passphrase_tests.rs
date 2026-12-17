//! Unit tests for passphrase module.

use chita_identity::passphrase::{get_env_passphrase, resolve_passphrase};
use chita_identity::error::IdentityError;

#[test]
fn test_resolve_passphrase_cli_priority() {
    let result = resolve_passphrase(Some("cli-pass"), Some("env-pass"), "Prompt: ");
    assert_eq!(result.unwrap(), "cli-pass");
}

#[test]
fn test_resolve_passphrase_env_fallback() {
    std::env::set_var("CHITA_TEST_PASS", "env-pass");
    let result = resolve_passphrase(None, Some("CHITA_TEST_PASS"), "Prompt: ");
    assert_eq!(result.unwrap(), "env-pass");
    std::env::remove_var("CHITA_TEST_PASS");
}

#[test]
fn test_resolve_passphrase_empty_cli_rejected() {
    let result = resolve_passphrase(Some(""), Some("env-pass"), "Prompt: ");
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), IdentityError::InvalidPassphrase { .. }));
}

#[test]
fn test_get_env_passphrase() {
    std::env::set_var("CHITA_TEST_PASS2", "test-value");
    let result = get_env_passphrase("CHITA_TEST_PASS2");
    assert_eq!(result, Some("test-value".to_string()));
    std::env::remove_var("CHITA_TEST_PASS2");
}

#[test]
fn test_get_env_passphrase_empty() {
    std::env::set_var("CHITA_TEST_PASS3", "");
    let result = get_env_passphrase("CHITA_TEST_PASS3");
    assert_eq!(result, None);
    std::env::remove_var("CHITA_TEST_PASS3");
}

#[test]
fn test_get_env_passphrase_not_set() {
    let result = get_env_passphrase("CHITA_TEST_PASS_NOT_EXISTENT");
    assert_eq!(result, None);
}