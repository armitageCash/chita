#[cfg(test)]
mod tests {
    use crate::{run as run_async, CliError, OutputFormat};
    
    use tempfile::TempDir;

    fn run(args: Vec<String>) -> Result<i32, CliError> {
        crate::handlers::block_on(run_async(args))
    }

    #[test]
    fn test_run_init_command() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");

        let args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        let result = run(args);
        assert_eq!(result.unwrap(), 0);

        // Check that .chita directory was created
        assert!(repo_path.join(".chita").exists());
        assert!(repo_path.join(".chita").join("config.toml").exists());
        assert!(repo_path.join(".chita").join("refs").join("heads").exists());
        assert!(repo_path.join(".chita").join("refs").join("tags").exists());
        assert!(repo_path.join(".chita").join("objects").exists());
        assert!(repo_path.join(".chita").join("storage.db").exists());
    }

    #[test]
    fn test_run_init_bare() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("bare_repo");

        let args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
            "--bare".to_string(),
        ];
        let result = run(args);
        assert!(result.is_err());
        assert!(!repo_path.exists());
    }

    #[test]
    fn test_run_status_not_a_repo() {
        let temp_dir = TempDir::new().unwrap();

        let args = vec![
            "chita".to_string(),
            "--repo".to_string(),
            temp_dir.path().to_string_lossy().to_string(),
            "status".to_string(),
        ];
        assert_eq!(run(args).unwrap(), 1);
    }

    #[test]
    fn test_run_with_json_output() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");

        // Init first
        let init_args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        run(init_args).unwrap();

        // Run status with --json
        let args = vec![
            "chita".to_string(),
            "--repo".to_string(),
            repo_path.to_string_lossy().to_string(),
            "--json".to_string(),
            "status".to_string(),
        ];
        assert_eq!(run(args).unwrap(), 0);
    }

    #[test]
    fn test_run_with_porcelain_output() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");

        // Init first
        let init_args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        run(init_args).unwrap();

        // Run status with --porcelain
        let args = vec![
            "chita".to_string(),
            "--repo".to_string(),
            repo_path.to_string_lossy().to_string(),
            "--porcelain".to_string(),
            "status".to_string(),
        ];
        assert_eq!(run(args).unwrap(), 0);
    }

    #[test]
    fn test_run_with_no_color() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");

        // Init first
        let init_args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        run(init_args).unwrap();

        // Run status with --no-color
        let args = vec![
            "chita".to_string(),
            "--repo".to_string(),
            repo_path.to_string_lossy().to_string(),
            "--no-color".to_string(),
            "status".to_string(),
        ];
        assert_eq!(run(args).unwrap(), 0);
    }

    #[test]
    fn test_run_with_explicit_config() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        let config_path = temp_dir.path().join("custom_config.toml");

        // Create a custom config file
        std::fs::write(&config_path, "user.name = \"Custom\"\n").unwrap();

        // Init first
        let init_args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        run(init_args).unwrap();

        // Run config get with --config
        let args = vec![
            "chita".to_string(),
            "--repo".to_string(),
            repo_path.to_string_lossy().to_string(),
            "--config".to_string(),
            config_path.to_string_lossy().to_string(),
            "config".to_string(),
            "get".to_string(),
            "user.name".to_string(),
        ];
        assert_eq!(run(args).unwrap(), 0);
    }

    #[test]
    fn test_output_format_from_cli() {
        // Test that OutputFormat is correctly derived from CLI flags
        let cli_json = crate::cli::Cli {
            command: crate::cli::Command::Status(crate::cli::StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: true,
            porcelain: false,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        let format = crate::output_format_from_cli(&cli_json);
        assert_eq!(format, OutputFormat::Json);

        let cli_porcelain = crate::cli::Cli {
            command: crate::cli::Command::Status(crate::cli::StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: false,
            porcelain: true,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        let format = crate::output_format_from_cli(&cli_porcelain);
        assert_eq!(format, OutputFormat::Porcelain);

        let cli_human = crate::cli::Cli {
            command: crate::cli::Command::Status(crate::cli::StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: false,
            porcelain: false,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        let format = crate::output_format_from_cli(&cli_human);
        assert_eq!(format, OutputFormat::Human);
    }

    #[test]
    fn test_discover_repo_from_subdirectory() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        let subdir = repo_path.join("src").join("deep").join("nested");
        std::fs::create_dir_all(&subdir).unwrap();

        // Init repo
        let init_args = vec![
            "chita".to_string(),
            "init".to_string(),
            "--path".to_string(),
            repo_path.to_string_lossy().to_string(),
        ];
        run(init_args).unwrap();

        // Discover from subdirectory
        let discovered = crate::discover_repo_from(&subdir).unwrap();
        assert_eq!(discovered, repo_path);
    }

    #[test]
    fn test_discover_repo_not_found() {
        let temp_dir = TempDir::new().unwrap();
        let result = crate::discover_repo_from(temp_dir.path());
        if let Ok(repo_path) = result {
            assert!(repo_path.join(".chita").is_dir());
            assert!(temp_dir.path().starts_with(&repo_path));
        }
    }
}
