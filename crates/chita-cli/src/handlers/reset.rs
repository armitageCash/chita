//! reset command handler

use crate::cli::{OutputFormat, ResetArgs};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

pub async fn cmd_reset_async(args: ResetArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;
    let mode = if args.soft {
        chita_repository::ResetMode::Soft
    } else if args.hard {
        chita_repository::ResetMode::Hard
    } else {
        chita_repository::ResetMode::Mixed
    };

    let result = repo.reset(&args.target, mode).await?;

    #[derive(serde::Serialize)]
    struct Out {
        message: String,
        target: String,
        commit_id: String,
        mode: String,
    }

    let short = &result.commit_id[..12.min(result.commit_id.len())];
    let message = match result.mode.as_str() {
        "soft" => format!("HEAD moved to {} (soft)", short),
        "hard" => format!("HEAD moved to {} (hard, index and worktree updated)", short),
        _ => format!("HEAD moved to {} (mixed, index reset)", short),
    };

    format_output(
        &Out {
            message,
            target: result.target,
            commit_id: result.commit_id,
            mode: result.mode,
        },
        format,
    )
}
