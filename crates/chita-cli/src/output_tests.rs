#[cfg(test)]
mod tests {
    use crate::cli::{AuthorInfo, CommitSummary, LogOutput, Signature, StatusEntry, StatusOutput};
    use crate::output::{format_human, format_json, format_output, format_porcelain, OutputFormat};
    

    fn sample_commit_summary() -> CommitSummary {
        CommitSummary {
            id: "abc123def4567890abc123def4567890abc123de".to_string(),
            short_id: "abc123def456".to_string(),
            tree_id: "tree123def4567890abc123def4567890abc123de".to_string(),
            parent_ids: vec!["parent123def4567890abc123def4567890abc123de".to_string()],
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
            message: "Initial commit\n\nThis is the first commit.".to_string(),
            signature: Some(Signature {
                algorithm: "ed25519".to_string(),
                public_key: "z6Mk...".to_string(),
                signature: "sig123...".to_string(),
            }),
        }
    }

    fn sample_status_output() -> StatusOutput {
        StatusOutput {
            staged: vec![StatusEntry {
                path: "staged.txt".to_string(),
                index_status: 'A',
                worktree_status: ' ',
                object_id: Some("blob123".to_string()),
            }],
            unstaged: vec![StatusEntry {
                path: "modified.txt".to_string(),
                index_status: ' ',
                worktree_status: 'M',
                object_id: Some("blob456".to_string()),
            }],
            untracked: vec!["untracked.txt".to_string()],
        }
    }

    #[test]
    fn test_format_json_commit_summary() {
        let commit = sample_commit_summary();
        let output = format_json(&commit).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(parsed["id"], "abc123def4567890abc123def4567890abc123de");
        assert_eq!(parsed["short_id"], "abc123def456");
        assert_eq!(
            parsed["tree_id"],
            "tree123def4567890abc123def4567890abc123de"
        );
        assert_eq!(parsed["author"]["name"], "Alice");
        assert_eq!(parsed["author"]["email"], "alice@example.com");
        assert!(parsed["signature"].is_object());
    }

    #[test]
    fn test_format_json_status_output() {
        let status = sample_status_output();
        let output = format_json(&status).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(parsed["staged"].is_array());
        assert_eq!(parsed["staged"][0]["path"], "staged.txt");
        assert_eq!(parsed["staged"][0]["index_status"], "A");
        assert!(parsed["unstaged"].is_array());
        assert!(parsed["untracked"].is_array());
    }

    #[test]
    fn test_format_json_log_output() {
        let log = LogOutput {
            commits: vec![sample_commit_summary()],
        };
        let output = format_json(&log).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(parsed["commits"].is_array());
        assert_eq!(parsed["commits"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn test_format_json_consistent_ordering() {
        let commit = sample_commit_summary();
        let output1 = format_json(&commit).unwrap();
        let output2 = format_json(&commit).unwrap();
        assert_eq!(output1, output2);
    }

    #[test]
    fn test_format_porcelain_status() {
        let status = sample_status_output();
        let output = format_porcelain(&status).unwrap();

        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("A  "));
        assert!(lines[1].starts_with(" M "));
        assert!(lines[2].starts_with("?? "));
    }

    #[test]
    fn test_format_porcelain_empty() {
        let status = StatusOutput {
            staged: vec![],
            unstaged: vec![],
            untracked: vec![],
        };
        let output = format_porcelain(&status).unwrap();
        assert_eq!(output.trim(), "");
    }

    #[test]
    fn test_format_human_status() {
        let status = sample_status_output();
        let output = format_human(&status).unwrap();

        assert!(output.contains("staged.txt"));
        assert!(output.contains("modified.txt"));
        assert!(output.contains("untracked.txt"));
    }

    #[test]
    fn test_format_output_dispatch() {
        let commit = sample_commit_summary();

        let json_output = format_output(&commit, OutputFormat::Json).unwrap();
        assert!(json_output.starts_with("{"));

        let _porcelain_output = format_output(&commit, OutputFormat::Porcelain).unwrap();

        let human_output = format_output(&commit, OutputFormat::Human).unwrap();
        assert!(!human_output.is_empty());
    }

    #[test]
    fn test_json_rfc8259_compliance() {
        let commit = sample_commit_summary();
        let output = format_json(&commit).unwrap();

        let _parsed: serde_json::Value = serde_json::from_str(&output).unwrap();

        assert!(!output.contains(",\n}"));
        assert!(!output.contains(",\n]"));
    }
}
