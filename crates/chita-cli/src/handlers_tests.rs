#[cfg(test)]
mod tests {
    use crate::cli::{
        AddArgs, CommitArgs, CompletionArgs, ConfigCommand, IdentityCommand, InitArgs, LogArgs,
        Shell, ShowArgs, StatusArgs,
    };
    use crate::config_loader::ChitaConfig;
    use crate::handlers::{
        cmd_add, cmd_commit, cmd_completion, cmd_config, cmd_identity, cmd_init, cmd_log, cmd_show,
        cmd_status,
    };
    use crate::output::OutputFormat;
    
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
        assert!(repo_path.join(".chita").join("config.toml").exists());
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
        assert!(!repo_path.join(".chita").exists()); // Bare repo doesn't have .chita subdir
    }

    #[test]
    fn test_cmd_add() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        // Init repo first
        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        // Create a file to add
        let file_path = repo_path.join("hello.txt");
        std::fs::write(&file_path, "world").unwrap();

        let args = AddArgs {
            pathspecs: vec!["hello.txt".to_string()],
        };
        let result = cmd_add(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("added"));
    }

    #[test]
    fn test_cmd_commit() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        // Init repo
        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        // Create file and add
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        // Commit
        let config = ChitaConfig::default();
        let args = CommitArgs {
            message: Some("initial commit".to_string()),
            author: None,
            sign: false,
        };
        let result = cmd_commit(args, &repo_path, &config, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("commit"));
        assert!(output.contains("initial commit"));
    }

    #[test]
    fn test_cmd_commit_with_sign() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        let args = CommitArgs {
            message: Some("signed commit".to_string()),
            author: None,
            sign: true,
        };
        let result = cmd_commit(args, &repo_path, &config, OutputFormat::Human);
        assert!(result.is_err());
    }

    #[test]
    fn test_cmd_status() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        let args = StatusArgs {
            short: false,
            porcelain: false,
        };
        let result = cmd_status(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("working tree clean") || output.contains("nothing to commit"));
    }

    #[test]
    fn test_cmd_status_short() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        let args = StatusArgs {
            short: true,
            porcelain: false,
        };
        let result = cmd_status(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_log() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        cmd_commit(
            CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        let args = LogArgs {
            oneline: false,
            graph: false,
            limit: None,
            since: None,
            until: None,
            revision_range: None,
        };
        let result = cmd_log(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("commit 1"));
    }

    #[test]
    fn test_cmd_log_oneline() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        cmd_commit(
            CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        let args = LogArgs {
            oneline: true,
            graph: false,
            limit: Some(5),
            since: None,
            until: None,
            revision_range: None,
        };
        let result = cmd_log(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        // Oneline should be compact
        assert!(output.lines().count() <= 5);
    }

    #[test]
    fn test_cmd_show_commit() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        let _commit_output = cmd_commit(
            CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        // Extract commit ID from output (this is implementation dependent)
        // For now just test that show doesn't error
        let args = ShowArgs {
            target: "HEAD".to_string(),
            format: None,
        };
        let result = cmd_show(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_show_blob() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();
        std::fs::write(repo_path.join("hello.txt"), "world").unwrap();
        cmd_add(
            AddArgs {
                pathspecs: vec!["hello.txt".to_string()],
            },
            &repo_path,
            OutputFormat::Human,
        )
        .unwrap();

        let config = ChitaConfig::default();
        cmd_commit(
            CommitArgs {
                message: Some("commit 1".to_string()),
                author: None,
                sign: false,
            },
            &repo_path,
            &config,
            OutputFormat::Human,
        )
        .unwrap();

        let args = ShowArgs {
            target: "HEAD:hello.txt".to_string(),
            format: None,
        };
        let result = cmd_show(args, &repo_path, OutputFormat::Human);
        assert!(result.is_ok(), "{result:?}");
        let output = result.unwrap();
        assert_eq!(output.trim(), "world");
    }

    #[test]
    fn test_cmd_identity_generate() {
        let config = ChitaConfig::default();
        let name = format!(
            "test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let args = IdentityCommand::Generate {
            name: Some(name),
            passphrase: Some("passphrase".to_string()),
        };
        let mut config = config;
        let result = cmd_identity(args, &mut config, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("did:key:")); // PeerId format
    }

    #[test]
    fn test_cmd_identity_list() {
        let config = ChitaConfig::default();
        let args = IdentityCommand::List;
        let mut config = config;
        let result = cmd_identity(args, &mut config, OutputFormat::Human);
        assert!(result.is_ok());
    }

    #[test]
    fn test_cmd_config_get_set() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        cmd_init(
            InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        let mut config = ChitaConfig::default();

        // Set global
        let set_args = ConfigCommand::Set {
            key: "user.name".to_string(),
            value: "Alice".to_string(),
            global: true,
            local: false,
        };
        let result = cmd_config(set_args, &repo_path, &mut config, OutputFormat::Human);
        assert!(result.is_ok());

        // Get global
        let get_args = ConfigCommand::Get {
            key: "user.name".to_string(),
            global: true,
            local: false,
        };
        let result = cmd_config(get_args, &repo_path, &mut config, OutputFormat::Human);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().trim(), "Alice");
    }

    #[test]
    fn test_cmd_completion() {
        let args = CompletionArgs { shell: Shell::Bash };
        let result = cmd_completion(args);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("chita"));
        assert!(output.contains("chita"));

        let args = CompletionArgs { shell: Shell::Zsh };
        let result = cmd_completion(args);
        assert!(result.is_ok());

        let args = CompletionArgs { shell: Shell::Fish };
        let result = cmd_completion(args);
        assert!(result.is_ok());

        let args = CompletionArgs {
            shell: Shell::PowerShell,
        };
        let result = cmd_completion(args);
        assert!(result.is_ok());

        let args = CompletionArgs {
            shell: Shell::Elvish,
        };
        let result = cmd_completion(args);
        assert!(result.is_ok());
    }
}
