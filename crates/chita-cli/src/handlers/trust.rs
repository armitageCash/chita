use crate::cli::{OutputFormat, TrustCommand};
use crate::error::{CliError, Result};
use crate::handlers::network::{identity_passphrase, libp2p_identity};
use crate::output::format_output;
use chita_identity::{FsKeystore, Keystore};
use chita_repository::Repository;
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct TrustList {
    allowed_peers: Vec<String>,
}

#[derive(Serialize)]
struct TrustLocal {
    identity: String,
    peer_id: String,
}

pub async fn cmd_trust_async(
    command: TrustCommand,
    repo_path: &Path,
    config: &crate::config_loader::ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let repo = Repository::open(repo_path).await?;

    match command {
        TrustCommand::List => {
            let cfg = repo.storage().config();
            format_output(&TrustList { allowed_peers: cfg.network.allowed_peers.clone() }, format)
        }
        TrustCommand::Add { peer_id } => {
            let peer_id = peer_id.trim().to_string();
            if peer_id.is_empty() {
                return Err(CliError::Generic { message: "peer_id cannot be empty".to_string() });
            }
            if peer_id.parse::<libp2p::PeerId>().is_err() {
                return Err(CliError::Generic { message: format!("invalid libp2p peer id: {peer_id}") });
            }
            let mut cfg = repo.storage().config();
            if !cfg.network.allowed_peers.iter().any(|p| p == &peer_id) {
                cfg.network.allowed_peers.push(peer_id.clone());
                cfg.network.allowed_peers.sort();
                save_repo_config(repo_path, &cfg).await?;
            }
            format_output(&serde_json::json!({"message": "peer added to trust allowlist", "peer_id": peer_id}), format)
        }
        TrustCommand::Remove { peer_id } => {
            let mut cfg = repo.storage().config();
            let before = cfg.network.allowed_peers.len();
            cfg.network.allowed_peers.retain(|p| p != &peer_id);
            if cfg.network.allowed_peers.len() != before {
                save_repo_config(repo_path, &cfg).await?;
            }
            format_output(&serde_json::json!({"message": "peer removed from trust allowlist", "peer_id": peer_id}), format)
        }
        TrustCommand::Local => {
            let identity_name = config.identity.default_identity.as_deref().ok_or_else(|| CliError::Generic {
                message: "no default CHITA identity is configured; run `chita identity use <name>` first".to_string(),
            })?;
            let passphrase = identity_passphrase()?;
            let keystore = FsKeystore::default()?;
            let private_key = keystore.load(identity_name, &passphrase).await?;
            let identity = libp2p_identity(&private_key)?;
            let peer_id = identity.public().to_peer_id().to_string();
            format_output(&TrustLocal { identity: identity_name.to_string(), peer_id }, format)
        }
    }
}

async fn save_repo_config(repo_path: &Path, cfg: &chita_core::config::ChitaConfig) -> Result<()> {
    let chita_dir = repo_path.join(".chita");
    let fs = chita_storage::FsStorage::open(&chita_dir)
        .await
        .map_err(|e| CliError::Generic { message: e.to_string() })?;
    fs.config_store()
        .save(cfg)
        .await
        .map_err(|e| CliError::Generic { message: e.to_string() })?;
    Ok(())
}
