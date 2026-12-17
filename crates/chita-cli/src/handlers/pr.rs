//! pull request command handler

use crate::cli::{OutputFormat, PrCommand};
use crate::config_loader::ChitaConfig;
use crate::error::{CliError, Result};
use crate::output::format_output;
use chita_pr::{NewPullRequest, PullRequest, PullRequestStore};
use std::path::Path;

/// Create or list pull requests for a repository.
pub fn cmd_pr(
    cmd: PrCommand,
    repo_path: &Path,
    config: &ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let store = PullRequestStore::from_repo(repo_path);

    match cmd {
        PrCommand::Create {
            title,
            source,
            target,
            description,
        } => {
            let author = config
                .identity
                .default_identity
                .clone()
                .or_else(|| config.user.name.clone())
                .unwrap_or_else(|| "unknown".to_string());

            let pull_request = store
                .create(NewPullRequest {
                    title,
                    description,
                    source_branch: source,
                    target_branch: target,
                    author,
                    assignee: None,
                })
                .map_err(pr_error)?;

            #[derive(serde::Serialize)]
            struct CreateOutput {
                message: String,
                id: String,
                title: String,
                source_branch: String,
                target_branch: String,
            }

            let output = CreateOutput {
                message: format!(
                    "Opened pull request {} ({} -> {})",
                    pull_request.id, pull_request.source_branch, pull_request.target_branch
                ),
                id: pull_request.id,
                title: pull_request.title,
                source_branch: pull_request.source_branch,
                target_branch: pull_request.target_branch,
            };

            format_output(&output, format)
        }

        PrCommand::List => {
            let pull_requests = store.list().map_err(pr_error)?;

            #[derive(serde::Serialize)]
            struct ListOutput {
                pull_requests: Vec<PullRequest>,
            }

            format_output(
                &ListOutput {
                    pull_requests,
                },
                format,
            )
        }
    }
}

fn pr_error(error: chita_pr::PrError) -> CliError {
    CliError::Generic {
        message: format!("pull request error: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::OutputFormat;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn repository_with_chita_dir() -> (TempDir, PathBuf) {
        let temp = TempDir::new().unwrap();
        let repo_path = temp.path().to_path_buf();
        std::fs::create_dir_all(repo_path.join(".chita")).unwrap();
        (temp, repo_path)
    }

    #[test]
    fn create_then_list() {
        let (_temp, repo_path) = repository_with_chita_dir();
        let config = ChitaConfig::default();

        let created = cmd_pr(
            PrCommand::Create {
                title: "Demo PR".to_string(),
                source: "feat/demo".to_string(),
                target: "main".to_string(),
                description: "desc".to_string(),
            },
            &repo_path,
            &config,
            OutputFormat::Json,
        )
        .unwrap();
        assert!(created.contains("Demo PR"));

        let listed = cmd_pr(PrCommand::List, &repo_path, &config, OutputFormat::Json).unwrap();
        assert!(listed.contains("feat/demo"));
        assert!(listed.contains("unknown"));
    }

    #[test]
    fn create_rejects_empty_title() {
        let (_temp, repo_path) = repository_with_chita_dir();
        let config = ChitaConfig::default();

        let result = cmd_pr(
            PrCommand::Create {
                title: "  ".to_string(),
                source: "feat/demo".to_string(),
                target: "main".to_string(),
                description: String::new(),
            },
            &repo_path,
            &config,
            OutputFormat::Json,
        );
        assert!(result.is_err());
    }
}
