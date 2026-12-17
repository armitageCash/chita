use crate::cli::{OutputFormat, SyncArgs};
use crate::error::{CliError, Result};
use crate::handlers::network::{identity_passphrase, libp2p_identity};
use crate::output::format_output;
use chita_core::ids::ObjectId;
use chita_core::traits::{Index, ObjectKind, ObjectStore, Storage};
use chita_identity::{FsKeystore, Keystore};
use chita_p2p::{
    MeshBehaviourEvent, PrivateMesh, PrivateMeshConfig, SyncRequest, SyncResponse, WireObject,
    WirePullRequest, WireRef,
};
use chita_repository::Repository;
use libp2p::swarm::SwarmEvent;
use libp2p::PeerId;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Debug, Serialize)]
struct SyncReport {
    peers_connected: usize,
    refs_seen: usize,
    refs_updated: usize,
    objects_fetched: usize,
    objects_already_present: usize,
    pull_requests_fetched: usize,
    issues_fetched: usize,
    errors: Vec<String>,
}

pub async fn cmd_sync_async(
    args: SyncArgs,
    repo_path: &Path,
    config: &crate::config_loader::ChitaConfig,
    format: OutputFormat,
) -> Result<String> {
    let repo = Repository::open(repo_path).await?;
    let mesh_config =
        PrivateMeshConfig::try_from(&repo.config().network).map_err(|error| CliError::Generic {
            message: error.to_string(),
        })?;
    mesh_config
        .connectivity()
        .map_err(|error| CliError::Generic { message: error.to_string() })?;

    let identity_name = config.identity.default_identity.as_deref().ok_or_else(|| {
        CliError::Generic {
            message: "no default CHITA identity is configured; run `chita identity use <name>` first".to_string(),
        }
    })?;
    let passphrase = identity_passphrase()?;
    let keystore = FsKeystore::default()?;
    let private_key = keystore.load(identity_name, &passphrase).await?;
    let identity = libp2p_identity(&private_key)?;

    let mut mesh = PrivateMesh::new(mesh_config, identity).map_err(|error| CliError::Generic {
        message: error.to_string(),
    })?;
    mesh.start().map_err(|error| CliError::Generic { message: error.to_string() })?;

    let mut report = SyncReport {
        peers_connected: 0,
        refs_seen: 0,
        refs_updated: 0,
        objects_fetched: 0,
        objects_already_present: 0,
        pull_requests_fetched: 0,
        issues_fetched: 0,
        errors: Vec::new(),
    };

    let mut allowed_peers: std::collections::HashSet<String> = repo
        .config()
        .network
        .allowed_peers
        .iter()
        .cloned()
        .collect();
    let enforce_trust = !allowed_peers.is_empty();
    if !enforce_trust {
        report.errors.push("trust allowlist is empty: syncing with any peer (set `chita trust add <peer_id>` to restrict)".to_string());
    }

    let mut connected: HashSet<PeerId> = HashSet::new();
    let mut pending_object_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_refs_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_pr_list_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_pr_get_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_issue_list_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_issue_get_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut pending_hello_requests: HashSet<libp2p::request_response::OutboundRequestId> = HashSet::new();
    let mut wanted: VecDeque<ObjectId> = VecDeque::new();
    let mut queued_or_seen: HashSet<ObjectId> = HashSet::new();
    let mut refs_by_peer: HashMap<PeerId, Vec<WireRef>> = HashMap::new();
    let list_only = args.list_only;
    let mut initial_peers_requested = false;
    let mut done_waiting_since: Option<tokio::time::Instant> = None;

    let start = tokio::time::Instant::now();
    let overall_deadline = std::time::Duration::from_secs(args.timeout_secs);

    loop {
        if start.elapsed() > overall_deadline {
            report.errors.push("sync timed out".to_string());
            break;
        }

        if !initial_peers_requested && !connected.is_empty() {
            for peer in connected.iter().cloned().collect::<Vec<_>>() {
                let id = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListRefs);
                pending_refs_requests.insert(id);
                let id2 = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListPullRequests);
                pending_pr_list_requests.insert(id2);
                let id3 = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListIssues);
                pending_issue_list_requests.insert(id3);
            }
            initial_peers_requested = true;
        }

        if !list_only {
            while !wanted.is_empty() && pending_object_requests.len() < 32 {
                if let Some(obj_id) = wanted.pop_front() {
                    if repo.storage().object_store().has(&obj_id).await.unwrap_or(false) {
                        report.objects_already_present += 1;
                        continue;
                    }
                    if let Some(peer) = connected.iter().next().cloned() {
                        let req_id = mesh.swarm_mut().behaviour_mut().sync.send_request(
                            &peer,
                            SyncRequest::GetObject { id_hex: obj_id.to_hex() },
                        );
                        pending_object_requests.insert(req_id);
                    } else {
                        wanted.push_front(obj_id);
                        break;
                    }
                }
            }
        }

        let pending_total = pending_refs_requests.len()
            + pending_object_requests.len()
            + pending_pr_list_requests.len()
            + pending_pr_get_requests.len()
            + pending_issue_list_requests.len()
            + pending_issue_get_requests.len()
            + pending_hello_requests.len()
            + wanted.len();
        if initial_peers_requested && pending_total == 0 {
            if done_waiting_since.is_none() {
                done_waiting_since = Some(tokio::time::Instant::now());
            }
            // Keep alive to serve inbound requests from peers.
            if done_waiting_since.unwrap().elapsed() > std::time::Duration::from_secs(15) {
                break;
            }
        } else {
            done_waiting_since = None;
        }

        let timeout = tokio::time::sleep(std::time::Duration::from_millis(200));
        tokio::pin!(timeout);
        tokio::select! {
            _ = &mut timeout => {}
            event = mesh.next_event() => {
                match event {
                    SwarmEvent::ConnectionEstablished { peer_id, .. } => {
                        let peer_str = peer_id.to_string();
                        let is_allowed = allowed_peers.contains(&peer_str);
                        // Do not reject at connection level: an unknown peer may present a valid
                        // one-time invite token in Hello. Request-level gating enforces trust.
                        connected.insert(peer_id);
                        report.peers_connected = connected.len();
                        if initial_peers_requested {
                            // Send Hello (carries our token if we are joining via invite).
                            let hello_id = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer_id, SyncRequest::Hello { token: args.token.clone() });
                            pending_hello_requests.insert(hello_id);
                            let _ = is_allowed; // data requests are sent after HelloOk
                        }
                    }
                    SwarmEvent::ConnectionClosed { peer_id, .. } => {
                        connected.remove(&peer_id);
                        report.peers_connected = connected.len();
                    }
                    SwarmEvent::OutgoingConnectionError { peer_id, error, .. } => {
                        report.errors.push(format!("connection to {:?} failed: {error}", peer_id));
                    }
                    SwarmEvent::Behaviour(MeshBehaviourEvent::Ping(_)) => {}
                    SwarmEvent::Behaviour(MeshBehaviourEvent::Sync(ev)) => match ev {
                        libp2p::request_response::Event::Message { peer, message } => match message {
                            libp2p::request_response::Message::Request { request, channel, .. } => {
                                let peer_str = peer.to_string();
                                let response = if let SyncRequest::Hello { token } = &request {
                                    handle_hello(&repo_path, &peer_str, token.as_deref(), &mut allowed_peers).await
                                } else if enforce_trust && !allowed_peers.contains(&peer_str) {
                                    SyncResponse::Error("peer not trusted".to_string())
                                } else {
                                    serve_sync_request(&repo, repo_path, request).await
                                };
                                let _ = mesh.swarm_mut().behaviour_mut().sync.send_response(channel, response);
                            }
                            libp2p::request_response::Message::Response { request_id, response } => {
                                pending_refs_requests.remove(&request_id);
                                pending_object_requests.remove(&request_id);
                                pending_pr_list_requests.remove(&request_id);
                                pending_pr_get_requests.remove(&request_id);
                                pending_issue_list_requests.remove(&request_id);
                                pending_issue_get_requests.remove(&request_id);
                                pending_hello_requests.remove(&request_id);
                                let peer_str = peer.to_string();
                                let is_hello = matches!(response, SyncResponse::HelloOk { .. } | SyncResponse::HelloDenied(_));
                                if enforce_trust && !allowed_peers.contains(&peer_str) && !is_hello {
                                    report.errors.push(format!("ignored response from untrusted peer {peer_str}"));
                                    continue;
                                }
                                match response {
                                    SyncResponse::Refs(refs) => {
                                        for r in &refs {
                                            // Only mirror heads/tags; never re-namespace remote refs.
                                            if !(r.name.starts_with("refs/heads/") || r.name.starts_with("refs/tags/")) {
                                                continue;
                                            }
                                            let peer_short = short_peer(&peer);
                                            let remote_name = remote_ref_name(&peer_short, &r.name);
                                            if let Ok(target) = ObjectId::from_hex(&r.target_hex) {
                                                let _ = repo.storage().index().set_ref(&remote_name, target).await;
                                                report.refs_updated += 1;
                                                if !list_only {
                                                    enqueue_object(target, &mut wanted, &mut queued_or_seen);
                                                }
                                            }
                                        }
                                        refs_by_peer.insert(peer, refs);
                                    }
                                    SyncResponse::Object(Some(obj)) => {
                                        if let (Ok(id), Some(kind)) = (ObjectId::from_hex(&obj.id_hex), parse_kind(&obj.kind)) {
                                            match repo.storage().object_store().put(kind, &obj.data).await {
                                                Ok(stored) => {
                                                    if stored == id {
                                                        report.objects_fetched += 1;
                                                        if !list_only {
                                                            enqueue_children(kind, &obj.data, &mut wanted, &mut queued_or_seen);
                                                        }
                                                    } else {
                                                        report.errors.push(format!("object hash mismatch for {}", obj.id_hex));
                                                    }
                                                }
                                                Err(e) => report.errors.push(format!("store object {}: {e}", obj.id_hex)),
                                            }
                                        } else {
                                            report.errors.push(format!("invalid object payload {}", obj.id_hex));
                                        }
                                    }
                                    SyncResponse::Object(None) => {}
                                    SyncResponse::PullRequests(ids) => {
                                        for prid in ids {
                                            if let Some(peer2) = connected.iter().next().cloned() {
                                                let req_id = mesh.swarm_mut().behaviour_mut().sync.send_request(
                                                    &peer2,
                                                    SyncRequest::GetPullRequest { id: prid },
                                                );
                                                pending_pr_get_requests.insert(req_id);
                                            }
                                        }
                                    }
                                    SyncResponse::PullRequest(Some(pr)) => {
                                        if safe_pr_id(&pr.id).is_ok() {
                                            let store = chita_pr::PullRequestStore::from_repo(repo_path);
                                            match store.merge_json(&pr.json) {
                                                Ok(_) => { report.pull_requests_fetched += 1; }
                                                Err(e) => { report.errors.push(format!("merge PR {}: {e}", pr.id)); }
                                            }
                                        }
                                    }
                                    SyncResponse::PullRequest(None) => {}
                                    SyncResponse::Issues(ids) => {
                                        for issue_id in ids {
                                            if let Ok(safe) = safe_pr_id(&issue_id) {
                                                let req_id = mesh.swarm_mut().behaviour_mut().sync.send_request(
                                                    &peer,
                                                    SyncRequest::GetIssue { id: safe },
                                                );
                                                pending_issue_get_requests.insert(req_id);
                                            }
                                        }
                                    }
                                    SyncResponse::Issue(Some(issue)) => {
                                        if safe_pr_id(&issue.id).is_ok() {
                                            let store = chita_issue::IssueStore::from_repo(repo_path);
                                            match store.merge_json(&issue.json) {
                                                Ok(_) => { report.issues_fetched += 1; }
                                                Err(e) => { report.errors.push(format!("merge issue {}: {e}", issue.id)); }
                                            }
                                        }
                                    }
                                    SyncResponse::Issue(None) => {}
                                    SyncResponse::HelloOk { .. } => {
                                        // Peer completed hello; trust for this session so responses/requests flow.
                                        allowed_peers.insert(peer_str.clone());
                                        // after hello, request data
                                        let id = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListRefs);
                                        pending_refs_requests.insert(id);
                                        let id2 = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListPullRequests);
                                        pending_pr_list_requests.insert(id2);
                                        let id3 = mesh.swarm_mut().behaviour_mut().sync.send_request(&peer, SyncRequest::ListIssues);
                                        pending_issue_list_requests.insert(id3);
                                    }
                                    SyncResponse::HelloDenied(msg) => {
                                        report.errors.push(format!("hello denied by {}: {}", peer_str, msg));
                                        let _ = mesh.swarm_mut().disconnect_peer_id(peer);
                                    }
                                    SyncResponse::Error(msg) => report.errors.push(msg),
                                }
                            }
                        },
                        libp2p::request_response::Event::OutboundFailure { request_id, error, .. } => {
                            pending_refs_requests.remove(&request_id);
                            pending_object_requests.remove(&request_id);
                            pending_pr_list_requests.remove(&request_id);
                            pending_pr_get_requests.remove(&request_id);
                            report.errors.push(format!("outbound sync request failed: {error}"));
                        }
                        libp2p::request_response::Event::InboundFailure { error, .. } => {
                            report.errors.push(format!("inbound sync request failed: {error}"));
                        }
                        libp2p::request_response::Event::ResponseSent { .. } => {}
                    },
                    _ => {}
                }
            }
        }
    }

    report.refs_seen = refs_by_peer.values().map(|v| v.len()).sum();

    if format == OutputFormat::Human {
        let mut lines = Vec::new();
        lines.push(format!(
            "Sync complete: peers_connected={}, refs_seen={}, refs_updated={}, objects_fetched={}, objects_already_present={}, pull_requests_fetched={}",
            report.peers_connected, report.refs_seen, report.refs_updated, report.objects_fetched, report.objects_already_present, report.pull_requests_fetched
        ));
        for (peer, refs) in &refs_by_peer {
            let short = short_peer(peer);
            for r in refs {
                let target_short = &r.target_hex[..12.min(r.target_hex.len())];
                lines.push(format!("  {} {} -> {}", short, r.name, target_short));
            }
        }
        for e in &report.errors {
            lines.push(format!("  ! {e}"));
        }
        return Ok(lines.join("\n"));
    }

    format_output(&report, format)
}

