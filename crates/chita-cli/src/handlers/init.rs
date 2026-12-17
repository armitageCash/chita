//! init command handler

use crate::cli::{InitArgs, OutputFormat};
use crate::error::Result;
use crate::output::format_output;

/// Initialize a new repository
pub async fn cmd_init_async(args: InitArgs, format: OutputFormat) -> Result<String> {
    let repo_path = match args.path {
        Some(path) => path,
        None => std::env::current_dir().map_err(|source| crate::error::CliError::IoError {
            path: std::path::PathBuf::from("."),
            source,
        })?,
    };

    if args.bare {
        return Err(crate::error::CliError::InvalidArgument {
            message: "bare repositories are not supported yet".to_string(),
        });
    }

    chita_repository::Repository::init(&repo_path, chita_core::config::ChitaConfig::default())
        .await?;

    let msg = if args.bare {
        format!(
            "Initialized empty bare Chita repository in {}",
            repo_path.display()
        )
    } else {
        format!("Initialized empty Chita repository in .chita/")
    };

    // Format output
    #[derive(serde::Serialize)]
    struct InitOutput {
        message: String,
        path: String,
        bare: bool,
    }

    let output = InitOutput {
        message: msg.clone(),
        path: repo_path.to_string_lossy().to_string(),
        bare: args.bare,
    };

    format_output(&output, format)
}

pub fn cmd_init(args: InitArgs, format: OutputFormat) -> Result<String> {
    crate::handlers::block_on(cmd_init_async(args, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_init() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");

        let args = InitArgs {
            path: Some(repo_path.clone()),
            bare: false,
        };
        let result = cmd_init(args, OutputFormat::Human);
        assert!(result.is_ok());
        assert!(result
            .unwrap()
            .contains("Initialized empty Chita repository"));

        assert!(repo_path.join(".chita").exists());
    }

    #[test]
    fn test_cmd_init_bare() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("bare_repo");

        let args = InitArgs {
            path: Some(repo_path.clone()),
            bare: true,
        };
        let result = cmd_init(args, OutputFormat::Human);
        assert!(result.is_err());
        assert!(!repo_path.exists());
    }
}
