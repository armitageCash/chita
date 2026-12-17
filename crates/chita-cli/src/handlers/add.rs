//! add command handler

use crate::cli::{AddArgs, OutputFormat};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Add files to staging area
pub async fn cmd_add_async(
    args: AddArgs,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    let mut added = Vec::new();
    for pathspec in &args.pathspecs {
        repo.add(pathspec).await?;
        added.push(pathspec.clone());
    }

    let msg = if added.is_empty() {
        "nothing to add".to_string()
    } else if added.len() == 1 {
        format!("added '{}'", added[0])
    } else {
        format!("added {} files", added.len())
    };

    #[derive(serde::Serialize)]
    struct AddOutput {
        message: String,
        added: Vec<String>,
    }

    let output = AddOutput {
        message: msg,
        added,
    };
    format_output(&output, format)
}

pub fn cmd_add(args: AddArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    crate::handlers::block_on(cmd_add_async(args, repo_path, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_add() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        // Init repo first
        crate::handlers::init::cmd_init(
            crate::cli::InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        // Create a file to add
        let file_path = repo_path.join("hello.txt");
        std::fs::write(&file_path, "world").unwrap();

        let args = AddArgs {
            pathspecs: vec!["hello.txt".to_string()],
        };
        let result = cmd_add(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("added"));
    }
}