async fn handle_hello(
    repo_path: &Path,
    peer_str: &str,
    token: Option<&str>,
    allowed_peers: &mut HashSet<String>,
) -> SyncResponse {
    let chita_dir = repo_path.join(".chita");
    let fs = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs,
        Err(e) => return SyncResponse::HelloDenied(format!("storage error: {e}")),
    };
    let mut cfg = match fs.config_store().load().await {
        Ok(c) => c,
        Err(e) => return SyncResponse::HelloDenied(format!("config error: {e}")),
    };

    // If a valid one-time token is presented, consume it and persist trust.
    if let Some(token) = token {
        let now = chrono::Utc::now().to_rfc3339();
        let mut matched = false;
        if let Some(rec) = cfg
            .network
            .invite_token_records
            .iter_mut()
            .find(|r| r.token == token && r.revoked_at.is_none() && r.consumed_at.is_none())
        {
            rec.consumed_at = Some(now.clone());
            rec.consumed_by = Some(peer_str.to_string());
            matched = true;
        }
        if !matched {
            if let Some(pos) = cfg.network.invite_tokens.iter().position(|t| t == token) {
                cfg.network.invite_tokens.remove(pos);
                matched = true;
            }
        }
        if matched {
            if !cfg.network.allowed_peers.iter().any(|p| p == peer_str) {
                cfg.network.allowed_peers.push(peer_str.to_string());
                cfg.network.allowed_peers.sort();
            }
            // also remove legacy duplicate if present
            cfg.network.invite_tokens.retain(|t| t != token);
            if let Err(e) = fs.config_store().save(&cfg).await {
                return SyncResponse::HelloDenied(format!("could not save config: {e}"));
            }
            allowed_peers.insert(peer_str.to_string());
            return SyncResponse::HelloOk { peer_id: Some(peer_str.to_string()) };
        }
    }

    // already allowed (config or session)
    if allowed_peers.contains(peer_str) || cfg.network.allowed_peers.iter().any(|p| p == peer_str) {
        allowed_peers.insert(peer_str.to_string());
        return SyncResponse::HelloOk { peer_id: Some(peer_str.to_string()) };
    }

    // if allowlist is empty, open mode
    if cfg.network.allowed_peers.is_empty() {
        allowed_peers.insert(peer_str.to_string());
        return SyncResponse::HelloOk { peer_id: Some(peer_str.to_string()) };
    }

    SyncResponse::HelloDenied("peer not trusted and no valid invite token".to_string())
}

