//! commit command handler

use crate::cli::{CommitArgs, OutputFormat};
use crate::config_loader::ChitaConfig;
use crate::error::Result;
use crate::output::format_output;
use crate::passphrase::resolve_passphrase;
use std::path::Path;

/// Commit staged changes
pub async fn cmd_commit_async(
    args: CommitArgs,
    repo_path: &Path,
    config: &ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    // Check if there's anything to commit
    let status = repo.status().await?;
    if status.staged.is_empty() {
        return Err(crate::error::CliError::NothingToCommit);
    }

    // Resolve passphrase if signing
    let passphrase = if args.sign {
        // Get default identity from config
        let identity_name = config.identity.default_identity.as_deref();
        if identity_name.is_some() {
            // For now, we'll prompt for passphrase
            // In real implementation, this would use the identity keystore
            Some(resolve_passphrase(None)?)
        } else {
            return Err(crate::error::CliError::Generic {
                message: "No default identity configured. Run 'chita identity generate' first."
                    .to_string(),
            });
        }
    } else {
        None
    };

    // Parse author if provided
    let author = args.author.as_ref().map(|s| parse_author(s)).transpose()?;
    let message = args.message.unwrap_or_default();

    // Create commit
    let commit_id = repo
        .commit(message.clone(), author, args.sign, passphrase.as_deref())
        .await?;

    let short_id = &commit_id.to_string()[..12.min(commit_id.to_string().len())];
    let msg = format!("[{} {}]", short_id, message.lines().next().unwrap_or(""));

    #[derive(serde::Serialize)]
    struct CommitOutput {
        message: String,
        commit_id: String,
        short_id: String,
    }

    let output = CommitOutput {
        message: msg,
        commit_id: commit_id.to_string(),
        short_id: short_id.to_string(),
    };

    format_output(&output, format)
}

pub fn cmd_commit(
    args: CommitArgs,
    repo_path: &Path,
    config: &ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    crate::handlers::block_on(cmd_commit_async(args, repo_path, config, format))
}

fn parse_author(s: &str) -> Result<chita_core::crypto::AuthorInfo> {
    // Parse "Name <email>" format
    if let Some((name, email)) = s.split_once('<') {
        let name = name.trim().to_string();
        let email = email.trim_end_matches('>').trim().to_string();
        Ok(chita_core::crypto::AuthorInfo {
            name,
            email,
            timestamp: chrono::Utc::now(),
            tz_offset: 0,
        })
    } else {
        Err(crate::error::CliError::InvalidArgument {
            message: "Author must be in format 'Name <email>'".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_commit() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        crate::handlers::init::cmd_init(
            crate::cli::InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        crate::handlers::add::cmd_add(
            crate::cli::AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        let args = CommitArgs {
            message: Some("initial commit".to_string()),
            author: None,
            sign: false,
        };
        let result = cmd_commit(args, &repo_path, &config, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("commit"));
        assert!(output.contains("initial commit"));
    }
}
