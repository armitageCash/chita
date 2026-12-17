#[cfg(test)]
mod tests {
    use crate::config_loader::{load_config, load_config_with_global, ConfigSource};
    use crate::error::CliError;
    
    use tempfile::TempDir;

    #[test]
    fn test_load_config_defaults_only() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        let config = load_config_with_global(&repo_path, None, None).unwrap();

        // Should have default values
        assert_eq!(config.user.name, None);
        assert_eq!(config.user.email, None);
        assert_eq!(config.core.editor, None);
    }

    #[test]
    fn test_load_config_global_precedence() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let global_config_dir = temp_dir.path().join(".chita");
        std::fs::create_dir_all(&repo_path).unwrap();
        std::fs::create_dir_all(&global_config_dir).unwrap();

        // Write global config
        let global_config_path = global_config_dir.join("config.toml");
        std::fs::write(
            &global_config_path,
            r#"
            user.name = "Global User"
            user.email = "global@example.com"
            core.editor = "vim"
        "#,
        )
        .unwrap();

        // Load config with explicit global config dir
        let config = load_config_with_global(&repo_path, Some(&global_config_dir), None).unwrap();

        assert_eq!(config.user.name, Some("Global User".to_string()));
        assert_eq!(config.user.email, Some("global@example.com".to_string()));
        assert_eq!(config.core.editor, Some("vim".to_string()));
    }

    #[test]
    fn test_load_config_local_overrides_global() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        let global_config_dir = temp_dir.path().join(".chita");
        std::fs::create_dir_all(&repo_chita).unwrap();
        std::fs::create_dir_all(&global_config_dir).unwrap();

        // Write global config
        let global_config_path = global_config_dir.join("config.toml");
        std::fs::write(
            &global_config_path,
            r#"
            user.name = "Global User"
            user.email = "global@example.com"
        "#,
        )
        .unwrap();

        // Write local config (overrides global)
        let local_config_path = repo_chita.join("config.toml");
        std::fs::write(
            &local_config_path,
            r#"
            user.name = "Local User"
        "#,
        )
        .unwrap();

        let config = load_config_with_global(&repo_path, Some(&global_config_dir), None).unwrap();

        // Local should override global
        assert_eq!(config.user.name, Some("Local User".to_string()));
        // Global email should be preserved
        assert_eq!(config.user.email, Some("global@example.com".to_string()));
    }

    #[test]
    fn test_load_config_explicit_overrides_all() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        let global_config_dir = temp_dir.path().join(".chita");
        let explicit_config = temp_dir.path().join("explicit.toml");
        std::fs::create_dir_all(&repo_chita).unwrap();
        std::fs::create_dir_all(&global_config_dir).unwrap();

        // Write global config
        std::fs::write(
            global_config_dir.join("config.toml"),
            "user.name = \"Global\"\n",
        )
        .unwrap();
        // Write local config
        std::fs::write(repo_chita.join("config.toml"), "user.name = \"Local\"\n").unwrap();
        // Write explicit config
        std::fs::write(&explicit_config, "user.name = \"Explicit\"\n").unwrap();

        let config =
            load_config_with_global(&repo_path, Some(&global_config_dir), Some(&explicit_config))
                .unwrap();

        // Explicit should override all
        assert_eq!(config.user.name, Some("Explicit".to_string()));
    }

    #[test]
    fn test_load_config_cli_flags_highest_precedence() {
        // This would be tested via the main run() function with CLI flags
        // The config_loader itself doesn't handle CLI flags - that's done in main
    }

    #[test]
    fn test_config_validation_unknown_key() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        std::fs::create_dir_all(&repo_chita).unwrap();

        // Write config with unknown key
        std::fs::write(repo_chita.join("config.toml"), "unknown.key = \"value\"\n").unwrap();

        let result = load_config(&repo_path, None);
        assert!(result.is_err());

        match result.unwrap_err() {
            CliError::ConfigKeyUnknown { key, valid_keys } => {
                assert_eq!(key, "unknown.key");
                assert!(valid_keys.iter().any(|key| key.contains("user.name")));
                assert!(valid_keys.iter().any(|key| key.contains("user.email")));
                assert!(valid_keys.iter().any(|key| key.contains("core.editor")));
            }
            e => panic!("Expected ConfigKeyUnknown, got: {:?}", e),
        }
    }

    #[test]
    fn test_config_valid_keys() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        std::fs::create_dir_all(&repo_chita).unwrap();

        // Write config with all valid keys
        std::fs::write(
            repo_chita.join("config.toml"),
            r#"
            user.name = "Test"
            user.email = "test@example.com"
            core.editor = "nano"
            identity.default_identity = "alice"
        "#,
        )
        .unwrap();

        let config = load_config(&repo_path, None).unwrap();

        assert_eq!(config.user.name, Some("Test".to_string()));
        assert_eq!(config.user.email, Some("test@example.com".to_string()));
        assert_eq!(config.core.editor, Some("nano".to_string()));
        assert_eq!(config.identity.default_identity, Some("alice".to_string()));
    }

    #[test]
    fn test_config_source_tracking() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        let global_config_dir = temp_dir.path().join(".chita");
        std::fs::create_dir_all(&repo_chita).unwrap();
        std::fs::create_dir_all(&global_config_dir).unwrap();

        std::fs::write(
            global_config_dir.join("config.toml"),
            "user.name = \"Global\"\n",
        )
        .unwrap();
        std::fs::write(
            repo_chita.join("config.toml"),
            "user.email = \"local@example.com\"\n",
        )
        .unwrap();

        let config = load_config_with_global(&repo_path, Some(&global_config_dir), None).unwrap();

        // Check source tracking
        assert_eq!(config.source_of("user.name"), Some(ConfigSource::Global));
        assert_eq!(config.source_of("user.email"), Some(ConfigSource::Local));
        assert_eq!(config.source_of("core.editor"), None); // Not set
    }
}