async fn serve_sync_request(repo: &Repository, repo_path: &Path, req: SyncRequest) -> SyncResponse {
    match req {
        SyncRequest::Hello { .. } => SyncResponse::HelloDenied("hello must be handled before data requests".to_string()),
        SyncRequest::ListRefs => {
            let mut refs = Vec::new();
            for prefix in ["refs/heads/", "refs/tags/"] {
                match repo.storage().index().list_refs(prefix).await {
                    Ok(mut batch) => refs.append(&mut batch),
                    Err(e) => return SyncResponse::Error(e.to_string()),
                }
            }
            SyncResponse::Refs(
                refs.into_iter()
                    .map(|r| WireRef {
                        name: r.name,
                        target_hex: r.target.to_hex(),
                        symbolic: r.symbolic,
                        symbolic_target: r.symbolic_target,
                    })
                    .collect(),
            )
        }
        SyncRequest::GetObject { id_hex } => {
            let Ok(id) = ObjectId::from_hex(&id_hex) else {
                return SyncResponse::Error("invalid id".to_string());
            };
            // Read directly from FS object layout to avoid opening a second storage pool.
            let objects_root = repo_path.join(".chita").join("objects");
            let hex = id.to_hex();
            let (a, b) = hex.split_at(2);
            let mut found: Option<(ObjectKind, Vec<u8>)> = None;
            for kind in [ObjectKind::Commit, ObjectKind::Tree, ObjectKind::Blob, ObjectKind::Tag] {
                let path = objects_root.join(kind.as_str()).join(a).join(b);
                if let Ok(data) = tokio::fs::read(&path).await {
                    found = Some((kind, data));
                    break;
                }
            }
            match found {
                Some((kind, data)) => SyncResponse::Object(Some(WireObject {
                    id_hex: id.to_hex(),
                    kind: kind.as_str().to_string(),
                    data,
                })),
                None => SyncResponse::Object(None),
            }
        }
        SyncRequest::ListPullRequests => {
            let dir = repo_path.join(".chita").join("pull-requests");
            let mut ids = Vec::new();
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                while let Ok(Some(entry)) = rd.next_entry().await {
                    if let Some(name) = entry.file_name().to_str() {
                        if let Some(id) = name.strip_suffix(".json") {
                            ids.push(id.to_string());
                        }
                    }
                }
            }
            ids.sort();
            SyncResponse::PullRequests(ids)
        }
        SyncRequest::GetPullRequest { id } => {
            let Ok(safe) = safe_pr_id(&id) else {
                return SyncResponse::Error("invalid pr id".to_string());
            };
            let path = repo_path.join(".chita").join("pull-requests").join(format!("{safe}.json"));
            match tokio::fs::read_to_string(&path).await {
                Ok(json) => SyncResponse::PullRequest(Some(WirePullRequest { id: safe, json })),
                Err(_) => SyncResponse::PullRequest(None),
            }
        }
        SyncRequest::ListIssues => {
            let dir = repo_path.join(".chita").join("issues");
            let mut ids = Vec::new();
            if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("json") {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            if let Ok(safe) = safe_pr_id(stem) {
                                ids.push(safe);
                            }
                        }
                    }
                }
            }
            ids.sort();
            SyncResponse::Issues(ids)
        }
        SyncRequest::GetIssue { id } => {
            let Ok(safe) = safe_pr_id(&id) else {
                return SyncResponse::Error("invalid issue id".to_string());
            };
            let path = repo_path.join(".chita").join("issues").join(format!("{safe}.json"));
            match tokio::fs::read_to_string(&path).await {
                Ok(json) => SyncResponse::Issue(Some(chita_p2p::sync::WireIssue { id: safe, json })),
                Err(_) => SyncResponse::Issue(None),
            }
        }
    }
}

