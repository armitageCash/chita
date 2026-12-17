//! Passphrase resolution from multiple sources.

use crate::error::{IdentityError, IdentityResult};
use rpassword::read_password;
use std::io::{self, Write};

/// Sources for passphrase input, in order of priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassphraseSource {
    /// Explicit CLI flag (--passphrase)
    Cli,
    /// Environment variable (CHITA_KEYSTORE_PASS)
    Environment,
    /// Interactive TTY prompt
    Tty,
}

/// Resolve passphrase from multiple sources in priority order.
/// 
/// Priority: CLI flag > Environment variable > TTY prompt
pub fn resolve_passphrase(
    cli_passphrase: Option<&str>,
    env_var: Option<&str>,
    prompt: &str,
) -> IdentityResult<String> {
    // 1. Check CLI flag
    if let Some(pass) = cli_passphrase {
        if !pass.is_empty() {
            return Ok(pass.to_string());
        }
        return Err(IdentityError::invalid_passphrase("Passphrase cannot be empty"));
    }

    // 2. Check environment variable
    if let Some(env) = env_var {
        if let Ok(pass) = std::env::var(env) {
            if !pass.is_empty() {
                return Ok(pass);
            }
        }
    }

    // 3. Prompt on TTY
    prompt_passphrase(prompt)
}

/// Prompt for passphrase on TTY.
pub fn prompt_passphrase(prompt: &str) -> IdentityResult<String> {
    // Check if stdin is a TTY
    if !atty::is(atty::Stream::Stdin) {
        return Err(IdentityError::invalid_passphrase(
            "No TTY available for passphrase input. Use --passphrase or set CHITA_KEYSTORE_PASS"
        ));
    }

    print!("{}", prompt);
    io::stdout().flush().map_err(|e| IdentityError::io("stdout", e))?;

    let passphrase = read_password()
        .map_err(|e| IdentityError::io("stdin", e))?;

    if passphrase.is_empty() {
        return Err(IdentityError::invalid_passphrase("Passphrase cannot be empty"));
    }

    Ok(passphrase)
}

/// Prompt for passphrase twice with confirmation.
pub fn prompt_passphrase_confirmed(prompt: &str, confirm_prompt: &str) -> IdentityResult<String> {
    let pass1 = prompt_passphrase(prompt)?;
    let pass2 = prompt_passphrase(confirm_prompt)?;

    if pass1 != pass2 {
        return Err(IdentityError::invalid_passphrase("Passphrases do not match"));
    }

    Ok(pass1)
}

/// Get passphrase from environment variable.
pub fn get_env_passphrase(env_var: &str) -> Option<String> {
    std::env::var(env_var).ok().filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}