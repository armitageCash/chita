//! Configuration loading with precedence: defaults < global < local < explicit < CLI flags

use crate::error::{CliError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ChitaConfig {
    pub user: UserConfig,
    pub core: CoreConfig,
    pub identity: IdentityConfig,

    #[serde(skip)]
    sources: std::collections::HashMap<String, ConfigSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UserConfig {
    pub name: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CoreConfig {
    pub editor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct IdentityConfig {
    pub default_identity: Option<String>,
}

/// Source of a configuration value
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSource {
    Default,
    Global,
    Local,
    Explicit,
    CliFlag,
}

impl ChitaConfig {
    /// Get the source of a configuration key
    pub fn source_of(&self, key: &str) -> Option<ConfigSource> {
        self.sources.get(key).copied()
    }

    /// Set a value and track its source
    pub fn set_with_source(&mut self, key: &str, value: String, source: ConfigSource) {
        self.sources.insert(key.to_string(), source);

        match key {
            "user.name" => self.user.name = Some(value),
            "user.email" => self.user.email = Some(value),
            "core.editor" => self.core.editor = Some(value),
            "identity.default_identity" => self.identity.default_identity = Some(value),
            _ => {} // Unknown keys are validated before this
        }
    }

    /// Merge another config into this one (other takes precedence)
    pub fn merge(&mut self, other: ChitaConfig) {
        if let Some(v) = other.user.name {
            self.user.name = Some(v);
        }
        if let Some(v) = other.user.email {
            self.user.email = Some(v);
        }
        if let Some(v) = other.core.editor {
            self.core.editor = Some(v);
        }
        if let Some(v) = other.identity.default_identity {
            self.identity.default_identity = Some(v);
        }

        // Merge sources - other takes precedence
        for (k, v) in other.sources {
            self.sources.insert(k, v);
        }
    }
}

/// Valid configuration keys with their descriptions
pub const VALID_CONFIG_KEYS: &[(&str, &str)] = &[
    ("user.name", "User name for commits"),
    ("user.email", "User email for commits"),
    ("core.editor", "Editor for commit messages"),
    (
        "identity.default_identity",
        "Default identity name for signing",
    ),
];

/// Validate a configuration key
pub fn validate_config_key(key: &str) -> Result<()> {
    if VALID_CONFIG_KEYS.iter().any(|(k, _)| *k == key) {
        Ok(())
    } else {
        let valid_keys: Vec<String> = VALID_CONFIG_KEYS
            .iter()
            .map(|(k, d)| format!("  {:<30} {}", k, d))
            .collect();
        Err(CliError::ConfigKeyUnknown {
            key: key.to_string(),
            valid_keys,
        })
    }
}

/// Load configuration with precedence:
/// defaults < global (~/.chita/config.toml) < local (.chita/config.toml) < explicit (--config) < CLI flags
pub fn load_config(
    repo_path: &std::path::Path,
    explicit_config: Option<&std::path::Path>,
) -> Result<ChitaConfig> {
    // Determine global config dir
    let global_dir =
        dirs::home_dir()
            .map(|h| h.join(".chita"))
            .ok_or_else(|| CliError::Generic {
                message: "Could not determine home directory".to_string(),
            })?;

    load_config_with_global(repo_path, Some(&global_dir), explicit_config)
}

/// Load configuration with explicit global directory (for testing)
pub fn load_config_with_global(
    repo_path: &std::path::Path,
    global_dir: Option<&std::path::Path>,
    explicit_config: Option<&std::path::Path>,
) -> Result<ChitaConfig> {
    let mut config = ChitaConfig::default();

    // 1. Global config (~/.chita/config.toml)
    if let Some(global_dir) = global_dir {
        let global_config = global_dir.join("config.toml");
        if global_config.exists() {
            let content =
                std::fs::read_to_string(&global_config).map_err(|e| CliError::IoError {
                    path: global_config.clone(),
                    source: e,
                })?;
            let global_cfg = parse_config(&content, ConfigSource::Global)?;

            config.merge(global_cfg);
        }
    }

    // 2. Local config (.chita/config.toml)
    let local_config = repo_path.join(".chita").join("config.toml");
    if local_config.exists() {
        let content = std::fs::read_to_string(&local_config).map_err(|e| CliError::IoError {
            path: local_config.clone(),
            source: e,
        })?;
        let local_cfg = parse_config(&content, ConfigSource::Local)?;

        config.merge(local_cfg);
    }

    // 3. Explicit config (--config flag)
    if let Some(explicit_path) = explicit_config {
        if explicit_path.exists() {
            let content =
                std::fs::read_to_string(explicit_path).map_err(|e| CliError::IoError {
                    path: explicit_path.to_path_buf(),
                    source: e,
                })?;
            let explicit_cfg = parse_config(&content, ConfigSource::Explicit)?;

            config.merge(explicit_cfg);
        }
    }

    Ok(config)
}

fn parse_config(content: &str, source: ConfigSource) -> Result<ChitaConfig> {
    let value: toml::Value = toml::from_str(content)?;
    let valid_keys = VALID_CONFIG_KEYS
        .iter()
        .map(|(key, description)| format!("  {:<30} {}", key, description))
        .collect::<Vec<_>>();

    if let Some(table) = value.as_table() {
        for (section, values) in table {
            let Some(section_values) = values.as_table() else {
                return Err(CliError::ConfigKeyUnknown {
                    key: section.clone(),
                    valid_keys,
                });
            };
            for key in section_values.keys() {
                let full_key = format!("{section}.{key}");
                if matches!(
                    full_key.as_str(),
                    "user.timestamp"
                        | "user.tz_offset"
                        | "core.repository_format_version"
                        | "core.object_format_version"
                        | "storage.backend"
                        | "storage.path"
                ) || section == "network" {
                    continue;
                }
                validate_config_key(&full_key)?;
            }
        }
    }

    let mut config: ChitaConfig = value.try_into()?;
    for (key, configured) in [
        ("user.name", config.user.name.is_some()),
        ("user.email", config.user.email.is_some()),
        ("core.editor", config.core.editor.is_some()),
        (
            "identity.default_identity",
            config.identity.default_identity.is_some(),
        ),
    ] {
        if configured {
            config.sources.insert(key.to_string(), source);
        }
    }
    Ok(config)
}

/// Save configuration to a file
pub fn save_config(config: &ChitaConfig, path: &std::path::Path) -> Result<()> {
    let content = toml::to_string_pretty(config)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| CliError::IoError {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, content).map_err(|e| CliError::IoError {
        path: path.to_path_buf(),
        source: e,
    })?;
    Ok(())
}

/// Write a single dotted configuration key while preserving unrelated sections.
///
/// `save_config` serializes only the keys known to the CLI loader, which drops sections owned by
/// the repository (storage, network, format versions). This helper edits the document in place so
/// values such as `.chita/config.toml`'s `[storage]` survive `chita config set`.
pub fn set_config_file_value(
    path: &std::path::Path,
    key: &str,
    value: &str,
) -> Result<()> {
    let mut document = if path.exists() {
        let content = std::fs::read_to_string(path).map_err(|e| CliError::IoError {
            path: path.to_path_buf(),
            source: e,
        })?;
        toml::from_str::<toml::Value>(&content)?
    } else {
        toml::Value::Table(toml::map::Map::new())
    };

    let Some((section, name)) = key.split_once('.') else {
        return Err(CliError::ConfigKeyUnknown {
            key: key.to_string(),
            valid_keys: VALID_CONFIG_KEYS
                .iter()
                .map(|(key, description)| format!("  {:<30} {}", key, description))
                .collect(),
        });
    };

    let table = document
        .as_table_mut()
        .ok_or_else(|| CliError::Generic {
            message: format!("Configuration file {} is not a TOML table", path.display()),
        })?;
    let section_table = table
        .entry(section.to_string())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()))
        .as_table_mut()
        .ok_or_else(|| CliError::Generic {
            message: format!("Configuration section `{section}` is not a TOML table"),
        })?;
    section_table.insert(name.to_string(), toml::Value::String(value.to_string()));

    let content = toml::to_string_pretty(&document)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| CliError::IoError {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, content).map_err(|e| CliError::IoError {
        path: path.to_path_buf(),
        source: e,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_validate_config_key_valid() {
        assert!(validate_config_key("user.name").is_ok());
        assert!(validate_config_key("user.email").is_ok());
        assert!(validate_config_key("core.editor").is_ok());
        assert!(validate_config_key("identity.default_identity").is_ok());
    }

    #[test]
    fn test_validate_config_key_invalid() {
        let err = validate_config_key("unknown.key").unwrap_err();
        assert!(matches!(err, CliError::ConfigKeyUnknown { .. }));
    }

    #[test]
    fn test_config_merge() {
        let mut config = ChitaConfig::default();
        config.user.name = Some("Global".to_string());
        config.core.editor = Some("vim".to_string());

        let mut other = ChitaConfig::default();
        other.user.name = Some("Local".to_string());
        other.user.email = Some("local@example.com".to_string());

        config.merge(other);

        assert_eq!(config.user.name, Some("Local".to_string()));
        assert_eq!(config.user.email, Some("local@example.com".to_string()));
        assert_eq!(config.core.editor, Some("vim".to_string()));
    }

    #[test]
    fn test_set_config_file_value_preserves_repository_sections() {
        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join(".chita").join("config.toml");
        std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        std::fs::write(
            &config_path,
            "[user]\nname = \"\"\nemail = \"\"\n\n[core]\nrepository_format_version = 1\nobject_format_version = 1\n\n[storage]\nbackend = \"filesystem\"\npath = \".chita\"\n\n[identity]\n\n[network]\nbootstrap_peers = []\n",
        )
        .unwrap();

        set_config_file_value(&config_path, "identity.default_identity", "alice").unwrap();

        let content = std::fs::read_to_string(&config_path).unwrap();
        let document: toml::Value = toml::from_str(&content).unwrap();

        assert_eq!(
            document["identity"]["default_identity"].as_str(),
            Some("alice")
        );
        assert_eq!(document["storage"]["backend"].as_str(), Some("filesystem"));
        assert_eq!(document["storage"]["path"].as_str(), Some(".chita"));
        assert_eq!(
            document["core"]["repository_format_version"].as_integer(),
            Some(1)
        );
        assert!(document["network"]["bootstrap_peers"].is_array());
    }

    #[test]
    fn test_set_config_file_value_creates_missing_file() {
        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join(".chita").join("config.toml");

        set_config_file_value(&config_path, "user.name", "Alice").unwrap();

        let content = std::fs::read_to_string(&config_path).unwrap();
        let document: toml::Value = toml::from_str(&content).unwrap();
        assert_eq!(document["user"]["name"].as_str(), Some("Alice"));
    }

    #[test]
    fn test_load_config_precedence() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        let global_dir = temp_dir.path().join(".chita");
        std::fs::create_dir_all(&repo_chita).unwrap();
        std::fs::create_dir_all(&global_dir).unwrap();

        // Global config
        std::fs::write(
            global_dir.join("config.toml"),
            "user.name = \"Global\"\nuser.email = \"global@example.com\"\n",
        )
        .unwrap();

        // Local config
        std::fs::write(repo_chita.join("config.toml"), "user.name = \"Local\"\n").unwrap();

        let config = load_config_with_global(&repo_path, Some(&global_dir), None).unwrap();

        assert_eq!(config.user.name, Some("Local".to_string()));
        assert_eq!(config.user.email, Some("global@example.com".to_string()));
        assert_eq!(config.source_of("user.name"), Some(ConfigSource::Local));
        assert_eq!(config.source_of("user.email"), Some(ConfigSource::Global));
    }

    #[test]
    fn test_load_config_explicit_override() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let repo_chita = repo_path.join(".chita");
        let global_dir = temp_dir.path().join(".chita");
        let explicit_config = temp_dir.path().join("explicit.toml");
        std::fs::create_dir_all(&repo_chita).unwrap();
        std::fs::create_dir_all(&global_dir).unwrap();

        std::fs::write(global_dir.join("config.toml"), "user.name = \"Global\"\n").unwrap();
        std::fs::write(repo_chita.join("config.toml"), "user.name = \"Local\"\n").unwrap();
        std::fs::write(&explicit_config, "user.name = \"Explicit\"\n").unwrap();

        let config =
            load_config_with_global(&repo_path, Some(&global_dir), Some(&explicit_config)).unwrap();

        assert_eq!(config.user.name, Some("Explicit".to_string()));
        assert_eq!(config.source_of("user.name"), Some(ConfigSource::Explicit));
    }
}
