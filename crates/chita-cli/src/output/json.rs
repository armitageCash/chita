//! JSON output formatting

use crate::error::Result;
use serde::Serialize;

/// Format data as JSON with consistent ordering
pub fn format_json<T: Serialize>(data: &T) -> Result<String> {
    // Use serde_json with pretty printing for consistent output
    // The derive(Serialize) will maintain field order as defined in structs
    Ok(serde_json::to_string_pretty(data)?)
}

/// Format data as compact JSON (for scripting)
pub fn format_json_compact<T: Serialize>(data: &T) -> Result<String> {
    Ok(serde_json::to_string(data)?)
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
    fn test_format_json_commit() {
        let commit = sample_commit();
        let output = format_json(&commit).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(parsed["id"], "abc123def4567890abc123def4567890abc123de");
        assert_eq!(parsed["short_id"], "abc123def456");
        assert_eq!(parsed["tree_id"], "tree123");
        assert_eq!(parsed["parent_ids"][0], "parent123");
        assert_eq!(parsed["author"]["name"], "Alice");
        assert_eq!(parsed["author"]["email"], "alice@example.com");
        assert_eq!(parsed["message"], "Initial commit");
        assert!(parsed["signature"].is_object());
    }

    #[test]
    fn test_format_json_status() {
        let status = sample_status();
        let output = format_json(&status).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(parsed["staged"].is_array());
        assert_eq!(parsed["staged"][0]["path"], "a.txt");
        assert_eq!(parsed["staged"][0]["index_status"], "A");
        assert!(parsed["unstaged"].is_array());
        assert_eq!(parsed["unstaged"][0]["worktree_status"], "M");
        assert!(parsed["untracked"].is_array());
        assert_eq!(parsed["untracked"][0], "c.txt");
    }

    #[test]
    fn test_format_json_log() {
        let log = LogOutput {
            commits: vec![sample_commit()],
        };
        let output = format_json(&log).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(parsed["commits"].is_array());
        assert_eq!(parsed["commits"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn test_json_consistent_ordering() {
        let commit = sample_commit();
        let output1 = format_json(&commit).unwrap();
        let output2 = format_json(&commit).unwrap();
        assert_eq!(output1, output2);
    }

    #[test]
    fn test_json_rfc8259_compliance() {
        let commit = sample_commit();
        let output = format_json(&commit).unwrap();

        // Should parse without error
        let _: serde_json::Value = serde_json::from_str(&output).unwrap();

        // No trailing commas
        assert!(!output.contains(",\n}"));
        assert!(!output.contains(",\n]"));
        assert!(!output.contains(", }"));
        assert!(!output.contains(", ]"));
    }
}
