//! issue command handler

use crate::cli::{IssueCommand, OutputFormat};
use crate::config_loader::ChitaConfig;
use crate::error::{CliError, Result};
use crate::output::format_output;
use chita_issue::{Issue, IssueStore, NewIssue};
use std::path::Path;

/// Create or list issues for a repository.
pub fn cmd_issue(
    cmd: IssueCommand,
    repo_path: &Path,
    config: &ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let store = IssueStore::from_repo(repo_path);

    match cmd {
        IssueCommand::Create { title, body, label, assignee } => {
            let author = config
                .identity
                .default_identity
                .clone()
                .or_else(|| config.user.name.clone())
                .unwrap_or_else(|| "unknown".to_string());

            let issue = store
                .create(NewIssue {
                    title,
                    body,
                    author,
                    assignee,
                    labels: label,
                })
                .map_err(issue_error)?;

            #[derive(serde::Serialize)]
            struct CreateOutput {
                message: String,
                id: String,
                title: String,
                status: String,
                assignee: Option<String>,
                labels: Vec<String>,
            }

            let output = CreateOutput {
                message: format!("Opened issue {} ({})", issue.id, issue.title),
                id: issue.id,
                title: issue.title,
                status: format!("{:?}", issue.status).to_lowercase(),
                assignee: issue.assignee,
                labels: issue.labels,
            };
            format_output(&output, format)
        }

        IssueCommand::List => {
            let issues = store.list().map_err(issue_error)?;

            #[derive(serde::Serialize)]
            struct ListOutput {
                issues: Vec<Issue>,
            }

            format_output(&ListOutput { issues }, format)
        }

        IssueCommand::Show { id } => {
            let issue = store.get(&id).map_err(issue_error)?;
            format_output(&issue, format)
        }

        IssueCommand::Edit { id, title, body } => {
            let issue = store.update(&id, title, body).map_err(issue_error)?;
            format_output(&issue, format)
        }

        IssueCommand::Assign { id, assignee } => {
            let assignee = assignee.and_then(|v| { let t=v.trim().to_string(); if t.is_empty(){None}else{Some(t)} });
            let issue = store.set_assignee(&id, assignee).map_err(issue_error)?;
            format_output(&issue, format)
        }

        IssueCommand::Label { id, labels } => {
            let issue = store.set_labels(&id, labels).map_err(issue_error)?;
            format_output(&issue, format)
        }

        IssueCommand::Close { id } => {
            let issue = store.close(&id).map_err(issue_error)?;
            format_output(&issue, format)
        }

        IssueCommand::Reopen { id } => {
            let issue = store.reopen(&id).map_err(issue_error)?;
            format_output(&issue, format)
        }
    }
}

fn issue_error(error: chita_issue::IssueError) -> CliError {
    CliError::Generic {
        message: format!("issue error: {error}"),
    }
}
