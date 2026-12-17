#[cfg(test)]
mod tests {
    use crate::cli::{
        Cli, Command, ConfigCommand, DashboardCli,
        IdentityCommand, NetworkCommand, Shell,
    };
    use clap::{CommandFactory, Parser};
    use std::path::PathBuf;

    #[test]
    fn test_cli_parse_init() {
        let cli = Cli::try_parse_from(["chita", "init"]).unwrap();
        assert!(matches!(cli.command, Command::Init(_)));

        let cli = Cli::try_parse_from(["chita", "init", "--path", "/tmp/repo"]).unwrap();
        match cli.command {
            Command::Init(args) => assert_eq!(args.path, Some(PathBuf::from("/tmp/repo"))),
            _ => panic!("Expected Init"),
        }

        let cli = Cli::try_parse_from(["chita", "init", "--bare"]).unwrap();
        match cli.command {
            Command::Init(args) => assert!(args.bare),
            _ => panic!("Expected Init"),
        }
    }

    #[test]
    fn test_cli_parse_add() {
        let cli = Cli::try_parse_from(["chita", "add", "file.txt"]).unwrap();
        match cli.command {
            Command::Add(args) => assert_eq!(args.pathspecs, vec!["file.txt"]),
            _ => panic!("Expected Add"),
        }

        let cli = Cli::try_parse_from(["chita", "add", "file1.txt", "file2.txt", "dir/"]).unwrap();
        match cli.command {
            Command::Add(args) => {
                assert_eq!(args.pathspecs, vec!["file1.txt", "file2.txt", "dir/"])
            }
            _ => panic!("Expected Add"),
        }
    }

    #[test]
    fn test_cli_parse_network_connect() {
        let cli = Cli::try_parse_from(["chita", "network", "connect"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Network {
                command: NetworkCommand::Connect
            }
        ));
    }

    #[test]
    fn test_cli_parse_dashboard_without_subcommand() {
        let cli = DashboardCli::try_parse_from(["chita", "--dashboard"]).unwrap();
        assert!(cli.dashboard);
        assert_eq!(cli.repo, None);

        let cli =
            DashboardCli::try_parse_from(["chita", "--dashboard", "--repo", "C:\\work\\todo-api"])
                .unwrap();
        assert!(cli.dashboard);
        assert_eq!(cli.repo, Some(PathBuf::from("C:\\work\\todo-api")));
    }

    #[test]
    fn test_cli_parse_commit() {
        let cli = Cli::try_parse_from(["chita", "commit", "-m", "initial commit"]).unwrap();
        match cli.command {
            Command::Commit(args) => {
                assert_eq!(args.message, Some("initial commit".to_string()));
                assert!(!args.sign);
            }
            _ => panic!("Expected Commit"),
        }

        let cli = Cli::try_parse_from([
            "chita",
            "commit",
            "--message",
            "msg",
            "--author",
            "Alice <alice@example.com>",
            "--sign",
        ])
        .unwrap();
        match cli.command {
            Command::Commit(args) => {
                assert_eq!(args.message, Some("msg".to_string()));
                assert_eq!(args.author, Some("Alice <alice@example.com>".to_string()));
                assert!(args.sign);
            }
            _ => panic!("Expected Commit"),
        }
    }

    #[test]
    fn test_cli_parse_status() {
        let cli = Cli::try_parse_from(["chita", "status"]).unwrap();
        match cli.command {
            Command::Status(args) => {
                assert!(!args.short);
                assert!(!args.porcelain);
            }
            _ => panic!("Expected Status"),
        }

        let cli = Cli::try_parse_from(["chita", "status", "--short", "--porcelain"]).unwrap();
        match cli.command {
            Command::Status(args) => {
                assert!(args.short);
                assert!(args.porcelain);
            }
            _ => panic!("Expected Status"),
        }
    }

    #[test]
    fn test_cli_parse_log() {
        let cli = Cli::try_parse_from(["chita", "log"]).unwrap();
        match cli.command {
            Command::Log(args) => {
                assert!(!args.oneline);
                assert!(!args.graph);
                assert_eq!(args.limit, None);
            }
            _ => panic!("Expected Log"),
        }

        let cli = Cli::try_parse_from([
            "chita",
            "log",
            "--oneline",
            "--graph",
            "-n",
            "10",
            "--since",
            "2026-01-01",
            "--until",
            "2026-12-31",
            "HEAD~5..HEAD",
        ])
        .unwrap();
        match cli.command {
            Command::Log(args) => {
                assert!(args.oneline);
                assert!(args.graph);
                assert_eq!(args.limit, Some(10));
                assert_eq!(args.since, Some("2026-01-01".to_string()));
                assert_eq!(args.until, Some("2026-12-31".to_string()));
                assert_eq!(args.revision_range, Some("HEAD~5..HEAD".to_string()));
            }
            _ => panic!("Expected Log"),
        }
    }

