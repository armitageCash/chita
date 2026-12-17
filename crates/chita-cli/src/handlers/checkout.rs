//! checkout command handler

use crate::cli::{CheckoutArgs, OutputFormat};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Switch branches or detach HEAD.
pub async fn cmd_checkout_async(
    args: CheckoutArgs,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;
    let result = repo.checkout(&args.target, args.force).await?;

    #[derive(serde::Serialize)]
    struct Out {
        message: String,
        target: String,
        commit_id: String,
        detached: bool,
    }

    let message = if result.detached {
        format!("HEAD is now at {} (detached)", &result.commit_id[..12.min(result.commit_id.len())])
    } else {
        format!("Switched to branch '{}'", result.target)
    };

    format_output(
        &Out {
            message,
            target: result.target,
            commit_id: result.commit_id,
            detached: result.detached,
        },
        format,
    )
}
