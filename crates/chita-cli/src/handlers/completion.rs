//! completion command handler

use crate::cli::{CompletionArgs, Shell};
use crate::error::Result;
use clap::CommandFactory;

/// Generate shell completion script
pub fn cmd_completion(args: CompletionArgs) -> Result<String> {
    let mut cmd = crate::cli::Cli::command();
    let name = "chita".to_string();

    let shell = match args.shell {
        Shell::Bash => clap_complete::Shell::Bash,
        Shell::Zsh => clap_complete::Shell::Zsh,
        Shell::Fish => clap_complete::Shell::Fish,
        Shell::PowerShell => clap_complete::Shell::PowerShell,
        Shell::Elvish => clap_complete::Shell::Elvish,
    };

    let mut buf = Vec::new();
    clap_complete::generate(shell, &mut cmd, name, &mut buf);

    String::from_utf8(buf).map_err(|error| crate::error::CliError::Generic {
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Shell;

    #[test]
    fn test_cmd_completion_bash() {
        let args = CompletionArgs { shell: Shell::Bash };
        let result = cmd_completion(args);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("chita"));
        assert!(output.contains("complete"));
    }

    #[test]
    fn test_cmd_completion_zsh() {
        let args = CompletionArgs { shell: Shell::Zsh };
        let result = cmd_completion(args);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_completion_fish() {
        let args = CompletionArgs { shell: Shell::Fish };
        let result = cmd_completion(args);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_completion_powershell() {
        let args = CompletionArgs {
            shell: Shell::PowerShell,
        };
        let result = cmd_completion(args);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_completion_elvish() {
        let args = CompletionArgs {
            shell: Shell::Elvish,
        };
        let result = cmd_completion(args);
        assert!(result.is_ok());
    }
}
