//! identity command handler

use crate::cli::{IdentityCommand, OutputFormat};
use crate::config_loader::ChitaConfig;
use crate::error::Result;
use crate::output::format_output;
use crate::passphrase::resolve_passphrase;
use chita_identity::{Keystore, PrivateKey};

/// Manage identities
pub async fn cmd_identity_async(
    cmd: IdentityCommand,
    config: &mut ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let keystore = chita_identity::FsKeystore::default()?;

    match cmd {
        IdentityCommand::Generate { name, passphrase } => {
            let passphrase = resolve_passphrase(passphrase.as_deref())?;
            let identity_name = name.unwrap_or_else(|| "default".to_string());

            let private_key = PrivateKey::generate();
            keystore
                .store(&identity_name, &private_key, &passphrase)
                .await?;

            #[derive(serde::Serialize)]
            struct GenerateOutput {
                name: String,
                peer_id: String,
                created: String,
            }

            let output = GenerateOutput {
                name: identity_name,
                peer_id: private_key.public_key().to_did().to_string(),
                created: chrono::Utc::now().to_rfc3339(),
            };

            format_output(&output, format)
        }

        IdentityCommand::List => {
            let identities = keystore.list().await?;

            #[derive(serde::Serialize)]
            struct ListOutput {
                identities: Vec<String>,
                default_identity: Option<String>,
            }

            format_output(
                &ListOutput {
                    identities,
                    default_identity: config.identity.default_identity.clone(),
                },
                format,
            )
        }

        IdentityCommand::Use { name } => {
            // Verify identity exists
            if !keystore.exists(&name) {
                return Err(chita_identity::IdentityError::not_found(&name).into());
            }
            config.identity.default_identity = Some(name.clone());
            let config_path = dirs::home_dir()
                .ok_or_else(|| crate::error::CliError::Generic {
                    message: "Could not find home directory".to_string(),
                })?
                .join(".chita")
                .join("config.toml");
            crate::config_loader::set_config_file_value(
                &config_path,
                "identity.default_identity",
                &name,
            )?;

            #[derive(serde::Serialize)]
            struct UseOutput {
                message: String,
                identity: String,
            }

            let output = UseOutput {
                message: format!("Default identity set to '{}'", name),
                identity: name,
            };

            format_output(&output, format)
        }

        IdentityCommand::Export { name, pem, output } => {
            let private_key = keystore.load(&name, &resolve_passphrase(None)?).await?;
            let key_data = if pem {
                private_key.to_pem()?
            } else {
                private_key.public_key().to_did().to_string()
            };

            if let Some(output_path) = output {
                std::fs::write(&output_path, &key_data).map_err(|source| {
                    crate::error::CliError::IoError {
                        path: output_path,
                        source,
                    }
                })?;
            } else {
                print!("{}", key_data);
            }

            #[derive(serde::Serialize)]
            struct ExportOutput {
                message: String,
            }

            let output_msg = ExportOutput {
                message: if pem {
                    "Private key exported"
                } else {
                    "Public key exported"
                }
                .to_string(),
            };

            format_output(&output_msg, format)
        }

        IdentityCommand::Import {
            file,
            name,
            passphrase,
        } => {
            let key_data =
                std::fs::read(&file).map_err(|source| crate::error::CliError::IoError {
                    path: file.clone(),
                    source,
                })?;
            let passphrase = resolve_passphrase(passphrase.as_deref())?;
            let identity_name =
                name.unwrap_or_else(|| file.file_stem().unwrap().to_string_lossy().to_string());
            let pem =
                String::from_utf8(key_data).map_err(|error| crate::error::CliError::Generic {
                    message: error.to_string(),
                })?;
            let private_key = PrivateKey::from_pem(&pem)?;
            keystore
                .store(&identity_name, &private_key, &passphrase)
                .await?;

            #[derive(serde::Serialize)]
            struct ImportOutput {
                message: String,
                name: String,
            }

            format_output(
                &ImportOutput {
                    message: "Identity imported".to_string(),
                    name: identity_name,
                },
                format,
            )
        }

        IdentityCommand::Delete { name, force } => {
            if !force {
                // In real implementation, would prompt for confirmation
            }

            keystore.delete(&name).await?;

            #[derive(serde::Serialize)]
            struct DeleteOutput {
                message: String,
                name: String,
            }

            format_output(
                &DeleteOutput {
                    message: "Identity deleted".to_string(),
                    name,
                },
                format,
            )
        }
    }
}

pub fn cmd_identity(
    cmd: IdentityCommand,
    config: &mut ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    crate::handlers::block_on(cmd_identity_async(cmd, config, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_loader::ChitaConfig;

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
        let cmd = IdentityCommand::Generate {
            name: Some(name),
            passphrase: Some("passphrase".to_string()),
        };
        let mut config = config;
        let result = cmd_identity(cmd, &mut config, OutputFormat::Human);
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("did:key:"));
    }

    #[test]
    fn test_cmd_identity_list() {
        let config = ChitaConfig::default();
        let cmd = IdentityCommand::List;
        let mut config = config;
        let result = cmd_identity(cmd, &mut config, OutputFormat::Human);
        assert!(result.is_ok());
    }
}
