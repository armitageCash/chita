//! branch command handler

use crate::cli::{BranchCommand, OutputFormat};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// List/create/delete branches.
pub async fn cmd_branch_async(
    command: Option<BranchCommand>,
    repo_path: &Path,
    format: OutputFormat,
) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    match command.unwrap_or(BranchCommand::List) {
        BranchCommand::List => {
            let branches = repo.list_branches().await?;
            #[derive(serde::Serialize)]
            struct BranchOut { name: String, target_commit: String, is_current: bool }
            #[derive(serde::Serialize)]
            struct Out { branches: Vec<BranchOut> }
            let out = Out {
                branches: branches
                    .into_iter()
                    .map(|b| BranchOut {
                        name: b.name,
                        target_commit: b.target_commit.to_hex(),
                        is_current: b.is_current,
                    })
                    .collect(),
            };
            format_output(&out, format)
        }
        BranchCommand::Create { name, from } => {
            let target = match from.as_deref() {
                Some(rev) => {
                    let commit = repo.show_commit(rev).await?;
                    Some(commit.id())
                }
                None => None,
            };
            repo.create_branch(&name, target).await?;
            #[derive(serde::Serialize)]
            struct Out { message: String, name: String }
            format_output(&Out { message: format!("Created branch '{}'", name), name }, format)
        }
        BranchCommand::Delete { name, force } => {
            repo.delete_branch(&name, force).await?;
            #[derive(serde::Serialize)]
            struct Out { message: String, name: String }
            format_output(&Out { message: format!("Deleted branch '{}'", name), name }, format)
        }
    }
}
