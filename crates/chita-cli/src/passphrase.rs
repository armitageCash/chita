//! Passphrase resolution for identity operations

use crate::error::{CliError, Result};
use std::env;

/// Resolve passphrase from sources in priority order:
/// 1. CLI flag (--passphrase)
/// 2. Environment variable (CHITA_KEYSTORE_PASS)
/// 3. TTY prompt (rpassword)
pub fn resolve_passphrase(cli_passphrase: Option<&str>) -> Result<String> {
    // 1. CLI flag has highest priority
    if let Some(pass) = cli_passphrase {
        if !pass.is_empty() {
            return Ok(pass.to_string());
        }
    }

    // 2. Environment variable
    if let Ok(env_pass) = env::var("CHITA_KEYSTORE_PASS") {
        if !env_pass.is_empty() {
            return Ok(env_pass);
        }
    }

    // 3. TTY prompt
    prompt_passphrase()
}

/// Prompt for passphrase on TTY
fn prompt_passphrase() -> Result<String> {
    use rpassword::prompt_password;

    let passphrase = prompt_password("Enter passphrase: ").map_err(|e| CliError::IoError {
        path: std::path::PathBuf::from("<tty>"),
        source: e,
    })?;

    if passphrase.is_empty() {
        return Err(CliError::PassphraseRequired);
    }

    // Confirm passphrase
    let confirm = prompt_password("Confirm passphrase: ").map_err(|e| CliError::IoError {
        path: std::path::PathBuf::from("<tty>"),
        source: e,
    })?;

    if passphrase != confirm {
        return Err(CliError::Generic {
            message: "Passphrases do not match".to_string(),
        });
    }

    Ok(passphrase)
}

/// Prompt for passphrase without confirmation (for unlocking existing keys)
pub fn prompt_passphrase_no_confirm(prompt: &str) -> Result<String> {
    use rpassword::prompt_password;

    let passphrase = prompt_password(prompt).map_err(|e| CliError::IoError {
        path: std::path::PathBuf::from("<tty>"),
        source: e,
    })?;

    if passphrase.is_empty() {
        return Err(CliError::PassphraseRequired);
    }

    Ok(passphrase)
}

/// Check if we're running in an interactive TTY
pub fn is_interactive() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_resolve_passphrase_from_flag() {
        let result = resolve_passphrase(Some("flag_pass"));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "flag_pass");
    }

    #[test]
    fn test_resolve_passphrase_from_env() {
        let _guard = crate::TEST_ENV_MUTEX.lock().unwrap();
        let original = env::var("CHITA_KEYSTORE_PASS").ok();
        env::set_var("CHITA_KEYSTORE_PASS", "env_pass");

        let result = resolve_passphrase(None);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "env_pass");

        match original {
            Some(v) => env::set_var("CHITA_KEYSTORE_PASS", v),
            None => env::remove_var("CHITA_KEYSTORE_PASS"),
        }
    }

    #[test]
    fn test_resolve_passphrase_flag_overrides_env() {
        let _guard = crate::TEST_ENV_MUTEX.lock().unwrap();
        let original = env::var("CHITA_KEYSTORE_PASS").ok();
        env::set_var("CHITA_KEYSTORE_PASS", "env_pass");

        let result = resolve_passphrase(Some("flag_pass"));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "flag_pass");

        match original {
            Some(v) => env::set_var("CHITA_KEYSTORE_PASS", v),
            None => env::remove_var("CHITA_KEYSTORE_PASS"),
        }
    }

    #[test]
    fn test_resolve_passphrase_empty_flag_falls_back_to_env() {
        let _guard = crate::TEST_ENV_MUTEX.lock().unwrap();
        let original = env::var("CHITA_KEYSTORE_PASS").ok();
        env::set_var("CHITA_KEYSTORE_PASS", "env_pass");

        let result = resolve_passphrase(Some(""));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "env_pass");

        match original {
            Some(v) => env::set_var("CHITA_KEYSTORE_PASS", v),
            None => env::remove_var("CHITA_KEYSTORE_PASS"),
        }
    }
}
