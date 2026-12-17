//! chita-cli - Command-line interface for Chita distributed VCS

pub mod cli;
pub mod config_loader;
pub mod dashboard;
pub mod error;
pub mod handlers;
pub mod output;
pub mod passphrase;

// Test modules
#[cfg(test)]
mod cli_tests;
#[cfg(test)]
mod config_loader_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod handlers_tests;
#[cfg(test)]
mod main_tests;
#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod passphrase_tests;

pub use crate::cli::{output_format_from_cli, OutputFormat};
use crate::cli::{Cli, Command, DashboardCli};
use crate::config_loader::load_config;
pub use crate::config_loader::load_config_with_global;
use crate::error::{CliError, Result};
use crate::handlers::*;
use clap::Parser;
use std::path::PathBuf;

#[cfg(test)]
pub(crate) static TEST_ENV_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Main entry point for the CLI
pub async fn run(args: Vec<String>) -> Result<i32> {
    if args.iter().skip(1).any(|arg| arg == "--dashboard") {
        let dashboard_cli = match DashboardCli::try_parse_from(args) {
            Ok(cli) => cli,
            Err(error)
                if matches!(
                    error.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                ) =>
            {
                print!("{error}");
                return Ok(0);
            }
            Err(error) => return Err(error.into()),
        };
        let repo_path = match dashboard_cli.repo {
            Some(path) => path,
            None => discover_repo()?,
        };
        dashboard::run(repo_path).await?;
        return Ok(0);
    }

    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            print!("{error}");
            return Ok(0);
        }
        Err(error) => return Err(error.into()),
    };
    let format = cli.output_format();

    // Handle completion command (doesn't need repo)
    if matches!(&cli.command, Command::Completion(_)) {
        let output = match &cli.command {
            Command::Completion(args) => cmd_completion(args.clone())?,
            _ => unreachable!(),
        };
        println!("{}", output);
        return Ok(0);
    }

    // Handle init command (doesn't need existing repo)
    if matches!(&cli.command, Command::Init(_)) {
        let output = match &cli.command {
            Command::Init(args) => cmd_init_async(args.clone(), format).await?,
            _ => unreachable!(),
        };
        println!("{}", output);
        return Ok(0);
    }

    // Handle clone command (creates repo; uses global identity config)
    if let Command::Clone(args) = &cli.command {
        let config = load_config(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), None)?;
        let output = cmd_clone_async(args.clone(), &config, format).await?;
        println!("{}", output);
        return Ok(0);
    }

    // Handle workspace command (global registry, no repo required)
    if let Command::Workspace { command } = &cli.command {
        let output = cmd_workspace(command.clone(), format)?;
        println!("{}", output);
        return Ok(0);
    }

    // Discover repository for other commands
    let repo_path = match cli.repo.clone() {
        Some(path) => path,
        None => discover_repo()?,
    };

    // Load configuration
    let mut config = load_config(&repo_path, cli.config.as_deref())?;

    // Dispatch command
    let output = match cli.command {
        Command::Init(args) => cmd_init_async(args, format).await,
        Command::Clone(_) => unreachable!("clone handled before repo discovery"),
        Command::Add(args) => cmd_add_async(args, &repo_path, format).await,
        Command::Commit(args) => cmd_commit_async(args, &repo_path, &config, format).await,
        Command::Status(args) => cmd_status_async(args, &repo_path, format).await,
        Command::Log(args) => cmd_log_async(args, &repo_path, format).await,
        Command::Show(args) => cmd_show_async(args, &repo_path, format).await,
        Command::Identity { command } => cmd_identity_async(command, &mut config, format).await,
        Command::Config { command } => cmd_config(command, &repo_path, &mut config, format),
        Command::Network { command } => match command {
            crate::cli::NetworkCommand::Connect => {
                cmd_network_connect_async(&repo_path, config.identity.default_identity.as_deref()).await
            }
            crate::cli::NetworkCommand::Setup { ip, port } => {
                cmd_network_setup_async(&repo_path, ip, port, &config, format).await
            }
            crate::cli::NetworkCommand::Invite { one_time } => {
                cmd_network_invite_async(&repo_path, &config, format, one_time).await
            }
        },
        Command::Pr { command } => cmd_pr(command, &repo_path, &config, format),
        Command::Issue { command } => cmd_issue(command, &repo_path, &config, format),
        Command::Branch { command } => cmd_branch_async(command, &repo_path, format).await,
        Command::Checkout(args) => cmd_checkout_async(args, &repo_path, format).await,
        Command::Reset(args) => cmd_reset_async(args, &repo_path, format).await,
        Command::Stash { command } => cmd_stash_async(command, &repo_path, format).await,
        Command::Rebase(args) => cmd_rebase_async(args, &repo_path, format).await,
        Command::Sync(args) => cmd_sync_async(args, &repo_path, &config, format).await,
        Command::Trust { command } => cmd_trust_async(command, &repo_path, &config, format).await,
        Command::Actions { command } => cmd_actions_async(command, &repo_path, format).await,
        Command::Workspace { command } => cmd_workspace(command, format),
        Command::Completion(args) => cmd_completion(args),
    };

    match output {
        Ok(output) => {
            println!("{}", output);
            Ok(0)
        }
        Err(e) => {
            eprintln!("{}", e);
            Ok(e.exit_code())
        }
    }
}

/// Discover repository root by walking up from current directory
pub fn discover_repo() -> Result<PathBuf> {
    let mut current = std::env::current_dir().map_err(|e| CliError::IoError {
        path: PathBuf::from("."),
        source: e,
    })?;

    loop {
        let chita_dir = current.join(".chita");
        if chita_dir.exists() && chita_dir.is_dir() {
            return Ok(current);
        }

        if !current.pop() {
            break;
        }
    }

    Err(CliError::NotARepository {
        path: std::env::current_dir().unwrap_or_default(),
    })
}

/// Discover repository from a specific path (for testing)
pub fn discover_repo_from(path: &std::path::Path) -> Result<PathBuf> {
    let mut current = path.to_path_buf();

    loop {
        let chita_dir = current.join(".chita");
        if chita_dir.exists() && chita_dir.is_dir() {
            return Ok(current);
        }

        if !current.pop() {
            break;
        }
    }

    Err(CliError::NotARepository {
        path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_help_and_version_return_success() {
        assert_eq!(
            run(vec!["chita".to_string(), "--help".to_string()])
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            run(vec!["chita".to_string(), "--version".to_string()])
                .await
                .unwrap(),
            0
        );
    }

    #[test]
    fn test_discover_repo_from_subdirectory() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        let subdir = repo_path.join("src").join("deep").join("nested");
        std::fs::create_dir_all(&subdir).unwrap();

        // Init repo
        crate::handlers::init::cmd_init(
            crate::cli::InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        // Discover from subdirectory
        let discovered = discover_repo_from(&subdir).unwrap();
        assert_eq!(discovered, repo_path);
    }

    #[test]
    fn test_discover_repo_not_found() {
        let temp_dir = TempDir::new().unwrap();
        let result = discover_repo_from(temp_dir.path());
        if let Ok(repo_path) = result {
            assert!(repo_path.join(".chita").is_dir());
            assert!(temp_dir.path().starts_with(&repo_path));
        }
    }
}