fn enqueue_object(id: ObjectId, wanted: &mut VecDeque<ObjectId>, seen: &mut HashSet<ObjectId>) {
    if seen.insert(id) {
        wanted.push_back(id);
    }
}

fn parse_kind(s: &str) -> Option<ObjectKind> {
    match s {
        "commit" => Some(ObjectKind::Commit),
        "tree" => Some(ObjectKind::Tree),
        "blob" => Some(ObjectKind::Blob),
        "tag" => Some(ObjectKind::Tag),
        _ => None,
    }
}

fn short_peer(peer: &PeerId) -> String {
    let s = peer.to_base58();
    s.chars().take(8).collect()
}

fn remote_ref_name(peer_short: &str, ref_name: &str) -> String {
    let suffix = ref_name.strip_prefix("refs/").unwrap_or(ref_name);
    format!("refs/remotes/{peer_short}/{suffix}")
}

fn safe_pr_id(id: &str) -> std::result::Result<String, ()> {
    if id.is_empty() || id.len() > 128 {
        return Err(());
    }
    if id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        Ok(id.to_string())
    } else {
        Err(())
    }
}

fn enqueue_children(kind: ObjectKind, data: &[u8], wanted: &mut VecDeque<ObjectId>, seen: &mut HashSet<ObjectId>) {
    match kind {
        ObjectKind::Commit => {
            if let Ok(commit) = chita_protocol::codecs::from_cbor::<chita_protocol::objects::Commit>(data) {
                enqueue_object(ObjectId::from(commit.tree_id()), wanted, seen);
                for p in commit.parent_ids() {
                    enqueue_object(ObjectId::from(*p), wanted, seen);
                }
            }
        }
        ObjectKind::Tree => {
            if let Ok(tree) = chita_protocol::codecs::from_cbor::<chita_protocol::objects::Tree>(data) {
                for entry in tree.entries() {
                    enqueue_object(entry.object_id, wanted, seen);
                }
            }
        }
        ObjectKind::Blob | ObjectKind::Tag => {}
    }
}
