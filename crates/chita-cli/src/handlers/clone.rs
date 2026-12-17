use crate::cli::{CloneArgs, OutputFormat};
use crate::config_loader::ChitaConfig;
use crate::error::{CliError, Result};
use crate::output::format_output;
use chita_core::config::ChitaConfig as CoreConfig;
use chita_repository::Repository;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct CloneSource {
    peer_id: String,
    ip: String,
    port: u16,
    name: Option<String>,
    token: Option<String>,
}

fn parse_chita_url(url: &str) -> std::result::Result<CloneSource, String> {
    let rest = url.strip_prefix("chita://").ok_or_else(|| "URL must start with chita://".to_string())?;
    let (rest, token) = match rest.split_once('?') {
        Some((r, q)) => {
            let mut token = None;
            for pair in q.split('&') {
                if let Some((k,v)) = pair.split_once('=') {
                    if k == "token" && !v.is_empty() { token = Some(v.to_string()); }
                }
            }
            (r, token)
        }
        None => (rest, None),
    };
    let (hostpart, name) = match rest.split_once('/') {
        Some((h, n)) if !n.is_empty() => (h, Some(n.trim_end_matches('/').to_string())),
        _ => (rest, None),
    };
    let (peer_id, addr) = hostpart.split_once('@').ok_or_else(|| "URL must be chita://<peerId>@<ip>:<port>[/name]".to_string())?;
    let peer_id = peer_id.trim().to_string();
    if peer_id.is_empty() { return Err("peerId is empty".to_string()); }
    // validate peer id
    peer_id.parse::<libp2p::PeerId>().map_err(|e| format!("invalid peerId: {e}"))?;

    let (ip, port_str) = addr.rsplit_once(':').ok_or_else(|| "address must be <ip>:<port>".to_string())?;
    let ip = ip.trim().to_string();
    let port: u16 = port_str.trim().parse().map_err(|_| "invalid port".to_string())?;
    if ip.is_empty() { return Err("ip is empty".to_string()); }

    Ok(CloneSource { peer_id, ip, port, name, token })
}

#[derive(Serialize)]
struct CloneOutput {
    message: String,
    repo_path: String,
    peer_id: String,
    bootstrap: String,
    branch: String,
    checked_out: bool,
}

pub async fn cmd_clone_async(
    args: CloneArgs,
    config: &ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let source = parse_chita_url(&args.url).map_err(|e| CliError::Generic { message: format!("invalid clone URL: {e}") })?;

    // require identity
    if config.identity.default_identity.is_none() {
        return Err(CliError::Generic {
            message: "no default CHITA identity is configured; run `chita identity use <name>` first".to_string(),
        });
    }

    let target: PathBuf = if let Some(p) = args.path {
        p
    } else if let Some(name) = &source.name {
        PathBuf::from(name)
    } else {
        PathBuf::from(format!("chita-{}", &source.peer_id[..8.min(source.peer_id.len())]))
    };

    if target.exists() {
        // allow only empty dir? keep simple: error if exists
        let meta = std::fs::metadata(&target)?;
        if meta.is_dir() {
            let mut entries = std::fs::read_dir(&target)?;
            if entries.next().is_some() {
                return Err(CliError::Generic { message: format!("target path '{}' already exists and is not empty", target.display()) });
            }
        } else {
            return Err(CliError::Generic { message: format!("target path '{}' already exists", target.display()) });
        }
    } else {
        std::fs::create_dir_all(&target)?;
    }

    // init repo
    let mut core_config = CoreConfig::default();
    core_config.network.bootstrap_peers = vec![format!("/ip4/{}/tcp/{}", source.ip, source.port)];
    core_config.network.allowed_peers = vec![source.peer_id.clone()];
    // pick an ephemeral local listen port on same netbird interface as source
    let listen_port = std::net::TcpListener::bind((source.ip.as_str(), 0))
        .map(|l| l.local_addr().map(|a| a.port()).unwrap_or(0))
        .unwrap_or(0);
    if listen_port > 0 {
        core_config.network.listen_addr = Some(format!("/ip4/{}/tcp/{}", source.ip, listen_port));
    }
    let repo = Repository::init(&target, core_config.clone()).await?;

    // persist network config into storage (init may have stored default; ensure ours is saved)
    save_network_config(repo.path(), &core_config).await?;

    // run sync by invoking sync handler logic; reuse cmd_sync_async
    let sync_args = crate::cli::SyncArgs { list_only: false, timeout_secs: 20, token: source.token.clone() };
    // Need a config that has identity.default_identity; we have it.
    let sync_config = config.clone();
    // ensure repo path context doesn't break; cmd_sync_async loads repo by path
    let _sync_output = crate::handlers::sync::cmd_sync_async(sync_args, &target, &sync_config, OutputFormat::Json).await?;

    // create local branch from remote ref and checkout
    let peer_short = &source.peer_id[..8.min(source.peer_id.len())];
    let remote_ref = format!("refs/remotes/{}/heads/{}", peer_short, args.branch);
    let checked_out = match repo.storage().index().resolve_ref(&remote_ref).await {
        Ok(Some(oid)) => {
            let branch_ref = format!("refs/heads/{}", args.branch);
            // set local branch ref
            repo.storage().index().set_ref(&branch_ref, oid).await
                .map_err(|e| CliError::Generic { message: e.to_string() })?;
            // set HEAD symbolic
            // checkout will work if we use repo.checkout
            match repo.checkout(&args.branch, false).await {
                Ok(_) => true,
                Err(e) => {
                    // branch ref is set but checkout failed; still partial success
                    return Err(CliError::Generic { message: format!("cloned and synced, but checkout failed: {e}") });
                }
            }
        }
        Ok(None) => false,
        Err(e) => return Err(CliError::Generic { message: format!("failed to resolve remote ref {remote_ref}: {e}") }),
    };

    let output = CloneOutput {
        message: if checked_out {
            format!("Cloned repository into '{}' (branch '{}')", target.display(), args.branch)
        } else {
            format!("Cloned repository into '{}' (synced, but remote branch '{}' not found; refs remotas disponibles)", target.display(), args.branch)
        },
        repo_path: target.display().to_string(),
        peer_id: source.peer_id,
        bootstrap: format!("/ip4/{}/tcp/{}", source.ip, source.port),
        branch: args.branch,
        checked_out,
    };
    format_output(&output, format)
}

async fn save_network_config(repo_path: &Path, cfg: &CoreConfig) -> Result<()> {
    let chita_dir = repo_path.join(".chita");
    let fs = chita_storage::FsStorage::open(&chita_dir)
        .await
        .map_err(|e| CliError::Generic { message: e.to_string() })?;
    fs.config_store().save(cfg)
        .await
        .map_err(|e| CliError::Generic { message: e.to_string() })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_clone_url_ok() {
        let s = parse_chita_url("chita://12D3KooWQwaAJtdYQZXuJZnDAAuDQ7k1ELSBomWGyt32JVxk7JVD@100.110.134.120:45100/myrepo").unwrap();
        assert_eq!(s.ip, "100.110.134.120");
        assert_eq!(s.port, 45100);
        assert_eq!(s.name.as_deref(), Some("myrepo"));
    }
}
