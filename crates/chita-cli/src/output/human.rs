//! Human-readable output formatting

use crate::cli::{CommitSummary, LogOutput, ShowOutput, StatusOutput};
use crate::error::Result;
use colored::Colorize;
use serde::Serialize;

/// Format data as human-readable output
pub fn format_human<T: Serialize>(data: &T) -> Result<String> {
    // Try to downcast to known types
    if let Some(commit) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<CommitSummary>(v).ok())
    {
        return Ok(format_commit_human(&commit));
    }

    if let Some(status) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<StatusOutput>(v).ok())
    {
        return Ok(format_status_human(&status));
    }

    if let Some(log) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<LogOutput>(v).ok())
    {
        return Ok(format_log_human(&log));
    }

    if let Some(show) = serde_json::to_value(data)
        .ok()
        .and_then(|v| serde_json::from_value::<ShowOutput>(v).ok())
    {
        return Ok(format_show_human(&show));
    }

    // Fallback: pretty print JSON
    let json = serde_json::to_string_pretty(data)?;
    Ok(json)
}

fn format_commit_human(commit: &CommitSummary) -> String {
    let mut output = String::new();

    // Header
    output.push_str(&format!("commit {}\n", commit.id.bright_yellow()));
    output.push_str(&format!("tree   {}\n", commit.tree_id));

    for parent in &commit.parent_ids {
        output.push_str(&format!("parent {}\n", parent));
    }

    output.push_str(&format!(
        "author {} <{}>\n",
        commit.author.name, commit.author.email
    ));
    output.push_str(&format!(
        "date   {}\n",
        format_timestamp(commit.author.timestamp, &commit.author.timezone)
    ));

    if let Some(sig) = &commit.signature {
        output.push_str(&format!(
            "signed {} {}\n",
            sig.algorithm,
            sig.public_key.bright_cyan()
        ));
    }

    output.push('\n');

    // Message with indentation
    for line in commit.message.lines() {
        output.push_str(&format!("    {}\n", line));
    }

    output
}

fn format_status_human(status: &StatusOutput) -> String {
    let mut output = String::new();

    if status.staged.is_empty() && status.unstaged.is_empty() && status.untracked.is_empty() {
        return "nothing to commit, working tree clean\n".to_string();
    }

    if !status.staged.is_empty() {
        output.push_str(&"Changes to be committed:\n".bright_green().to_string());
        output.push_str(&"  (use \"chita restore --staged <file>...\" to unstage)\n\n".to_string());

        for entry in &status.staged {
            let status_char = match entry.index_status {
                'A' => "new file:".bright_green(),
                'M' => "modified:".bright_green(),
                'D' => "deleted:".bright_red(),
                'R' => "renamed:".bright_yellow(),
                'C' => "copied:".bright_yellow(),
                _ => entry.index_status.to_string().normal(),
            };
            output.push_str(&format!("  {}   {}\n", status_char, entry.path));
        }
        output.push('\n');
    }

    if !status.unstaged.is_empty() {
        output.push_str(&"Changes not staged for commit:\n".bright_red().to_string());
        output.push_str(
            &"  (use \"chita add <file>...\" to update what will be committed)\n".to_string(),
        );
        output.push_str(
            &"  (use \"chita restore <file>...\" to discard changes in working directory)\n\n"
                .to_string(),
        );

        for entry in &status.unstaged {
            let status_char = match entry.worktree_status {
                'M' => "modified:".bright_red(),
                'D' => "deleted:".bright_red(),
                '?' => "untracked:".bright_red(),
                _ => entry.worktree_status.to_string().normal(),
            };
            output.push_str(&format!("  {}   {}\n", status_char, entry.path));
        }
        output.push('\n');
    }

    if !status.untracked.is_empty() {
        output.push_str(&"Untracked files:\n".bright_red().to_string());
        output.push_str(
            &"  (use \"chita add <file>...\" to include in what will be committed)\n\n".to_string(),
        );

        for path in &status.untracked {
            output.push_str(&format!("  {}   {}\n", "untracked:".bright_red(), path));
        }
        output.push('\n');
    }

    output
}

fn format_log_human(log: &LogOutput) -> String {
    let mut output = String::new();

    for commit in &log.commits {
        output.push_str(&format_commit_oneline(commit));
        output.push('\n');
    }

    output
}

fn format_commit_oneline(commit: &CommitSummary) -> String {
    let short_id = &commit.short_id;
    let subject = commit.message.lines().next().unwrap_or("");
    let author = &commit.author.name;

    format!(
        "{} {} ({})",
        short_id.bright_yellow(),
        subject,
        author.bright_cyan()
    )
}

fn format_show_human(show: &ShowOutput) -> String {
    match show {
        ShowOutput::Commit(commit) => format_commit_human(commit),
        ShowOutput::Tree { entries } => {
            let mut output = String::new();
            for entry in entries {
                let mode_str = format_mode(entry.mode);
                output.push_str(&format!(
                    "{} {} {}\t{}\n",
                    mode_str, entry.object_type, entry.id, entry.path
                ));
            }
            output
        }
        ShowOutput::Blob { content } => content.clone(),
    }
}

fn format_timestamp(timestamp: i64, timezone: &str) -> String {
    use chrono::{TimeZone, Utc};
    let dt = Utc.timestamp_opt(timestamp, 0).single().unwrap_or_default();
    format!("{} {}", dt.format("%a %b %d %H:%M:%S %Y"), timezone)
}

fn format_mode(mode: u32) -> String {
    // Convert file mode to string like git (100644, 100755, 040000, 120000, 160000)
    format!("{:06o}", mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{
        AuthorInfo, CommitSummary, Signature, StatusEntry, StatusOutput,
    };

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
    fn test_format_commit_human() {
        let commit = sample_commit();
        let output = format_commit_human(&commit);

        assert!(output.contains("commit abc123def4567890abc123def4567890abc123de"));
        assert!(output.contains("tree   tree123"));
        assert!(output.contains("parent parent123"));
        assert!(output.contains("author Alice <alice@example.com>"));
        assert!(output.contains("signed ed25519"));
        assert!(output.contains("Initial commit"));
        assert!(output.contains("Body"));
    }

    #[test]
    fn test_format_status_human() {
        let status = sample_status();
        let output = format_status_human(&status);

        assert!(output.contains("Changes to be committed"));
        assert!(output.contains("new file:"));
        assert!(output.contains("a.txt"));
        assert!(output.contains("Changes not staged for commit"));
        assert!(output.contains("modified:"));
        assert!(output.contains("b.txt"));
        assert!(output.contains("Untracked files"));
        assert!(output.contains("untracked:"));
        assert!(output.contains("c.txt"));
    }

    #[test]
    fn test_format_status_human_clean() {
        let status = StatusOutput {
            staged: vec![],
            unstaged: vec![],
            untracked: vec![],
        };
        let output = format_status_human(&status);
        assert_eq!(output, "nothing to commit, working tree clean\n");
    }
}
