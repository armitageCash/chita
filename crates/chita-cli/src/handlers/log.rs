//! log command handler

use crate::cli::{LogArgs, OutputFormat};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Show commit history
pub async fn cmd_log_async(
    args: LogArgs,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    let commits = repo
        .log(
            args.limit,
            args.since.as_deref(),
            args.until.as_deref(),
            args.revision_range.as_deref(),
        )
        .await?;

    // Convert to CLI types
    let cli_log = crate::cli::LogOutput {
        commits: commits
            .into_iter()
            .map(|c| crate::cli::CommitSummary {
                id: c.id().to_string(),
                short_id: c.id().to_string()[..12.min(c.id().to_string().len())].to_string(),
                tree_id: c.tree_id().to_string(),
                parent_ids: c.parent_ids().iter().map(|id| id.to_string()).collect(),
                author: crate::cli::AuthorInfo {
                    name: c.author().name.clone(),
                    email: c.author().email.clone(),
                    timestamp: c.author().timestamp.timestamp(),
                    timezone: format!("{:+05}", c.author().tz_offset),
                },
                committer: crate::cli::AuthorInfo {
                    name: c.committer().name.clone(),
                    email: c.committer().email.clone(),
                    timestamp: c.committer().timestamp.timestamp(),
                    timezone: format!("{:+05}", c.committer().tz_offset),
                },
                message: c.message().to_string(),
                signature: c.signature().map(|s| crate::cli::Signature {
                    algorithm: s.algorithm.to_string(),
                    public_key: hex::encode(&s.public_key),
                    signature: hex::encode(&s.signature),
                }),
            })
            .collect(),
    };

    // If --oneline flag is set, we could modify format, but for now just use the given format
    format_output(&cli_log, format)
}

pub fn cmd_log(args: LogArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    crate::handlers::block_on(cmd_log_async(args, repo_path, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_log() {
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

        let config = crate::config_loader::ChitaConfig::default();
        crate::handlers::commit::cmd_commit(
            crate::cli::CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        let args = LogArgs {
            oneline: false,
            graph: false,
            limit: None,
            since: None,
            until: None,
            revision_range: None,
        };
        let result = cmd_log(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("commit 1"));
    }

    #[test]
    fn test_cmd_log_oneline() {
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

        let config = crate::config_loader::ChitaConfig::default();
        crate::handlers::commit::cmd_commit(
            crate::cli::CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        let args = LogArgs {
            oneline: true,
            graph: false,
            limit: Some(5),
            since: None,
            until: None,
            revision_range: None,
        };
        let result = cmd_log(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
    }
}
