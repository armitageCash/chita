//! config command handler

use crate::cli::{ConfigCommand, OutputFormat};
use crate::config_loader::{validate_config_key, ChitaConfig};
use crate::error::Result;
use crate::output::format_output;
use std::path::Path;

/// Get or set configuration
pub fn cmd_config(
    cmd: ConfigCommand,
    repo_path: &Path,
    config: &mut ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    match cmd {
        ConfigCommand::Get { key, global, local } => {
            validate_config_key(&key)?;

            // Determine which config to read from
            let config_path = if global {
                dirs::home_dir()
                    .map(|h| h.join(".chita").join("config.toml"))
                    .ok_or_else(|| crate::error::CliError::Generic {
                        message: "Could not find home directory".to_string(),
                    })?
            } else if local {
                repo_path.join(".chita").join("config.toml")
            } else {
                // Read from merged config (already loaded)
                let value = get_config_value(config, &key)?;

                #[derive(serde::Serialize)]
                struct GetOutput {
                    key: String,
                    value: String,
                }

                if format == OutputFormat::Human {
                    return Ok(value);
                }
                return format_output(&GetOutput { key, value }, format);
            };

            // Load specific config file
            let specific_config = if config_path.exists() {
                let content = std::fs::read_to_string(&config_path).map_err(|source| {
                    crate::error::CliError::IoError {
                        path: config_path.clone(),
                        source,
                    }
                })?;
                toml::from_str::<ChitaConfig>(&content)?
            } else {
                ChitaConfig::default()
            };

            let value = get_config_value(&specific_config, &key)?;

            #[derive(serde::Serialize)]
            struct GetOutput {
                key: String,
                value: String,
            }

            if format == OutputFormat::Human {
                Ok(value)
            } else {
                format_output(&GetOutput { key, value }, format)
            }
        }

        ConfigCommand::Set {
            key,
            value,
            global,
            local,
        } => {
            validate_config_key(&key)?;

            // Determine which config file to write to
            let config_path = if global {
                dirs::home_dir()
                    .map(|h| h.join(".chita").join("config.toml"))
                    .ok_or_else(|| crate::error::CliError::Generic {
                        message: "Could not find home directory".to_string(),
                    })?
            } else if local {
                repo_path.join(".chita").join("config.toml")
            } else {
                repo_path.join(".chita").join("config.toml") // Default to local
            };

            // Write the single key in place so repository-owned sections survive
            crate::config_loader::set_config_file_value(&config_path, &key, &value)?;

            // Also update in-memory config if local
            if !global {
                set_config_value(config, &key, &value)?;
            }

            #[derive(serde::Serialize)]
            struct SetOutput {
                key: String,
                value: String,
                scope: String,
            }

            let scope = if global { "global" } else { "local" };
            format_output(
                &SetOutput {
                    key,
                    value,
                    scope: scope.to_string(),
                },
                format,
            )
        }
    }
}

fn get_config_value(config: &ChitaConfig, key: &str) -> Result<String> {
    match key {
        "user.name" => config
            .user
            .name
            .clone()
            .ok_or_else(|| crate::error::CliError::Generic {
                message: format!("{} not set", key),
            }),
        "user.email" => config
            .user
            .email
            .clone()
            .ok_or_else(|| crate::error::CliError::Generic {
                message: format!("{} not set", key),
            }),
        "core.editor" => {
            config
                .core
                .editor
                .clone()
                .ok_or_else(|| crate::error::CliError::Generic {
                    message: format!("{} not set", key),
                })
        }
        "identity.default_identity" => config.identity.default_identity.clone().ok_or_else(|| {
            crate::error::CliError::Generic {
                message: format!("{} not set", key),
            }
        }),
        _ => Err(crate::error::CliError::ConfigKeyUnknown {
            key: key.to_string(),
            valid_keys: vec![],
        }),
    }
}

fn set_config_value(config: &mut ChitaConfig, key: &str, value: &str) -> Result<()> {
    match key {
        "user.name" => config.user.name = Some(value.to_string()),
        "user.email" => config.user.email = Some(value.to_string()),
        "core.editor" => config.core.editor = Some(value.to_string()),
        "identity.default_identity" => config.identity.default_identity = Some(value.to_string()),
        _ => {
            return Err(crate::error::CliError::ConfigKeyUnknown {
                key: key.to_string(),
                valid_keys: vec![],
            })
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cmd_config_get_set() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        crate::handlers::init::cmd_init(
            crate::cli::InitArgs {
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
    fn test_cmd_config_set_local_preserves_repository_config() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("test_repo");
        std::fs::create_dir_all(&repo_path).unwrap();

        crate::handlers::init::cmd_init(
            crate::cli::InitArgs {
                path: Some(repo_path.clone()),
                bare: false,
            },
            OutputFormat::Human,
        )
        .unwrap();

        let local_config = repo_path.join(".chita").join("config.toml");
        let before: toml::Value =
            toml::from_str(&std::fs::read_to_string(&local_config).unwrap()).unwrap();

        let mut config = ChitaConfig::default();
        cmd_config(
            ConfigCommand::Set {
                key: "identity.default_identity".to_string(),
                value: "alice".to_string(),
                global: false,
                local: true,
            },
            &repo_path,
            &mut config,
            OutputFormat::Human,
        )
        .unwrap();

        let after: toml::Value =
            toml::from_str(&std::fs::read_to_string(&local_config).unwrap()).unwrap();
        assert_eq!(after["identity"]["default_identity"].as_str(), Some("alice"));
        assert_eq!(after["storage"], before["storage"]);
        assert_eq!(after["network"], before["network"]);
        assert_eq!(after["core"], before["core"]);
    }
}
