use crate::error::{CliError, Result};
use chita_identity::{FsKeystore, Keystore};
use chita_p2p::{MeshBehaviourEvent, PrivateMesh, PrivateMeshConfig};
use chita_repository::Repository;
use libp2p::swarm::SwarmEvent;
use std::path::Path;
use zeroize::Zeroize;

pub async fn cmd_network_connect_async(
    repo_path: &Path,
    default_identity: Option<&str>,
) -> Result<String> {
    let repo = Repository::open(repo_path).await?;
    let mesh_config =
        PrivateMeshConfig::try_from(&repo.config().network).map_err(|error| CliError::Generic {
            message: error.to_string(),
        })?;

    mesh_config
        .connectivity()
        .map_err(|error| CliError::Generic {
            message: error.to_string(),
        })?;
    let identity_name = default_identity.ok_or_else(|| CliError::Generic {
        message: "no default CHITA identity is configured; run `chita identity use <name>` first"
            .to_string(),
    })?;
    let passphrase = identity_passphrase()?;
    let keystore = FsKeystore::default()?;
    let private_key = keystore.load(identity_name, &passphrase).await?;
    let identity = libp2p_identity(&private_key)?;

    let mut mesh = PrivateMesh::new(mesh_config, identity).map_err(|error| CliError::Generic {
        message: error.to_string(),
    })?;
    mesh.start().map_err(|error| CliError::Generic {
        message: error.to_string(),
    })?;

    println!(
        "Connecting as {} to configured private peers. Press Ctrl+C to stop.",
        mesh.local_peer_id()
    );
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            event = mesh.next_event() => match event {
                SwarmEvent::NewListenAddr { address, .. } => {
                    println!("Listening on {address}");
                }
                SwarmEvent::ConnectionEstablished { peer_id, .. } => {
                    println!("Connected to {peer_id}");
                }
                SwarmEvent::ConnectionClosed { peer_id, .. } => {
                    println!("Disconnected from {peer_id}");
                }
                SwarmEvent::OutgoingConnectionError { peer_id, error, .. } => {
                    eprintln!("Connection to {peer_id:?} failed: {error}");
                }
                SwarmEvent::Behaviour(MeshBehaviourEvent::Ping(event)) => match event.result {
                    Ok(round_trip_time) => {
                        println!("Peer {} responded in {round_trip_time:?}", event.peer);
                    }
                    Err(error) => {
                        eprintln!("Peer {} ping failed: {error}", event.peer);
                    }
                },
                SwarmEvent::Behaviour(MeshBehaviourEvent::Sync(_)) => {
                    // Sync protocol handled by `chita sync`.
                }
                _ => {}
            },
            result = &mut shutdown => {
                result.map_err(CliError::Io)?;
                return Ok("Private network connection stopped.".to_string());
            }
        }
    }
}

pub(crate) fn libp2p_identity(
    private_key: &chita_identity::PrivateKey,
) -> Result<libp2p::identity::Keypair> {
    let mut key_material = private_key.to_bytes();
    let identity = libp2p::identity::Keypair::ed25519_from_bytes(&mut key_material);
    key_material.zeroize();
    identity.map_err(|error| CliError::Generic {
        message: format!("failed to load CHITA identity as a libp2p key: {error}"),
    })
}

pub(crate) fn identity_passphrase() -> Result<String> {
    if let Ok(passphrase) = std::env::var("CHITA_KEYSTORE_PASS") {
        if !passphrase.is_empty() {
            return Ok(passphrase);
        }
    }

    crate::passphrase::prompt_passphrase_no_confirm("Enter passphrase for CHITA identity: ")
}

#[derive(serde::Serialize)]
struct NetworkSetupOutput {
    message: String,
    listen_addr: String,
    local_peer_id: String,
    invite_url: String,
}

#[derive(serde::Serialize)]
struct NetworkInviteOutput {
    listen_addr: String,
    local_peer_id: String,
    invite_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    one_time: bool,
}

pub async fn cmd_network_setup_async(
    repo_path: &Path,
    ip: Option<String>,
    port: u16,
    config: &crate::config_loader::ChitaConfig,
    format: crate::cli::OutputFormat,
) -> Result<String> {
    let repo = Repository::open(repo_path).await?;
    let ip = match ip {
        Some(ip) if !ip.trim().is_empty() => ip.trim().to_string(),
        _ => detect_netbird_ip().ok_or_else(|| CliError::Generic {
            message: "could not auto-detect NetBird IP (100.64.0.0/10). Pass --ip <IP>".to_string(),
        })?,
    };
    let listen_addr = format!("/ip4/{}/tcp/{}", ip, port);

    // persist to storage config
    let mut core_cfg = repo.config().clone();
    core_cfg.network.listen_addr = Some(listen_addr.clone());
    save_storage_config(repo_path, &core_cfg).await?;

    let (peer_id, invite_url) = local_invite(repo_path, config, &listen_addr, None).await?;
    let out = NetworkSetupOutput {
        message: "Network configured".to_string(),
        listen_addr,
        local_peer_id: peer_id,
        invite_url,
    };
    crate::output::format_output(&out, format)
}