    #[test]
    fn test_cli_parse_show() {
        let cli = Cli::try_parse_from(["chita", "show", "abc123"]).unwrap();
        match cli.command {
            Command::Show(args) => {
                assert_eq!(args.target, "abc123");
                assert_eq!(args.format, None);
            }
            _ => panic!("Expected Show"),
        }

        let cli = Cli::try_parse_from(["chita", "show", "abc123:path/to/file", "--format", "raw"])
            .unwrap();
        match cli.command {
            Command::Show(args) => {
                assert_eq!(args.target, "abc123:path/to/file");
                assert_eq!(args.format, Some("raw".to_string()));
            }
            _ => panic!("Expected Show"),
        }
    }

    #[test]
    fn test_cli_parse_identity_commands() {
        let cli = Cli::try_parse_from([
            "chita",
            "identity",
            "generate",
            "--name",
            "alice",
            "--passphrase",
            "secret",
        ])
        .unwrap();
        match cli.command {
            Command::Identity {
                command: IdentityCommand::Generate { name, passphrase },
            } => {
                assert_eq!(name, Some("alice".to_string()));
                assert_eq!(passphrase, Some("secret".to_string()));
            }
            _ => panic!("Expected Identity Generate"),
        }

        let cli = Cli::try_parse_from(["chita", "identity", "list"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Identity {
                command: IdentityCommand::List
            }
        ));

        let cli = Cli::try_parse_from(["chita", "identity", "use", "alice"]).unwrap();
        match cli.command {
            Command::Identity {
                command: IdentityCommand::Use { name },
            } => assert_eq!(name, "alice"),
            _ => panic!("Expected Identity Use"),
        }

        let cli = Cli::try_parse_from([
            "chita", "identity", "export", "alice", "--pem", "--output", "key.pem",
        ])
        .unwrap();
        match cli.command {
            Command::Identity {
                command: IdentityCommand::Export { name, pem, output },
            } => {
                assert_eq!(name, "alice");
                assert!(pem);
                assert_eq!(output, Some(PathBuf::from("key.pem")));
            }
            _ => panic!("Expected Identity Export"),
        }

        let cli = Cli::try_parse_from([
            "chita",
            "identity",
            "import",
            "key.pem",
            "--name",
            "bob",
            "--passphrase",
            "secret",
        ])
        .unwrap();
        match cli.command {
            Command::Identity {
                command:
                    IdentityCommand::Import {
                        file,
                        name,
                        passphrase,
                    },
            } => {
                assert_eq!(file, PathBuf::from("key.pem"));
                assert_eq!(name, Some("bob".to_string()));
                assert_eq!(passphrase, Some("secret".to_string()));
            }
            _ => panic!("Expected Identity Import"),
        }

        let cli = Cli::try_parse_from(["chita", "identity", "delete", "alice", "--force"]).unwrap();
        match cli.command {
            Command::Identity {
                command: IdentityCommand::Delete { name, force },
            } => {
                assert_eq!(name, "alice");
                assert!(force);
            }
            _ => panic!("Expected Identity Delete"),
        }
    }

    #[test]
    fn test_cli_parse_config_commands() {
        let cli = Cli::try_parse_from(["chita", "config", "get", "user.name", "--global"]).unwrap();
        match cli.command {
            Command::Config {
                command: ConfigCommand::Get { key, global, local },
            } => {
                assert_eq!(key, "user.name");
                assert!(global);
                assert!(!local);
            }
            _ => panic!("Expected Config Get"),
        }

        let cli =
            Cli::try_parse_from(["chita", "config", "get", "core.editor", "--local"]).unwrap();
        match cli.command {
            Command::Config {
                command: ConfigCommand::Get { key, global, local },
            } => {
                assert_eq!(key, "core.editor");
                assert!(!global);
                assert!(local);
            }
            _ => panic!("Expected Config Get"),
        }

        let cli = Cli::try_parse_from(["chita", "config", "set", "user.name", "Alice", "--global"])
            .unwrap();
        match cli.command {
            Command::Config {
                command:
                    ConfigCommand::Set {
                        key,
                        value,
                        global,
                        local,
                    },
            } => {
                assert_eq!(key, "user.name");
                assert_eq!(value, "Alice");
                assert!(global);
                assert!(!local);
            }
            _ => panic!("Expected Config Set"),
        }
    }

