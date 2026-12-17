//! Porcelain (machine-parseable) output formatting

use crate::cli::{CommitSummary, LogOutput, StatusEntry, StatusOutput};
use crate::error::Result;
use serde::Serialize;

/// Format data as porcelain (stable, machine-parseable) output
pub fn format_porcelain<T: Serialize>(data: &T) -> Result<String> {
    // Try to downcast to known types
    if let Some(status) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<StatusOutput>(v).ok())
    {
        return Ok(format_status_porcelain(&status));
    }

    if let Some(commit) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<CommitSummary>(v).ok())
    {
        return Ok(format_commit_porcelain(&commit));
    }

    if let Some(log) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<LogOutput>(v).ok())
    {
        return Ok(format_log_porcelain(&log));
    }

    // Fallback: empty for unknown types
    Ok(String::new())
}

/// Format status in porcelain format (similar to git status --porcelain=v1)
/// Format: XY PATH
/// X = index status, Y = worktree status
/// Status codes: A=added, M=modified, D=deleted, R=renamed, C=copied, ?=untracked
fn format_status_porcelain(status: &StatusOutput) -> String {
    let mut lines = Vec::new();

    // Staged changes (index status)
    for entry in &status.staged {
        let index_char = entry.index_status;
        let worktree_char = if entry.worktree_status == ' ' {
            ' '
        } else {
            entry.worktree_status
        };
        lines.push(format!("{}{} {}", index_char, worktree_char, entry.path));
    }

    // Unstaged changes (worktree status only)
    for entry in &status.unstaged {
        lines.push(format!(" {} {}", entry.worktree_char(), entry.path));
    }

    // Untracked files
    for path in &status.untracked {
        lines.push(format!("?? {}", path));
    }

    lines.join("\n")
}

trait WorktreeChar {
    fn worktree_char(&self) -> char;
}

impl WorktreeChar for StatusEntry {
    fn worktree_char(&self) -> char {
        self.worktree_status
    }
}

/// Format commit in porcelain format
/// Format: commit <full-id>\n<header fields>\n\n<message>
fn format_commit_porcelain(commit: &CommitSummary) -> String {
    let mut output = String::new();

    output.push_str(&format!("commit {}\n", commit.id));
    output.push_str(&format!("tree {}\n", commit.tree_id));

    for parent in &commit.parent_ids {
        output.push_str(&format!("parent {}\n", parent));
    }

    output.push_str(&format!(
        "author {} <{}>\n",
        commit.author.name, commit.author.email
    ));
    output.push_str(&format!(
        "committer {} <{}>\n",
        commit.committer.name, commit.committer.email
    ));

    if let Some(sig) = &commit.signature {
        output.push_str(&format!("signature {} {}\n", sig.algorithm, sig.public_key));
    }

    output.push('\n');
    output.push_str(&commit.message);
    output.push('\n');

    output
}

/// Format log in porcelain format (one commit per section)
fn format_log_porcelain(log: &LogOutput) -> String {
    log.commits
        .iter()
        .map(format_commit_porcelain)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{AuthorInfo, CommitSummary, LogOutput, Signature, StatusEntry, StatusOutput};

    fn sample_commit() -> CommitSummary {
        CommitSummary {
            id: "abc123def4567890abc123def4567890abc123de".to_string(),
            short_id: "abc123def456".to_string(),
            tree_id: "tree123".to_string(),
            parent_ids: vec!["parent123".to_string()],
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
            message: "Initial commit\n\nBody".to_string(),
            signature: Some(Signature {
                algorithm: "ed25519".to_string(),
                public_key: "z6Mk...".to_string(),
                signature: "sig...".to_string(),
            }),
        }
    }

    fn sample_status() -> StatusOutput {
        StatusOutput {
            staged: vec![
                StatusEntry {
                    path: "staged_new.txt".to_string(),
                    index_status: 'A',
                    worktree_status: ' ',
                    object_id: Some("blob1".to_string()),
                },
                StatusEntry {
                    path: "staged_mod.txt".to_string(),
                    index_status: 'M',
                    worktree_status: ' ',
                    object_id: Some("blob2".to_string()),
                },
            ],
            unstaged: vec![
                StatusEntry {
                    path: "unstaged_mod.txt".to_string(),
                    index_status: ' ',
                    worktree_status: 'M',
                    object_id: Some("blob3".to_string()),
                },
                StatusEntry {
                    path: "unstaged_del.txt".to_string(),
                    index_status: ' ',
                    worktree_status: 'D',
                    object_id: None,
                },
            ],
            untracked: vec!["untracked.txt".to_string()],
        }
    }

    #[test]
    fn test_format_status_porcelain() {
        let status = sample_status();
        let output = format_status_porcelain(&status);

        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 5);

        // Staged entries
        assert!(lines[0].starts_with("A  "));
        assert!(lines[0].contains("staged_new.txt"));
        assert!(lines[1].starts_with("M  "));
        assert!(lines[1].contains("staged_mod.txt"));

        // Unstaged entries
        assert!(lines[2].starts_with(" M "));
        assert!(lines[2].contains("unstaged_mod.txt"));
        assert!(lines[3].starts_with(" D "));
        assert!(lines[3].contains("unstaged_del.txt"));

        // Untracked
        assert!(lines[4].starts_with("?? "));
        assert!(lines[4].contains("untracked.txt"));
    }

    #[test]
    fn test_format_status_porcelain_empty() {
        let status = StatusOutput {
            staged: vec![],
            unstaged: vec![],
            untracked: vec![],
        };
        let output = format_status_porcelain(&status);
        assert_eq!(output, "");
    }

    #[test]
    fn test_format_commit_porcelain() {
        let commit = sample_commit();
        let output = format_commit_porcelain(&commit);

        assert!(output.starts_with("commit abc123def4567890abc123def4567890abc123de\n"));
        assert!(output.contains("tree tree123\n"));
        assert!(output.contains("parent parent123\n"));
        assert!(output.contains("author Alice <alice@example.com>\n"));
        assert!(output.contains("committer Alice <alice@example.com>\n"));
        assert!(output.contains("signature ed25519 z6Mk...\n"));
        assert!(output.contains("Initial commit\n\nBody"));
    }

    #[test]
    fn test_format_log_porcelain() {
        let log = LogOutput {
            commits: vec![sample_commit(), sample_commit()],
        };
        let output = format_log_porcelain(&log);

        assert_eq!(output.matches("commit ").count(), 2);
    }
}
