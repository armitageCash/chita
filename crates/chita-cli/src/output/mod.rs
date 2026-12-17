//! Output formatting for CLI commands

pub mod human;
pub mod json;
pub mod porcelain;

pub use crate::cli::OutputFormat;
use crate::error::Result;
use serde::Serialize;

/// Format output according to the specified format
pub fn format_output<T: Serialize>(data: &T, format: OutputFormat) -> Result<String> {
    match format {
        OutputFormat::Human => human::format_human(data),
        OutputFormat::Json => json::format_json(data),
        OutputFormat::Porcelain => porcelain::format_porcelain(data),
    }
}

/// Format human-readable output
pub fn format_human<T: Serialize>(data: &T) -> Result<String> {
    human::format_human(data)
}

/// Format JSON output
pub fn format_json<T: Serialize>(data: &T) -> Result<String> {
    json::format_json(data)
}

/// Format porcelain (machine-parseable) output
pub fn format_porcelain<T: Serialize>(data: &T) -> Result<String> {
    porcelain::format_porcelain(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{AuthorInfo, CommitSummary, Signature, StatusEntry, StatusOutput};
    

    fn sample_commit() -> CommitSummary {
        CommitSummary {
            id: "abc123def4567890abc123def4567890abc123de".to_string(),
            short_id: "abc123def456".to_string(),
            tree_id: "tree123".to_string(),
            parent_ids: vec![],
            author: AuthorInfo {
                name: "Alice".to_string(),
                email: "alice@example.com".to_string(),
                timestamp: 1704067200,
                timezone: "+0000".to_string(),
            },
            committer: AuthorInfo {
                name: "Alice".to_string(),
                email: "alice@example.com".to_string(),
                timestamp: 1704067200,
                timezone: "+0000".to_string(),
            },
            message: "Initial commit".to_string(),
            signature: Some(Signature {
                algorithm: "ed25519".to_string(),
                public_key: "z6Mk...".to_string(),
                signature: "sig...".to_string(),
            }),
        }
    }

    fn sample_status() -> StatusOutput {
        StatusOutput {
            staged: vec![StatusEntry {
                path: "a.txt".to_string(),
                index_status: 'A',
                worktree_status: ' ',
                object_id: Some("blob1".to_string()),
            }],
            unstaged: vec![StatusEntry {
                path: "b.txt".to_string(),
                index_status: ' ',
                worktree_status: 'M',
                object_id: Some("blob2".to_string()),
            }],
            untracked: vec!["c.txt".to_string()],
        }
    }

    #[test]
    fn test_format_output_dispatch() {
        let commit = sample_commit();

        let json = format_output(&commit, OutputFormat::Json).unwrap();
        assert!(json.starts_with('{'));

        let _porcelain = format_output(&commit, OutputFormat::Porcelain).unwrap();

        let human = format_output(&commit, OutputFormat::Human).unwrap();
        assert!(!human.is_empty());
    }

    #[test]
    fn test_format_output_status() {
        let status = sample_status();

        let json = format_output(&status, OutputFormat::Json).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed["staged"].is_array());
        assert!(parsed["unstaged"].is_array());
        assert!(parsed["untracked"].is_array());
    }
}
