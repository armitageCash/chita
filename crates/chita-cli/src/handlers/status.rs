//! status command handler

use crate::cli::{OutputFormat, StatusArgs};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Show working tree status
pub async fn cmd_status_async(
    args: StatusArgs,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;
    let status = repo.status().await?;

    // Convert to CLI types
    let cli_status = crate::cli::StatusOutput {
        staged: status
            .staged
            .into_iter()
            .map(|e| crate::cli::StatusEntry {
                path: e.path,
                index_status: 'A',
                worktree_status: ' ',
                object_id: Some(e.object_id.to_string()),
            })
            .collect(),
        unstaged: status
            .unstaged
            .into_iter()
            .map(|e| crate::cli::StatusEntry {
                path: match &e {
                    chita_repository::WorktreeChange::Modified { path, .. }
                    | chita_repository::WorktreeChange::Deleted { path, .. }
                    | chita_repository::WorktreeChange::TypeChange { path, .. } => path.clone(),
                },
                index_status: ' ',
                worktree_status: match e {
                    chita_repository::WorktreeChange::Deleted { .. } => 'D',
                    _ => 'M',
                },
                object_id: None,
            })
            .collect(),
        untracked: status.untracked,
    };

    // If --short or --porcelain flag is set on the command, use porcelain format
    let effective_format = if args.porcelain || (args.short && format == OutputFormat::Human) {
        OutputFormat::Porcelain
    } else {
        format
    };

    format_output(&cli_status, effective_format)
}

pub fn cmd_status(args: StatusArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    crate::handlers::block_on(cmd_status_async(args, repo_path, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_status() {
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

        let args = StatusArgs {
            short: false,
            porcelain: false,
        };
        let result = cmd_status(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("working tree clean") || output.contains("nothing to commit"));
    }

    #[test]
    fn test_cmd_status_short() {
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

        let args = StatusArgs {
            short: true,
            porcelain: false,
        };
        let result = cmd_status(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
    }
}
