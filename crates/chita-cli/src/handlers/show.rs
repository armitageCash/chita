//! show command handler

use crate::cli::{OutputFormat, ShowArgs};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Show commit, tree, or blob details
pub async fn cmd_show_async(
    args: ShowArgs,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    // Parse revision:path
    let (revision, path) = parse_revision_path(&args.target);

    if let Some(path) = path {
        let blob = repo.show_blob(&revision, &path).await?;
        let content = String::from_utf8_lossy(&blob).to_string();
        return format_output(&crate::cli::ShowOutput::Blob { content }, format);
    }

    let commit = repo.show_commit(&revision).await?;
    let cli_commit = crate::cli::CommitSummary {
        id: commit.id().to_string(),
        short_id: commit.id().to_string()[..12.min(commit.id().to_string().len())].to_string(),
        tree_id: commit.tree_id().to_string(),
        parent_ids: commit
            .parent_ids()
            .iter()
            .map(|id| id.to_string())
            .collect(),
        author: crate::cli::AuthorInfo {
            name: commit.author().name.clone(),
            email: commit.author().email.clone(),
            timestamp: commit.author().timestamp.timestamp(),
            timezone: format!("{:+05}", commit.author().tz_offset),
        },
        committer: crate::cli::AuthorInfo {
            name: commit.committer().name.clone(),
            email: commit.committer().email.clone(),
            timestamp: commit.committer().timestamp.timestamp(),
            timezone: format!("{:+05}", commit.committer().tz_offset),
        },
        message: commit.message().to_string(),
        signature: commit.signature().map(|s| crate::cli::Signature {
            algorithm: s.algorithm.to_string(),
            public_key: hex::encode(&s.public_key),
            signature: hex::encode(&s.signature),
        }),
    };

    format_output(&crate::cli::ShowOutput::Commit(cli_commit), format)
}

pub fn cmd_show(args: ShowArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    crate::handlers::block_on(cmd_show_async(args, repo_path, format))
}

fn parse_revision_path(target: &str) -> (String, Option<String>) {
    if let Some((rev, path)) = target.split_once(':') {
        (rev.to_string(), Some(path.to_string()))
    } else {
        (target.to_string(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_parse_revision_path() {
        assert_eq!(parse_revision_path("abc123"), ("abc123".to_string(), None));
        assert_eq!(
            parse_revision_path("abc123:path/to/file"),
            ("abc123".to_string(), Some("path/to/file".to_string()))
        );
        assert_eq!(
            parse_revision_path("HEAD:file.txt"),
            ("HEAD".to_string(), Some("file.txt".to_string()))
        );
    }

    #[test]
    fn test_cmd_show_commit() {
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

        let args = ShowArgs {
            target: "HEAD".to_string(),
            format: None,
        };
        let result = cmd_show(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_show_blob() {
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

        let args = ShowArgs {
            target: "HEAD:hello.txt".to_string(),
            format: None,
        };
        let result = cmd_show(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok(), "{result:?}");
        let output = result.unwrap();
        assert_eq!(output.trim(), "world");
    }
}