pub async fn cmd_network_invite_async(
    repo_path: &Path,
    config: &crate::config_loader::ChitaConfig,
    format: crate::cli::OutputFormat,
    one_time: bool,
) -> Result<String> {
    let repo = Repository::open(repo_path).await?;
    let listen_addr = repo.config().network.listen_addr.clone().ok_or_else(|| CliError::Generic {
        message: "network.listen_addr is not configured; run `chita network setup` first".to_string(),
    })?;

    let token = if one_time {
        let t = uuid::Uuid::new_v4().simple().to_string();
        let mut core_cfg = repo.config().clone();
        // refresh from storage to avoid clobbering
        let chita_dir = repo_path.join(".chita");
        if let Ok(fs) = chita_storage::FsStorage::open(&chita_dir).await {
            if let Ok(c) = fs.config_store().load().await { core_cfg = c; }
        }
        let created_by = config.identity.default_identity.clone();
        core_cfg.network.invite_token_records.push(chita_core::config::InviteTokenRecord {
            token: t.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
            created_by,
            revoked_at: None,
            consumed_at: None,
            consumed_by: None,
        });
        save_storage_config(repo_path, &core_cfg).await?;
        Some(t)
    } else {
        None
    };

    let (local_peer_id, invite_url) = local_invite(repo_path, config, &listen_addr, token.as_deref()).await?;
    let out = NetworkInviteOutput { listen_addr, local_peer_id, invite_url, token, one_time };
    crate::output::format_output(&out, format)
}

async fn local_invite(
    repo_path: &Path,
    config: &crate::config_loader::ChitaConfig,
    listen_addr: &str,
    token: Option<&str>,
) -> Result<(String, String)> {
    let identity_name = config.identity.default_identity.as_deref().ok_or_else(|| CliError::Generic {
        message: "no default CHITA identity is configured; run `chita identity use <name>` first".to_string(),
    })?;
    let passphrase = identity_passphrase()?;
    let keystore = FsKeystore::default()?;
    let private_key = keystore.load(identity_name, &passphrase).await?;
    let identity = libp2p_identity(&private_key)?;
    let peer_id = identity.public().to_peer_id().to_string();
    let (ip, port) = parse_listen_addr(listen_addr)?;
    let repo_name = repo_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");
    let mut invite_url = format!("chita://{}@{}:{}/{}", peer_id, ip, port, repo_name);
    if let Some(token) = token {
        invite_url.push_str("?token=");
        invite_url.push_str(token);
    }
    Ok((peer_id, invite_url))
}

fn parse_listen_addr(addr: &str) -> Result<(String, u16)> {
    // expected /ip4/<ip>/tcp/<port>
    let parts: Vec<&str> = addr.trim().trim_start_matches('/').split('/').collect();
    if parts.len() >= 4 && parts[0] == "ip4" && parts[2] == "tcp" {
        let ip = parts[1].to_string();
        let port: u16 = parts[3].parse().map_err(|_| CliError::Generic { message: format!("invalid port in listen_addr: {addr}") })?;
        return Ok((ip, port));
    }
    Err(CliError::Generic { message: format!("unsupported listen_addr format: {addr}") })
}

fn detect_netbird_ip() -> Option<String> {
    // Windows: parse ipconfig
    if cfg!(windows) {
        let out = std::process::Command::new("ipconfig").output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let line = line.trim();
            if let Some((_, val)) = line.split_once(':') {
                let ip = val.trim().trim();
                if is_netbird_ip(ip) {
                    return Some(ip.to_string());
                }
            }
        }
    } else {
        let out = std::process::Command::new("sh").arg("-c").arg("ip -4 -o addr show 2>/dev/null || ifconfig 2>/dev/null").output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        for token in text.split_whitespace() {
            let candidate = token.split('/').next().unwrap_or(token);
            if is_netbird_ip(candidate) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn is_netbird_ip(ip: &str) -> bool {
    let parts: Vec<u8> = ip.split('.').filter_map(|p| p.parse().ok()).collect();
    if parts.len() != 4 { return false; }
    // Netbird uses 100.64.0.0/10 (CGNAT)
    parts[0] == 100 && (parts[1] >= 64 && parts[1] <= 127)
}

async fn save_storage_config(repo_path: &Path, cfg: &chita_core::config::ChitaConfig) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::config::ChitaConfig;
    use chita_identity::PrivateKey;
    use tempfile::TempDir;

    #[test]
    fn libp2p_transport_identity_matches_chita_public_key() {
        let private_key = PrivateKey::generate();
        let transport_identity = libp2p_identity(&private_key).unwrap();
        let transport_public = transport_identity
            .public()
            .try_into_ed25519()
            .unwrap()
            .to_bytes();

        assert_eq!(transport_public, private_key.public_key().to_bytes());
    }

    #[tokio::test]
    async fn connect_reports_unavailable_without_bootstrap_before_identity_prompt() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let mut config = ChitaConfig::default();
        config.network.listen_addr = Some("/ip4/100.100.0.10/tcp/4001".to_string());
        chita_repository::Repository::init(&repo_path, config)
            .await
            .unwrap();

        let error = cmd_network_connect_async(&repo_path, None)
            .await
            .unwrap_err();

        assert!(error.to_string().contains("no private bootstrap peers"));
    }
}