    #[test]
    fn test_cli_parse_completion() {
        let cli = Cli::try_parse_from(["chita", "completion", "bash"]).unwrap();
        match cli.command {
            Command::Completion(args) => assert_eq!(args.shell, Shell::Bash),
            _ => panic!("Expected Completion"),
        }

        let cli = Cli::try_parse_from(["chita", "completion", "zsh"]).unwrap();
        match cli.command {
            Command::Completion(args) => assert_eq!(args.shell, Shell::Zsh),
            _ => panic!("Expected Completion"),
        }

        let cli = Cli::try_parse_from(["chita", "completion", "fish"]).unwrap();
        match cli.command {
            Command::Completion(args) => assert_eq!(args.shell, Shell::Fish),
            _ => panic!("Expected Completion"),
        }

        let cli = Cli::try_parse_from(["chita", "completion", "powershell"]).unwrap();
        match cli.command {
            Command::Completion(args) => assert_eq!(args.shell, Shell::PowerShell),
            _ => panic!("Expected Completion"),
        }

        let cli = Cli::try_parse_from(["chita", "completion", "elvish"]).unwrap();
        match cli.command {
            Command::Completion(args) => assert_eq!(args.shell, Shell::Elvish),
            _ => panic!("Expected Completion"),
        }
    }

    #[test]
    fn test_cli_global_flags() {
        let cli = Cli::try_parse_from(["chita", "--json", "status"]).unwrap();
        assert!(cli.json);
        assert!(!cli.porcelain);
        assert!(!cli.no_color);

        let cli = Cli::try_parse_from(["chita", "--porcelain", "status"]).unwrap();
        assert!(!cli.json);
        assert!(cli.porcelain);

        let cli = Cli::try_parse_from(["chita", "--no-color", "status"]).unwrap();
        assert!(!cli.json);
        assert!(!cli.porcelain);
        assert!(cli.no_color);

        let cli = Cli::try_parse_from(["chita", "--repo", "/path/to/repo", "status"]).unwrap();
        assert_eq!(cli.repo, Some(PathBuf::from("/path/to/repo")));

        let cli =
            Cli::try_parse_from(["chita", "--config", "/path/to/config.toml", "status"]).unwrap();
        assert_eq!(cli.config, Some(PathBuf::from("/path/to/config.toml")));
    }

    #[test]
    fn test_cli_global_flags_with_subcommands() {
        let cli = Cli::try_parse_from(["chita", "--json", "log", "--oneline"]).unwrap();
        assert!(cli.json);
        match cli.command {
            Command::Log(args) => assert!(args.oneline),
            _ => panic!("Expected Log"),
        }

        let cli =
            Cli::try_parse_from(["chita", "--repo", "/custom/repo", "init", "--bare"]).unwrap();
        assert_eq!(cli.repo, Some(PathBuf::from("/custom/repo")));
        match cli.command {
            Command::Init(args) => assert!(args.bare),
            _ => panic!("Expected Init"),
        }
    }

    #[test]
    fn test_cli_help_and_version() {
        // These should not panic
        let _ = Cli::try_parse_from(["chita", "--help"]);
        let _ = Cli::try_parse_from(["chita", "--version"]);
        let _ = Cli::try_parse_from(["chita", "init", "--help"]);
        let _ = Cli::try_parse_from(["chita", "commit", "--help"]);
        assert!(Cli::command()
            .render_help()
            .to_string()
            .contains("--dashboard"));
    }

    #[test]
    fn test_cli_invalid_subcommand() {
        let result = Cli::try_parse_from(["chita", "invalid"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_cli_missing_required_args() {
        let result = Cli::try_parse_from(["chita", "add"]);
        assert!(result.is_err());

        let result = Cli::try_parse_from(["chita", "commit"]);
        assert!(result.is_err());

        let result = Cli::try_parse_from(["chita", "identity", "use"]);
        assert!(result.is_err());

        let result = Cli::try_parse_from(["chita", "config", "get"]);
        assert!(result.is_err());

        let result = Cli::try_parse_from(["chita", "config", "set", "key"]);
        assert!(result.is_err());

        let result = Cli::try_parse_from(["chita", "completion"]);
        assert!(result.is_err());
    }
}
