use crate::{
    error::{CliError, Result},
    handlers::network::{identity_passphrase, libp2p_identity},
};
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use chita_identity::{FsKeystore, Keystore};
use chita_p2p::{MeshBehaviourEvent, PrivateMesh, PrivateMeshConfig};
use chita_pr::PullRequestStore;
use chita_protocol::{
    objects::{Commit, FileMode, Tree},
    TreeEntry,
};
use chita_repository::{Repository, RepositoryError, WorktreeChange};
use futures::{stream, Stream};
use libp2p::swarm::SwarmEvent;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::{
    collections::BTreeMap,
    convert::Infallible,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, RwLock},
};

const DASHBOARD_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/dashboard.html"));
const DASHBOARD_MANIFEST: &str = include_str!("../../../apps/admin/public/manifest.webmanifest");
const ICON_16: &[u8] = include_bytes!("../../../apps/admin/public/icons/favicon-16.png");
const ICON_32: &[u8] = include_bytes!("../../../apps/admin/public/icons/favicon-32.png");
const ICON_48: &[u8] = include_bytes!("../../../apps/admin/public/icons/favicon-48.png");
const ICON_72: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-72.png");
const ICON_96: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-96.png");
const ICON_128: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-128.png");
const ICON_144: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-144.png");
const ICON_152: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-152.png");
const ICON_192: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-192.png");
const ICON_384: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-384.png");
const ICON_512: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-512.png");
const ICON_1024: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-1024.png");
const ICON_MASKABLE_192: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-maskable-192.png");
const ICON_MASKABLE_512: &[u8] = include_bytes!("../../../apps/admin/public/icons/icon-maskable-512.png");
const ICON_APPLE: &[u8] = include_bytes!("../../../apps/admin/public/icons/apple-touch-icon.png");

const RECENT_COMMIT_LIMIT: usize = 20;
const MAX_FILE_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_DIFF_FILE_BYTES: usize = 256 * 1024;
const MAX_COMMIT_DIFF_BYTES: usize = 2 * 1024 * 1024;
const MAX_COMMIT_DIFF_FILES: usize = 200;
const MAX_TREE_DIFF_ENTRIES: usize = 5_000;
const OVERVIEW_CACHE_TTL: Duration = Duration::from_secs(5);
const LIVE_SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct DashboardState {
    repo: Repository,
    network: std::sync::Arc<RwLock<NetworkSnapshot>>,
    auth: DashboardAuth,
    overview_cache: std::sync::Arc<RwLock<Option<CachedOverview>>>,
    overview_refresh: std::sync::Arc<Mutex<()>>,
    peer_requests: std::sync::Arc<RwLock<std::collections::BTreeMap<String, PeerRequest>>>,
}

#[derive(Clone)]
struct DashboardAuth {
    token: String,
    identity_name: String,
    exchanged: std::sync::Arc<AtomicBool>,
}

#[derive(Clone)]
struct CachedOverview {
    value: DashboardOverview,
    updated_at: Instant,
}

#[derive(Clone, Debug, Serialize)]
struct DashboardOverview {
    repository: String,
    repository_path: String,
    repository_url: String,
    current_branch: Option<String>,
    branches: Vec<BranchSummary>,
    staged: Vec<ChangedPath>,
    unstaged: Vec<ChangedPath>,
    untracked: Vec<String>,
    commits: Vec<CommitSummary>,
}

#[derive(Clone, Debug, Serialize)]
struct BranchSummary {
    name: String,
    target_commit: String,
    is_current: bool,
}

#[derive(Clone, Debug, Serialize)]
struct ChangedPath {
    path: String,
    status: String,
}

#[derive(Clone, Debug, Serialize)]
struct CommitSummary {
    id: String,
    short_id: String,
    message: String,
    author: String,
    timestamp: String,
    #[serde(default)]
    parent_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum NetworkState {
    Checking,
    NotConfigured,
    Connecting,
    Connected,
    Error,
}

#[derive(Clone, Debug, Serialize)]
struct NetworkSnapshot {
    state: NetworkState,
    message: String,
    local_peer_id: Option<String>,
    peers: Vec<PeerSnapshot>,
}

#[derive(Clone, Debug, Serialize)]
struct PeerSnapshot {
    peer_id: String,
    connected: bool,
    latency_ms: Option<u128>,
    last_error: Option<String>,
    #[serde(default)]
    alias: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
struct PeerRequest {
    peer_id: String,
    first_seen_at: String,
    last_seen_at: String,
    connected: bool,
    trusted: bool,
    dismissed: bool,
    #[serde(default)]
    alias: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
struct DashboardSnapshot {
    overview: DashboardOverview,
    network: NetworkSnapshot,
    timestamp: String,
}

#[derive(Clone, Debug, Serialize)]
struct TreeEntrySummary {
    name: String,
    path: String,
    kind: &'static str,
    object_id: String,
}

#[derive(Clone, Debug, Serialize)]
struct TreeListing {
    revision: String,
    path: String,
    entries: Vec<TreeEntrySummary>,
}

#[derive(Clone, Debug, Serialize)]
struct BlobPreview {
    path: String,
    content: String,
}

#[derive(Clone, Debug, Serialize)]
struct CommitDetails {
    commit: CommitSummary,
    parent_id: Option<String>,
    files: Vec<CommitFileChange>,
    insertions: usize,
    deletions: usize,
    truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
struct CommitFileChange {
    path: String,
    status: &'static str,
    additions: usize,
    deletions: usize,
    binary: bool,
    truncated: bool,
    diff: Option<String>,
}

#[derive(Clone)]
struct TreeFile {
    object_id: chita_core::ids::ObjectId,
    mode: FileMode,
}

#[derive(Clone, Debug, Serialize)]
struct DashboardSession {
    identity_name: String,
}

#[derive(Clone, Debug, Serialize)]
struct PullRequestDetail {
    pull_request: chita_pr::PullRequest,
    comparison: PullRequestComparison,
}

#[derive(Clone, Debug, Serialize)]
struct PullRequestComparison {
    source_exists: bool,
    target_exists: bool,
    source_commit: Option<String>,
    target_commit: Option<String>,
    ahead_by: usize,
    behind_by: usize,
    merge_kind: String,
    can_merge: bool,
    merge_block_reason: Option<String>,
    commits: Vec<CommitSummary>,
    files: Vec<CommitFileChange>,
    insertions: usize,
    deletions: usize,
    truncated: bool,
    conflicts: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CreatePullRequestBody {
    title: String,
    source_branch: String,
    target_branch: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    assignee: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateCommentBody {
    body: String,
}

#[derive(Debug, Deserialize)]
struct SetAssigneeBody {
    #[serde(default)]
    assignee: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateIssueBody {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    labels: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CreateIssueCommentBody {
    body: String,
}

#[derive(Debug, Deserialize)]
struct UpdateCommentBody {
    body: String,
}

#[derive(Debug, Deserialize)]
struct SetIssueAssigneeBody {
    #[serde(default)]
    assignee: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SetIssueLabelsBody {
    #[serde(default)]
    labels: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateIssueBody {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    body: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TrustPeerBody {
    peer_id: String,
}


#[derive(Debug, Deserialize)]
struct SetPeerAliasBody {
    peer_id: String,
    #[serde(default)]
    alias: Option<String>,
}

#[derive(Debug, Serialize)]
struct TrustInfo {
    allowed_peers: Vec<String>,
    local_peer_id: Option<String>,
    listen_addr: Option<String>,
    invite_url: Option<String>,
    #[serde(default)]
    peer_aliases: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    node_role: String,
}

#[derive(Debug, Deserialize)]
struct AuthExchange {
    token: String,
}

#[derive(Debug, Deserialize)]
struct TreeQuery {
    revision: Option<String>,
    path: Option<String>,
}

pub async fn run(repo_path: PathBuf) -> Result<()> {
    let repo = Repository::open(&repo_path).await?;
    // The CLI stores `identity.default_identity` in the global/local config files, while the
    // repository exposes the copy persisted at initialization. Honor both so `chita identity use`
    // unlocks Admin without requiring a second configuration step.
    let cli_config = crate::config_loader::load_config(&repo_path, None)?;
    let identity_name = default_identity(
        cli_config.identity.default_identity.clone(),
        repo.config().identity.default_identity.clone(),
    )
    .ok_or_else(|| CliError::Generic {
        message: "Chita Admin requires a default identity; run `chita identity use <name>` first"
            .to_string(),
    })?;
    let passphrase = zeroize::Zeroizing::new(identity_passphrase()?);
    let keystore = FsKeystore::default()?;
    let private_key = keystore.load(&identity_name, &passphrase).await?;
    let identity = libp2p_identity(&private_key)?;
    drop(private_key);
    let auth = DashboardAuth {
        token: uuid::Uuid::new_v4().simple().to_string(),
        identity_name,
        exchanged: std::sync::Arc::new(AtomicBool::new(false)),
    };
    let listener = bind_loopback().await.map_err(CliError::Io)?;
    let address = listener.local_addr().map_err(CliError::Io)?;
    let url = format!("http://{address}/#chita_session={}", auth.token);
    let local_peer_id = Some(libp2p::PeerId::from(identity.public()).to_string());
    let network = std::sync::Arc::new(RwLock::new(NetworkSnapshot {
        state: NetworkState::Checking,
        message: "Checking private network configuration".to_string(),
        local_peer_id,
        peers: Vec::new(),
    }));

    println!(
        "Chita Admin authenticated as {} is available at {url}. Press Ctrl+C to stop.",
        auth.identity_name
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    if std::env::var_os("CHITA_NO_BROWSER").is_none() {
        if let Err(error) = open_browser(&url) {
            eprintln!("Could not open a browser: {error}. Open this URL manually: {url}");
        }
    }

    tokio::spawn(initialize_mesh(
        repo.clone(),
        network.clone(),
        Some(identity),
    ));
    axum::serve(
        listener,
        router_with_state(DashboardState {
            repo,
            network,
            auth,
            overview_cache: std::sync::Arc::new(RwLock::new(None)),
            overview_refresh: std::sync::Arc::new(Mutex::new(())),
            peer_requests: std::sync::Arc::new(RwLock::new(std::collections::BTreeMap::new())),
        }),
    )
    .await
    .map_err(CliError::Io)
}

async fn bind_loopback() -> std::io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await
}

#[cfg(test)]
fn router(repo: Repository) -> Router {
    router_with_state(DashboardState {
        repo,
        network: std::sync::Arc::new(RwLock::new(NetworkSnapshot {
            state: NetworkState::NotConfigured,
            message: "Private mesh is not started in this router instance".to_string(),
            local_peer_id: None,
            peers: Vec::new(),
        })),
        auth: DashboardAuth {
            token: "test-session-token".to_string(),
            identity_name: "test-identity".to_string(),
            exchanged: std::sync::Arc::new(AtomicBool::new(false)),
        },
        overview_cache: std::sync::Arc::new(RwLock::new(None)),
        overview_refresh: std::sync::Arc::new(Mutex::new(())),
        peer_requests: std::sync::Arc::new(RwLock::new(std::collections::BTreeMap::new())),
    })
}

fn router_with_state(state: DashboardState) -> Router {
    let protected_routes = Router::new()
        .route("/api/overview", get(overview))
        .route("/api/contributions", get(contributions))
        .route("/api/branches/compare", get(compare_branches))
        .route("/api/branches/delete", post(delete_branch))
        .route("/api/nodes", get(nodes))
        .route("/api/events", get(events))
        .route("/api/activity", get(activity_list))
        .route("/api/tree", get(tree))
        .route("/api/blob", get(file_preview))
        .route("/api/commits/:revision", get(commit_details))
        .route("/api/session", get(session_info))
        .route("/api/auth/logout", post(logout_session))
        .route("/api/pull-requests", get(pull_requests).post(create_pull_request))
        .route("/api/pull-requests/:id", get(pull_request_detail))
        .route("/api/pull-requests/:id/comments", post(add_pull_request_comment))
        .route("/api/pull-requests/:id/comments/:comment_id/edit", post(edit_pull_request_comment))
        .route("/api/pull-requests/:id/comments/:comment_id/delete", post(delete_pull_request_comment))
        .route("/api/pull-requests/:id/assignee", post(set_pull_request_assignee))
        .route("/api/pull-requests/:id/approve", post(approve_pull_request))
        .route("/api/pull-requests/:id/rukito-review", post(rukito_review_pull_request))
        .route("/api/pull-requests/:id/merge", post(merge_pull_request))
        .route("/api/issues", get(issues).post(create_issue))
        .route("/api/issues/:id", get(issue_detail).post(update_issue))
        .route("/api/issues/:id/comments", post(add_issue_comment))
        .route("/api/issues/:id/comments/:comment_id/edit", post(edit_issue_comment))
        .route("/api/issues/:id/comments/:comment_id/delete", post(delete_issue_comment))
        .route("/api/issues/:id/close", post(close_issue))
        .route("/api/issues/:id/reopen", post(reopen_issue))
        .route("/api/issues/:id/assignee", post(set_issue_assignee))
        .route("/api/issues/:id/labels", post(set_issue_labels))
        .route("/api/trust", get(trust_info).post(trust_add))
        .route("/api/trust/remove", post(trust_remove))
        .route("/api/trust/alias", post(trust_set_alias))
        .route("/api/peer-requests", get(peer_requests_list))
        .route("/api/peer-requests/approve", post(peer_request_approve))
        .route("/api/peer-requests/dismiss", post(peer_request_dismiss))
        .route("/api/invites", get(invites_list).post(invites_create))
        .route("/api/invites/revoke", post(invites_revoke))
        .route("/api/actions/workflows", get(actions_workflows))
        .route("/api/actions/runs", get(actions_runs))
        .route("/api/actions/run", post(actions_run))
        .route("/api/actions/workflow", get(actions_workflow_get).post(actions_workflow_save))
        .route("/api/actions/rerun-step", post(actions_rerun_step))
        .route("/api/actions/health", get(actions_health))
        .route("/api/actions/secrets", get(actions_secrets_get).post(actions_secrets_set))
        .route("/api/actions/secrets/delete", post(actions_secrets_delete))
        .route("/api/tags", get(tags_list).post(tags_create))
        .route("/api/releases", get(releases_list).post(releases_create))
        .route("/api/releases/sign", post(releases_sign))
        .route("/api/releases/verify", post(releases_verify))
        .route("/api/releases/publish", post(releases_publish))
        .route("/api/policy", get(policy_get).post(policy_set))
        .route("/api/identities", get(identities_list))
        .route("/api/marketplace/catalog", get(marketplace_catalog))
        .route("/api/marketplace/installed", get(marketplace_installed))
        .route("/api/marketplace/install", post(marketplace_install))
        .route("/api/marketplace/uninstall", post(marketplace_uninstall))
        .route("/api/marketplace/review", post(marketplace_review))
        .route("/api/marketplace/rukito/config", get(marketplace_rukito_config_get).post(marketplace_rukito_config_set))
        .route("/api/artifacts", get(artifacts_list))
        .route("/api/settings/policies", get(get_policies).post(set_policies))
        .route("/api/workspace/repos", get(workspace_list).post(workspace_add))
        .route("/api/workspace/archive", post(workspace_archive))
        .route("/api/workspace/unarchive", post(workspace_unarchive))
        .route("/api/workspace/remove", post(workspace_remove))
        .route_layer(middleware::from_fn_with_state(
            state.auth.clone(),
            require_dashboard_session,
        ));

    Router::new()
        .route("/", get(index))
        .route("/manifest.webmanifest", get(manifest))
        .route("/icons/:name", get(icon_asset))
        .route("/api/auth/session", post(create_session))
        .merge(protected_routes)
        .fallback(index)
        .with_state(state)
}

async fn index() -> Html<&'static str> {
    Html(DASHBOARD_HTML)
}

async fn manifest() -> Response {
    ([(header::CONTENT_TYPE, "application/manifest+json")], DASHBOARD_MANIFEST).into_response()
}

async fn icon_asset(AxumPath(name): AxumPath<String>) -> Response {
    let bytes: &'static [u8] = match name.as_str() {
        "favicon-16.png" => ICON_16,
        "favicon-32.png" => ICON_32,
        "favicon-48.png" => ICON_48,
        "icon-72.png" => ICON_72,
        "icon-96.png" => ICON_96,
        "icon-128.png" => ICON_128,
        "icon-144.png" => ICON_144,
        "icon-152.png" => ICON_152,
        "icon-192.png" => ICON_192,
        "icon-384.png" => ICON_384,
        "icon-512.png" => ICON_512,
        "icon-1024.png" => ICON_1024,
        "icon-maskable-192.png" => ICON_MASKABLE_192,
        "icon-maskable-512.png" => ICON_MASKABLE_512,
        "apple-touch-icon.png" => ICON_APPLE,
        _ => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };
    ([(header::CONTENT_TYPE, "image/png")], bytes).into_response()
}



#[derive(Debug, Deserialize)]
struct ContributionsQuery { days: Option<i64> }

#[derive(Debug, Serialize)]
struct ContributionDay { date: String, count: usize }

#[derive(Debug, Serialize)]
struct ContributionsResponse { days: Vec<ContributionDay>, total: usize, max: usize }

async fn contributions(State(state): State<DashboardState>, Query(q): Query<ContributionsQuery>) -> Response {
    let days = q.days.unwrap_or(365).clamp(1, 370);
    let commits = match state.repo.log(Some(1000), None, None, None).await {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not load commits: {e}")).into_response(),
    };
    use std::collections::BTreeMap;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for c in commits {
        let date = c.author().timestamp.date_naive().format("%Y-%m-%d").to_string();
        *counts.entry(date).or_insert(0) += 1;
    }
    let today = chrono::Utc::now().date_naive();
    let start = today - chrono::Duration::days(days - 1);
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut max = 0usize;
    let mut cur = start;
    while cur <= today {
        let key = cur.format("%Y-%m-%d").to_string();
        let count = *counts.get(&key).unwrap_or(&0);
        total += count;
        if count > max { max = count; }
        out.push(ContributionDay { date: key, count });
        cur += chrono::Duration::days(1);
    }
    Json(ContributionsResponse { days: out, total, max }).into_response()
}

#[derive(Debug, Deserialize)]
struct BranchCompareQuery {
    source: String,
    target: String,
}


#[derive(Debug, Deserialize)]
struct DeleteBranchBody { name: String }

async fn delete_branch(State(state): State<DashboardState>, Json(body): Json<DeleteBranchBody>) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "branch name is required").into_response();
    }
    if name.contains("..") || name.contains('\\') || name.starts_with('/') || name.ends_with('/') {
        return (StatusCode::BAD_REQUEST, "invalid branch name").into_response();
    }

    // block protected
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    if cfg.policies.protected_branches.iter().any(|b| b == &name) {
        return (StatusCode::FORBIDDEN, format!("La rama '{}' está protegida y no se puede borrar", name)).into_response();
    }

    match state.repo.delete_branch(&name, false).await {
        Ok(()) => {
            emit_activity(&state, "branch.deleted", format!("Rama eliminada: {}", name), serde_json::json!({"name": name}));
            Json(serde_json::json!({"ok": true, "name": name})).into_response()
        }
        Err(e) => {
            let msg = e.to_string();
            let status = if msg.to_lowercase().contains("does not exist") || msg.to_lowercase().contains("not found") {
                StatusCode::NOT_FOUND
            } else if msg.to_lowercase().contains("current branch") {
                StatusCode::CONFLICT
            } else {
                StatusCode::BAD_REQUEST
            };
            (status, msg).into_response()
        }
    }
}
async fn compare_branches(State(state): State<DashboardState>, Query(q): Query<BranchCompareQuery>) -> Response {
    let source = q.source.trim().to_string();
    let target = q.target.trim().to_string();
    if source.is_empty() || target.is_empty() {
        return (StatusCode::BAD_REQUEST, "source and target are required").into_response();
    }
    // For preview, treat as "open" so merge_kind/can_merge reflect feasibility.
    match build_branch_comparison(&state.repo, &source, &target, true).await {
        Ok(comparison) => Json(comparison).into_response(),
        Err(error) => {
            eprintln!("Failed to compare branches {source} -> {target}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not compare branches").into_response()
        }
    }
}
async fn overview(
    State(state): State<DashboardState>,
) -> std::result::Result<Json<DashboardOverview>, impl IntoResponse> {
    load_overview(&state).await.map(Json).map_err(|error| {
        eprintln!("Failed to load dashboard overview: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load repository overview",
        )
    })
}

async fn create_session(
    State(state): State<DashboardState>,
    Json(exchange): Json<AuthExchange>,
) -> Response {
    let auth = state.auth;
    if !constant_time_eq(exchange.token.as_bytes(), auth.token.as_bytes())
        || auth.exchanged.swap(true, Ordering::AcqRel)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let cookie = format!(
        "chita_session={}; HttpOnly; SameSite=Strict; Path=/",
        auth.token
    );
    let cookie = match HeaderValue::from_str(&cookie) {
        Ok(cookie) => cookie,
        Err(error) => {
            eprintln!("Failed to create dashboard session cookie: {error}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut response = Json(DashboardSession {
        identity_name: auth.identity_name,
    })
    .into_response();
    response.headers_mut().insert(header::SET_COOKIE, cookie);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn session_info(State(state): State<DashboardState>) -> Json<DashboardSession> {
    Json(DashboardSession {
        identity_name: state.auth.identity_name,
    })
}

async fn logout_session() -> Response {
    let cookie = "chita_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0";
    let mut response = StatusCode::NO_CONTENT.into_response();
    if let Ok(value) = HeaderValue::from_str(cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

async fn pull_requests(State(state): State<DashboardState>) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    match store.list() {
        Ok(pull_requests) => Json(pull_requests).into_response(),
        Err(error) => {
            eprintln!("Failed to load dashboard pull requests: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not load pull requests",
            )
                .into_response()
        }
    }
}


fn rukito_installed(state: &DashboardState) -> bool {
    let st = crate::handlers::addons::load_installed(state.repo.path());
    st.installed.iter().any(|x| x == "rukito-review")
}

fn format_rukito_comment(run: &crate::handlers::addons::ReviewRun, pr: &chita_pr::PullRequest) -> String {
    let mut out = String::new();
    out.push_str(&format!("## 🤖 Rukito Review\n\n"));
    out.push_str(&format!("Hola @{} — revisé este PR (`{}` → `{}`).\n\n", pr.author, pr.source_branch, pr.target_branch));
    out.push_str(&format!("**Resumen:** {}\n\n", run.summary));
    if run.findings.is_empty() {
        out.push_str("✅ No encontré hallazgos críticos en los archivos analizados (MVP local rule-based). Igual revisa casos de negocio y tests.\n");
    } else {
        out.push_str("### Hallazgos\n");
        for (i, f) in run.findings.iter().take(12).enumerate() {
            let sev = match f.severity.as_str() { "critical" => "🔴 CRITICAL", "warning" => "🟡 WARNING", _ => "🔵 INFO" };
            out.push_str(&format!("{}. {} **{}** — `{}`{}\n", i+1, sev, f.title, f.file, f.line.map(|l| format!(":{}", l)).unwrap_or_default()));
            out.push_str(&format!("   - {}\n", f.summary));
            out.push_str(&format!("   - Sugerencia: {}\n", f.suggestion));
        }
        if run.findings.len() > 12 { out.push_str(&format!("\n_…y {} hallazgo(s) más._\n", run.findings.len()-12)); }
        out.push_str("\n### Acciones sugeridas\n- Responde este hilo con ajustes o mencióname con `@rukito` para otra revisión.\n- Puedes abrir un PR de fix (draft) desde el flujo de revisión del marketplace.\n- Si un hallazgo no aplica, coméntalo y márcalo como rechazado en el panel de Rukito.\n");
    }
    out.push_str(&format!("\n_Target: `{}` · Run: `{}`_", run.target, run.id));
    out
}

async fn maybe_auto_rukito_review_pr(state: &DashboardState, pr: &chita_pr::PullRequest) {
    if !rukito_installed(state) { return; }
    // Build file list from PR comparison (best effort)
    let files: Vec<String> = match build_pull_request_comparison(&state.repo, pr).await {
        Ok(cmp) => cmp.files.into_iter().map(|f| f.path).collect(),
        Err(_) => Vec::new(),
    };
    let target = format!("pr:{} ({} -> {})", pr.id, pr.source_branch, pr.target_branch);
    let run = match crate::handlers::addons::run_review_for_files(&state.repo, &target, files) {
        Ok(r) => r,
        Err(e) => { eprintln!("[rukito] auto review failed for {}: {e}", pr.id); return; }
    };
    let body = format_rukito_comment(&run, pr);
    let store = PullRequestStore::from_repo(state.repo.path());
    match store.add_comment(&pr.id, "Rukito", &body) {
        Ok(_) => {
            emit_activity(state, "addon.review.completed", format!("Rukito revisó PR {}: {} hallazgos", pr.id, run.findings.len()), serde_json::json!({"addon_id":"rukito-review","pr_id":pr.id,"run_id":run.id,"findings":run.findings.len()}));
        }
        Err(e) => eprintln!("[rukito] could not post PR comment: {e}"),
    }
}

async fn create_pull_request(
    State(state): State<DashboardState>,
    Json(body): Json<CreatePullRequestBody>,
) -> Response {
    let title = body.title.trim();
    let source = body.source_branch.trim();
    let target = body.target_branch.trim();
    if title.is_empty() {
        return (StatusCode::BAD_REQUEST, "El título es obligatorio").into_response();
    }
    if source.is_empty() || target.is_empty() {
        return (StatusCode::BAD_REQUEST, "Debes seleccionar rama origen y destino").into_response();
    }
    if source == target {
        return (StatusCode::BAD_REQUEST, "La rama origen y destino deben ser distintas").into_response();
    }

    let source_exists = resolve_branch_commit(&state.repo, source).await.is_ok();
    let target_exists = resolve_branch_commit(&state.repo, target).await.is_ok();
    if !source_exists || !target_exists {
        let missing = if !source_exists { source } else { target };
        return (
            StatusCode::BAD_REQUEST,
            format!("La rama '{missing}' no existe en este repositorio"),
        )
            .into_response();
    }

    let store = PullRequestStore::from_repo(state.repo.path());
    match store.create(chita_pr::NewPullRequest {
        title: title.to_string(),
        description: body.description.trim().to_string(),
        source_branch: source.to_string(),
        target_branch: target.to_string(),
        author: state.auth.identity_name.clone(),
        assignee: body.assignee.clone().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
    }) {
        Ok(pull_request) => {
            emit_activity(&state, "pr.created", format!("PR creada: {}", pull_request.title), serde_json::json!({"pr_id": pull_request.id, "source": pull_request.source_branch, "target": pull_request.target_branch}));
            let mention_text = format!("{}\n{}", pull_request.title, pull_request.description);
            emit_mentions(&state, &mention_text, "pull request", &pull_request.id, &pull_request.title);
            maybe_auto_rukito_review_pr(&state, &pull_request).await;
            (StatusCode::CREATED, Json(pull_request)).into_response()
        },
        Err(error) => (StatusCode::BAD_REQUEST, format!("pull request error: {error}")).into_response(),
    }
}

async fn issues(State(state): State<DashboardState>) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.list() {
        Ok(issues) => Json(issues).into_response(),
        Err(error) => {
            eprintln!("Failed to load dashboard issues: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not load issues").into_response()
        }
    }
}

async fn create_issue(
    State(state): State<DashboardState>,
    Json(body): Json<CreateIssueBody>,
) -> Response {
    let title = body.title.trim();
    if title.is_empty() {
        return (StatusCode::BAD_REQUEST, "El titulo es obligatorio").into_response();
    }
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.create(chita_issue::NewIssue {
        title: title.to_string(),
        body: body.body.trim().to_string(),
        author: state.auth.identity_name.clone(),
        assignee: None,
        labels: body.labels,
    }) {
        Ok(issue) => {
            emit_activity(&state, "issue.created", format!("Issue creada: {}", issue.title), serde_json::json!({"issue_id": issue.id, "title": issue.title}));
            let mention_text = format!("{}\n{}", issue.title, issue.body);
            emit_mentions(&state, &mention_text, "issue", &issue.id, &issue.title);
            (StatusCode::CREATED, Json(issue)).into_response()
        },
        Err(error) => (StatusCode::BAD_REQUEST, format!("issue error: {error}")).into_response(),
    }
}

async fn issue_detail(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.get(&id) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to load issue {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not load issue").into_response()
        }
    }
}

async fn update_issue(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<UpdateIssueBody>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.update(&id, body.title, body.body) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::EmptyTitle) => (StatusCode::BAD_REQUEST, "El titulo es obligatorio").into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to update issue {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not update issue").into_response()
        }
    }
}

async fn add_issue_comment(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<CreateIssueCommentBody>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.add_comment(&id, &state.auth.identity_name, &body.body) {
        Ok(issue) => {
            emit_mentions(&state, &body.body, "issue", &issue.id, &issue.title);
            Json(issue).into_response()
        }
        Err(chita_issue::IssueError::NotOpen(_)) => (StatusCode::CONFLICT, "El issue no esta abierto").into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to add issue comment {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not add comment").into_response()
        }
    }
}

async fn edit_issue_comment(
    State(state): State<DashboardState>,
    AxumPath((id, comment_id)): AxumPath<(String, String)>,
    Json(body): Json<UpdateCommentBody>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    if let Ok(issue) = store.get(&id) {
        if let Some(c) = issue.comments.iter().find(|c| c.id == comment_id) {
            if c.author != state.auth.identity_name {
                return (StatusCode::FORBIDDEN, "Solo el autor puede editar este comentario").into_response();
            }
        }
    }
    match store.update_comment(&id, &comment_id, &body.body) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Comment not found").into_response(),
        Err(error) => { eprintln!("Failed to edit issue comment {id}/{comment_id}: {error}"); (StatusCode::INTERNAL_SERVER_ERROR, "Could not edit comment").into_response() }
    }
}

async fn delete_issue_comment(
    State(state): State<DashboardState>,
    AxumPath((id, comment_id)): AxumPath<(String, String)>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    if let Ok(issue) = store.get(&id) {
        if let Some(c) = issue.comments.iter().find(|c| c.id == comment_id) {
            if c.author != state.auth.identity_name {
                return (StatusCode::FORBIDDEN, "Solo el autor puede eliminar este comentario").into_response();
            }
        }
    }
    match store.delete_comment(&id, &comment_id) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Comment not found").into_response(),
        Err(error) => { eprintln!("Failed to delete issue comment {id}/{comment_id}: {error}"); (StatusCode::INTERNAL_SERVER_ERROR, "Could not delete comment").into_response() }
    }
}

async fn peer_requests_list(State(state): State<DashboardState>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let allowed: std::collections::HashSet<String> = cfg.network.allowed_peers.clone().into_iter().collect();
    // merge peers observed by mesh into seen requests
    let network = state.network.read().await.clone();
    let now = chrono::Utc::now().to_rfc3339();
    {
        let mut reqs = state.peer_requests.write().await;
        for p in &network.peers {
            let entry = reqs.entry(p.peer_id.clone()).or_insert(PeerRequest {
                peer_id: p.peer_id.clone(),
                first_seen_at: now.clone(),
                last_seen_at: now.clone(),
                connected: p.connected,
                trusted: allowed.contains(&p.peer_id),
                dismissed: false,
                alias: cfg.network.peer_aliases.get(&p.peer_id).cloned(),
            });
            entry.last_seen_at = now.clone();
            entry.connected = p.connected;
            entry.trusted = allowed.contains(&p.peer_id);
        }
        // also include allowed peers so they are visible
        for p in &cfg.network.allowed_peers {
            let entry = reqs.entry(p.clone()).or_insert(PeerRequest {
                peer_id: p.clone(),
                first_seen_at: now.clone(),
                last_seen_at: now.clone(),
                connected: false,
                trusted: true,
                dismissed: false,
                alias: cfg.network.peer_aliases.get(p).cloned(),
            });
            entry.trusted = true;
        }
    }
    let mut items: Vec<PeerRequest> = state.peer_requests.read().await.values().cloned().collect();
    items.sort_by(|a,b| b.last_seen_at.cmp(&a.last_seen_at));
    Json(items).into_response()
}

async fn peer_request_approve(
    State(state): State<DashboardState>,
    Json(body): Json<TrustPeerBody>,
) -> Response {
    let peer_id = body.peer_id.trim().to_string();
    if peer_id.parse::<libp2p::PeerId>().is_err() {
        return (StatusCode::BAD_REQUEST, "invalid libp2p peer id").into_response();
    }
    // add to allowlist
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    if !cfg.network.allowed_peers.iter().any(|p| p == &peer_id) {
        cfg.network.allowed_peers.push(peer_id.clone());
        cfg.network.allowed_peers.sort();
        if let Ok(fs) = chita_storage::FsStorage::open(&chita_dir).await {
            let _ = fs.config_store().save(&cfg).await;
        }
    }
    // mark seen
    let mut reqs = state.peer_requests.write().await;
    let now = chrono::Utc::now().to_rfc3339();
    let entry = reqs.entry(peer_id.clone()).or_insert(PeerRequest {
        peer_id: peer_id.clone(), first_seen_at: now.clone(), last_seen_at: now.clone(), connected: false, trusted: true, dismissed: false, alias: cfg.network.peer_aliases.get(&peer_id).cloned(),
    });
    entry.trusted = true;
    entry.dismissed = false;
    entry.last_seen_at = now;
    drop(reqs);
    peer_requests_list(State(state)).await
}

async fn peer_request_dismiss(
    State(state): State<DashboardState>,
    Json(body): Json<TrustPeerBody>,
) -> Response {
    let peer_id = body.peer_id.trim().to_string();
    let mut reqs = state.peer_requests.write().await;
    if let Some(entry) = reqs.get_mut(&peer_id) {
        entry.dismissed = true;
    }
    drop(reqs);
    peer_requests_list(State(state)).await
}

#[derive(Debug, Deserialize)]
struct InviteTokenBody {
    token: String,
}

#[derive(Debug, Serialize)]
struct InviteInfo {
    token: String,
    invite_url: Option<String>,
    created_at: Option<String>,
    created_by: Option<String>,
    revoked_at: Option<String>,
    consumed_at: Option<String>,
    consumed_by: Option<String>,
    status: String,
}

fn invite_status(rec: &chita_core::config::InviteTokenRecord) -> String {
    if rec.revoked_at.is_some() { return "revoked".to_string(); }
    if rec.consumed_at.is_some() { return "consumed".to_string(); }
    "pending".to_string()
}

fn collect_invites(cfg: &chita_core::config::ChitaConfig, base_url: Option<&String>) -> Vec<InviteInfo> {
    let mut items: Vec<InviteInfo> = cfg.network.invite_token_records.iter().map(|r| InviteInfo {
        token: r.token.clone(),
        invite_url: base_url.map(|b| format!("{b}?token={}", r.token)),
        created_at: Some(r.created_at.clone()),
        created_by: r.created_by.clone(),
        revoked_at: r.revoked_at.clone(),
        consumed_at: r.consumed_at.clone(),
        consumed_by: r.consumed_by.clone(),
        status: invite_status(r),
    }).collect();
    // legacy plain tokens (no metadata)
    for t in &cfg.network.invite_tokens {
        if items.iter().any(|i| i.token == *t) { continue; }
        items.push(InviteInfo {
            token: t.clone(),
            invite_url: base_url.map(|b| format!("{b}?token={t}")),
            created_at: None,
            created_by: None,
            revoked_at: None,
            consumed_at: None,
            consumed_by: None,
            status: "pending".to_string(),
        });
    }
    // newest first by created_at when present
    items.sort_by(|a,b| b.created_at.cmp(&a.created_at));
    items
}

async fn invites_list(State(state): State<DashboardState>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let (_peer_id, base_url) = local_peer_and_base(&state, &cfg).await;
    Json(collect_invites(&cfg, base_url.as_ref())).into_response()
}

async fn invites_create(State(state): State<DashboardState>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let token = uuid::Uuid::new_v4().simple().to_string();
    let rec = chita_core::config::InviteTokenRecord {
        token: token.clone(),
        created_at: chrono::Utc::now().to_rfc3339(),
        created_by: Some(state.auth.identity_name.clone()),
        revoked_at: None,
        consumed_at: None,
        consumed_by: None,
    };
    cfg.network.invite_token_records.push(rec.clone());
    if let Ok(fs) = chita_storage::FsStorage::open(&chita_dir).await {
        let _ = fs.config_store().save(&cfg).await;
    }
    let (_peer_id, base_url) = local_peer_and_base(&state, &cfg).await;
    let invite_url = base_url.map(|b| format!("{b}?token={token}"));
    Json(InviteInfo {
        token,
        invite_url,
        created_at: Some(rec.created_at),
        created_by: rec.created_by,
        revoked_at: None,
        consumed_at: None,
        consumed_by: None,
        status: "pending".to_string(),
    }).into_response()
}

async fn invites_revoke(State(state): State<DashboardState>, Json(body): Json<InviteTokenBody>) -> Response {
    let token = body.token.trim().to_string();
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let now = chrono::Utc::now().to_rfc3339();
    let mut found = false;
    for r in &mut cfg.network.invite_token_records {
        if r.token == token && r.revoked_at.is_none() && r.consumed_at.is_none() {
            r.revoked_at = Some(now.clone());
            found = true;
        }
    }
    // legacy: remove
    let before = cfg.network.invite_tokens.len();
    cfg.network.invite_tokens.retain(|t| t != &token);
    if cfg.network.invite_tokens.len() != before { found = true; }
    let _ = found;
    if let Ok(fs) = chita_storage::FsStorage::open(&chita_dir).await {
        let _ = fs.config_store().save(&cfg).await;
    }
    invites_list(State(state)).await
}

async fn local_peer_and_base(state: &DashboardState, cfg: &chita_core::config::ChitaConfig) -> (Option<String>, Option<String>) {
    let local_peer_id = state.network.read().await.local_peer_id.clone();
    let listen = cfg.network.listen_addr.as_deref();
    let base = match (local_peer_id.as_deref(), listen) {
        (Some(pid), Some(addr)) => parse_listen_addr_simple(addr).map(|(ip, port)| {
            let repo_name = state.repo.path().file_name().and_then(|s| s.to_str()).unwrap_or("repo");
            format!("chita://{}@{}:{}/{}", pid, ip, port, repo_name)
        }),
        _ => None,
    };
    (local_peer_id, base)
}

fn parse_listen_addr_simple(addr: &str) -> Option<(String, u16)> {
    let parts: Vec<&str> = addr.trim().trim_start_matches('/').split('/').collect();
    if parts.len() >= 4 && parts[0] == "ip4" && parts[2] == "tcp" {
        let ip = parts[1].to_string();
        let port: u16 = parts[3].parse().ok()?;
        return Some((ip, port));
    }
    None
}

#[derive(Debug, Deserialize)]
struct ActionRunBody {
    workflow: String,
}

async fn actions_workflows(State(state): State<DashboardState>) -> Response {
    match crate::handlers::actions::list_workflows(state.repo.path()) {
        Ok(items) => Json(items).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn actions_runs(State(state): State<DashboardState>) -> Response {
    match crate::handlers::actions::list_runs(state.repo.path()) {
        Ok(items) => Json(items).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct DeleteActionRunBody { run_id: String }

async fn actions_run_delete(State(state): State<DashboardState>, Json(body): Json<DeleteActionRunBody>) -> Response {
    match crate::handlers::actions::delete_run(state.repo.path(), &body.run_id) {
        Ok(()) => Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, format!("delete run error: {e}")).into_response(),
    }
}

async fn actions_run(State(state): State<DashboardState>, Json(body): Json<ActionRunBody>) -> Response {
    let repo = state.repo.path().to_path_buf();
    let workflow = body.workflow;
    let triggered_by = Some(state.auth.identity_name.clone());
    let prepared = tokio::task::spawn_blocking({
        let repo = repo.clone();
        let workflow = workflow.clone();
        move || crate::handlers::actions::create_run_record(&repo, &workflow, triggered_by)
    }).await;
    match prepared {
        Ok(Ok(run)) => {
            emit_activity(&state, "action.run.started", format!("Action '{}' iniciada", run.workflow), serde_json::json!({"run_id": run.id, "workflow": run.workflow}));
            let run_id = run.id.clone();
            let repo2 = repo.clone();
            tokio::task::spawn_blocking(move || {
                let _ = crate::handlers::actions::execute_run(&repo2, &run_id);
            });
            Json(run).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct WorkspacePathBody {
    path: String,
    name: Option<String>,
}

async fn workspace_list() -> Response {
    match crate::handlers::workspace::list_repos() {
        Ok(items) => Json(items).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn workspace_add(Json(body): Json<WorkspacePathBody>) -> Response {
    match crate::handlers::workspace::add_repo(&body.path, body.name) {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn workspace_archive(Json(body): Json<WorkspacePathBody>) -> Response {
    match crate::handlers::workspace::archive_repo(&body.path, true) {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn workspace_unarchive(Json(body): Json<WorkspacePathBody>) -> Response {
    match crate::handlers::workspace::archive_repo(&body.path, false) {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn workspace_remove(Json(body): Json<WorkspacePathBody>) -> Response {
    match crate::handlers::workspace::remove_repo(&body.path) {
        Ok(()) => Json(serde_json::json!({"removed": body.path})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct WorkflowQuery { name: String }
#[derive(Debug, Deserialize)]
struct WorkflowSaveBody { name: String, content: String }
#[derive(Debug, Deserialize)]
struct RerunStepBody { run_id: String, step_name: String }

async fn actions_workflow_get(State(state): State<DashboardState>, Query(q): Query<WorkflowQuery>) -> Response {
    match crate::handlers::actions::get_workflow_content(state.repo.path(), &q.name) {
        Ok(content) => Json(serde_json::json!({"name": q.name, "content": content})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn actions_workflow_save(State(state): State<DashboardState>, Json(body): Json<WorkflowSaveBody>) -> Response {
    match crate::handlers::actions::save_workflow_content(state.repo.path(), &body.name, &body.content) {
        Ok(()) => Json(serde_json::json!({"saved": true, "name": body.name})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn actions_health() -> Response {
    let h = tokio::task::spawn_blocking(crate::handlers::actions::runner_health).await;
    match h {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn actions_rerun_step(State(state): State<DashboardState>, Json(body): Json<RerunStepBody>) -> Response {
    let repo = state.repo.path().to_path_buf();
    let triggered_by = Some(state.auth.identity_name.clone());
    let result = tokio::task::spawn_blocking(move || crate::handlers::actions::rerun_job(&repo, &body.run_id, &body.step_name, triggered_by)).await;
    match result {
        Ok(Ok(run)) => Json(run).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Serialize)]
struct ActionsSecretsView {
    secrets: Vec<String>,
    vars: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct SetSecretBody {
    kind: String, // "secret" | "var"
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct DeleteSecretBody {
    kind: String,
    name: String,
}

async fn actions_secrets_get(State(state): State<DashboardState>) -> Response {
    match crate::handlers::actions::load_secrets(state.repo.path()) {
        Ok(s) => Json(ActionsSecretsView { secrets: s.secrets.keys().cloned().collect(), vars: s.vars }).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn actions_secrets_set(State(state): State<DashboardState>, Json(body): Json<SetSecretBody>) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() { return (StatusCode::BAD_REQUEST, "name is required").into_response(); }
    let mut store = crate::handlers::actions::load_secrets(state.repo.path()).unwrap_or_default();
    match body.kind.as_str() {
        "secret" => { store.secrets.insert(name, body.value); }
        "var" => { store.vars.insert(name, body.value); }
        _ => return (StatusCode::BAD_REQUEST, "kind must be 'secret' or 'var'").into_response(),
    }
    match crate::handlers::actions::save_secrets(state.repo.path(), &store) {
        Ok(()) => actions_secrets_get(State(state)).await,
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn actions_secrets_delete(State(state): State<DashboardState>, Json(body): Json<DeleteSecretBody>) -> Response {
    let mut store = crate::handlers::actions::load_secrets(state.repo.path()).unwrap_or_default();
    match body.kind.as_str() {
        "secret" => { store.secrets.remove(body.name.trim()); }
        "var" => { store.vars.remove(body.name.trim()); }
        _ => return (StatusCode::BAD_REQUEST, "kind must be 'secret' or 'var'").into_response(),
    }
    match crate::handlers::actions::save_secrets(state.repo.path(), &store) {
        Ok(()) => actions_secrets_get(State(state)).await,
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct ActivityQuery {
    limit: Option<usize>,
}

async fn activity_list(State(state): State<DashboardState>, Query(q): Query<ActivityQuery>) -> Response {
    let limit = q.limit.unwrap_or(100).min(500);
    match crate::handlers::activity::list_events(state.repo.path(), limit) {
        Ok(events) => Json(events).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn extract_mentions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let prev_ok = i == 0 || {
                let c = bytes[i - 1] as char;
                !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
            };
            let mut j = i + 1;
            while j < bytes.len() {
                let c = bytes[j] as char;
                if c.is_alphanumeric() || c == '_' || c == '-' || c == '.' { j += 1; } else { break; }
            }
            if prev_ok && j > i + 1 {
                let name = text[i + 1..j].trim().to_string();
                if !name.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&name)) {
                    out.push(name);
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn emit_mentions(state: &DashboardState, text: &str, context_kind: &str, context_id: &str, context_label: &str) {
    let actor = state.auth.identity_name.clone();
    for mentioned in extract_mentions(text) {
        if mentioned.eq_ignore_ascii_case(&actor) { continue; }
        emit_activity(
            state,
            "mention",
            format!("@{} mencionó a @{} en {} {}", actor, mentioned, context_kind, context_label),
            serde_json::json!({
                "mentioned": mentioned,
                "actor": actor,
                "context_kind": context_kind,
                "context_id": context_id,
                "context_label": context_label,
            }),
        );
    }
}

fn emit_activity(state: &DashboardState, kind: &str, summary: String, meta: serde_json::Value) {
    let actor = Some(state.auth.identity_name.clone());
    let ev = crate::handlers::activity::make_event(state.repo.path(), actor.clone(), kind, summary, meta);
    let _ = crate::handlers::activity::append_event(state.repo.path(), ev);
    // Trigger matching workflows (avoid loops on action.* events)
    if !kind.starts_with("action.run.") {
        crate::handlers::actions::trigger_workflows_for_event(state.repo.path(), kind, actor);
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct PoliciesView {
    protected_branches: Vec<String>,
    require_approval: bool,
    min_approvals: u32,
}

async fn get_policies(State(state): State<DashboardState>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    Json(PoliciesView {
        protected_branches: cfg.policies.protected_branches,
        require_approval: cfg.policies.require_approval,
        min_approvals: cfg.policies.min_approvals,
    }).into_response()
}

async fn set_policies(State(state): State<DashboardState>, Json(body): Json<PoliciesView>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    cfg.policies.protected_branches = body.protected_branches.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    cfg.policies.require_approval = body.require_approval;
    cfg.policies.min_approvals = body.min_approvals.max(1);
    match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => { if let Err(e) = fs.config_store().save(&cfg).await { return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not save config: {e}")).into_response(); } }
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not open storage: {e}")).into_response(),
    }
    emit_activity(&state, "policy.updated", "Políticas de merge actualizadas".to_string(), serde_json::json!({"protected_branches": cfg.policies.protected_branches, "require_approval": cfg.policies.require_approval, "min_approvals": cfg.policies.min_approvals}));
    get_policies(State(state)).await
}

async fn trust_info(State(state): State<DashboardState>) -> Response {
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let allowed_peers = cfg.network.allowed_peers.clone();
    let listen_addr = cfg.network.listen_addr.clone();
    let peer_aliases = cfg.network.peer_aliases.clone();
    let node_role = cfg.network.role.clone();
    let network = state.network.read().await;
    let local_peer_id = network.local_peer_id.clone();
    drop(network);
    let invite_url = match (&local_peer_id, &listen_addr) {
        (Some(pid), Some(addr)) => {
            let parts: Vec<&str> = addr.trim().trim_start_matches('/').split('/').collect();
            if parts.len() >= 4 && parts[0] == "ip4" && parts[2] == "tcp" {
                let repo_name = state.repo.path().file_name().and_then(|s| s.to_str()).unwrap_or("repo");
                Some(format!("chita://{}@{}:{}/{}", pid, parts[1], parts[3], repo_name))
            } else { None }
        }
        _ => None,
    };
    Json(TrustInfo { allowed_peers, local_peer_id, listen_addr, invite_url, peer_aliases, node_role }).into_response()
}

async fn trust_add(
    State(state): State<DashboardState>,
    Json(body): Json<TrustPeerBody>,
) -> Response {
    let peer_id = body.peer_id.trim().to_string();
    if peer_id.parse::<libp2p::PeerId>().is_err() {
        return (StatusCode::BAD_REQUEST, "invalid libp2p peer id").into_response();
    }
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    if !cfg.network.allowed_peers.iter().any(|p| p == &peer_id) {
        cfg.network.allowed_peers.push(peer_id.clone());
        cfg.network.allowed_peers.sort();
        let chita_dir = state.repo.path().join(".chita");
        match chita_storage::FsStorage::open(&chita_dir).await {
            Ok(fs) => { if let Err(e) = fs.config_store().save(&cfg).await { return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not save config: {e}")).into_response(); } }
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not open storage: {e}")).into_response(),
        }
    }
    trust_info(State(state)).await
}

async fn trust_set_alias(
    State(state): State<DashboardState>,
    Json(body): Json<SetPeerAliasBody>,
) -> Response {
    let peer_id = body.peer_id.trim().to_string();
    if peer_id.parse::<libp2p::PeerId>().is_err() {
        return (StatusCode::BAD_REQUEST, "invalid libp2p peer id").into_response();
    }
    let alias = body.alias.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    match alias {
        Some(a) => { cfg.network.peer_aliases.insert(peer_id.clone(), a); }
        None => { cfg.network.peer_aliases.remove(&peer_id); }
    }
    match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => { if let Err(e) = fs.config_store().save(&cfg).await { return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not save config: {e}")).into_response(); } }
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not open storage: {e}")).into_response(),
    }
    trust_info(State(state)).await
}

async fn trust_remove(
    State(state): State<DashboardState>,
    Json(body): Json<TrustPeerBody>,
) -> Response {
    let peer_id = body.peer_id.trim().to_string();
    let chita_dir = state.repo.path().join(".chita");
    let mut cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let before = cfg.network.allowed_peers.len();
    cfg.network.allowed_peers.retain(|p| p != &peer_id);
    if cfg.network.allowed_peers.len() != before {
        let chita_dir = state.repo.path().join(".chita");
        match chita_storage::FsStorage::open(&chita_dir).await {
            Ok(fs) => { if let Err(e) = fs.config_store().save(&cfg).await { return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not save config: {e}")).into_response(); } }
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not open storage: {e}")).into_response(),
        }
    }
    trust_info(State(state)).await
}

async fn close_issue(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.close(&id) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to close issue {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not close issue").into_response()
        }
    }
}

async fn reopen_issue(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.reopen(&id) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to reopen issue {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not reopen issue").into_response()
        }
    }
}

async fn set_issue_assignee(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<SetIssueAssigneeBody>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.set_assignee(&id, body.assignee) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to set issue assignee {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not set assignee").into_response()
        }
    }
}

async fn set_issue_labels(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<SetIssueLabelsBody>,
) -> Response {
    let store = chita_issue::IssueStore::from_repo(state.repo.path());
    match store.set_labels(&id, body.labels) {
        Ok(issue) => Json(issue).into_response(),
        Err(chita_issue::IssueError::NotFound(_)) => (StatusCode::NOT_FOUND, "Issue not found").into_response(),
        Err(chita_issue::IssueError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid issue id").into_response(),
        Err(error) => {
            eprintln!("Failed to set issue labels {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not set labels").into_response()
        }
    }
}

async fn pull_request_detail(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    let pull_request = match store.get(&id) {
        Ok(pr) => pr,
        Err(chita_pr::PrError::NotFound(_)) => {
            return (StatusCode::NOT_FOUND, "Pull request not found").into_response()
        }
        Err(chita_pr::PrError::InvalidId(_)) => {
            return (StatusCode::BAD_REQUEST, "Invalid pull request id").into_response()
        }
        Err(error) => {
            eprintln!("Failed to load pull request {id}: {error}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Could not load pull request").into_response();
        }
    };

    match build_pull_request_comparison(&state.repo, &pull_request).await {
        Ok(comparison) => Json(PullRequestDetail {
            pull_request,
            comparison,
        })
        .into_response(),
        Err(error) => {
            eprintln!("Failed to compare pull request {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not compare pull request").into_response()
        }
    }
}

async fn add_pull_request_comment(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<CreateCommentBody>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    match store.add_comment(&id, &state.auth.identity_name, &body.body) {
        Ok(pull_request) => {
            emit_mentions(&state, &body.body, "pull request", &pull_request.id, &pull_request.title);
            let mentions_rukito = body.body.to_lowercase().contains("@rukito");
            let is_rukito = state.auth.identity_name.eq_ignore_ascii_case("rukito");
            if mentions_rukito && !is_rukito {
                maybe_auto_rukito_review_pr(&state, &pull_request).await;
            }
            Json(pull_request).into_response()
        }
        Err(chita_pr::PrError::EmptyComment) => {
            (StatusCode::BAD_REQUEST, "El comentario no puede estar vacio").into_response()
        }
        Err(chita_pr::PrError::NotFound(_)) => {
            (StatusCode::NOT_FOUND, "Pull request not found").into_response()
        }
        Err(chita_pr::PrError::InvalidId(_)) => {
            (StatusCode::BAD_REQUEST, "Invalid pull request id").into_response()
        }
        Err(error) => {
            eprintln!("Failed to comment pull request {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not save comment").into_response()
        }
    }
}

async fn edit_pull_request_comment(
    State(state): State<DashboardState>,
    AxumPath((id, comment_id)): AxumPath<(String, String)>,
    Json(body): Json<UpdateCommentBody>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    if let Ok(pr) = store.get(&id) {
        if let Some(c) = pr.comments.iter().find(|c| c.id == comment_id) {
            if c.author != state.auth.identity_name {
                return (StatusCode::FORBIDDEN, "Solo el autor puede editar este comentario").into_response();
            }
        }
    }
    match store.update_comment(&id, &comment_id, &body.body) {
        Ok(pr) => Json(pr).into_response(),
        Err(chita_pr::PrError::EmptyComment) => (StatusCode::BAD_REQUEST, "El comentario no puede estar vacio").into_response(),
        Err(chita_pr::PrError::NotFound(_)) => (StatusCode::NOT_FOUND, "Comment not found").into_response(),
        Err(error) => { eprintln!("Failed to edit PR comment {id}/{comment_id}: {error}"); (StatusCode::INTERNAL_SERVER_ERROR, "Could not edit comment").into_response() }
    }
}

async fn delete_pull_request_comment(
    State(state): State<DashboardState>,
    AxumPath((id, comment_id)): AxumPath<(String, String)>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    if let Ok(pr) = store.get(&id) {
        if let Some(c) = pr.comments.iter().find(|c| c.id == comment_id) {
            if c.author != state.auth.identity_name {
                return (StatusCode::FORBIDDEN, "Solo el autor puede eliminar este comentario").into_response();
            }
        }
    }
    match store.delete_comment(&id, &comment_id) {
        Ok(pr) => Json(pr).into_response(),
        Err(chita_pr::PrError::NotFound(_)) => (StatusCode::NOT_FOUND, "Comment not found").into_response(),
        Err(error) => { eprintln!("Failed to delete PR comment {id}/{comment_id}: {error}"); (StatusCode::INTERNAL_SERVER_ERROR, "Could not delete comment").into_response() }
    }
}

async fn set_pull_request_assignee(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<SetAssigneeBody>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    match store.set_assignee(&id, body.assignee) {
        Ok(pr) => Json(pr).into_response(),
        Err(chita_pr::PrError::NotFound(_)) => (StatusCode::NOT_FOUND, "Pull request not found").into_response(),
        Err(chita_pr::PrError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid pull request id").into_response(),
        Err(error) => {
            eprintln!("Failed to set assignee for {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not update assignee").into_response()
        }
    }
}

async fn approve_pull_request(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let store = PullRequestStore::from_repo(state.repo.path());
    match store.approve(&id, &state.auth.identity_name) {
        Ok(pr) => {
            emit_activity(&state, "pr.approved", format!("PR aprobada: {}", pr.title), serde_json::json!({"pr_id": pr.id, "title": pr.title}));
            Json(pr).into_response()
        },
        Err(chita_pr::PrError::NotOpen(_)) => (StatusCode::CONFLICT, "El pull request no está abierto").into_response(),
        Err(chita_pr::PrError::NotFound(_)) => (StatusCode::NOT_FOUND, "Pull request not found").into_response(),
        Err(chita_pr::PrError::InvalidId(_)) => (StatusCode::BAD_REQUEST, "Invalid pull request id").into_response(),
        Err(error) => {
            eprintln!("Failed to approve {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Could not approve pull request").into_response()
        }
    }
}

async fn rukito_review_pull_request(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !rukito_installed(&state) {
        return (StatusCode::CONFLICT, "Rukito Review no está instalado en este repo").into_response();
    }
    let store = PullRequestStore::from_repo(state.repo.path());
    let pr = match store.get(&id) {
        Ok(pr) => pr,
        Err(chita_pr::PrError::NotFound(_)) => return (StatusCode::NOT_FOUND, "Pull request not found").into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("could not load PR: {e}")).into_response(),
    };
    maybe_auto_rukito_review_pr(&state, &pr).await;
    match store.get(&id) {
        Ok(updated) => Json(updated).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("could not reload PR: {e}")).into_response(),
    }
}

#[derive(Debug, Deserialize, Default)]
struct MergePullRequestBody {
    #[serde(default)]
    resolutions: std::collections::BTreeMap<String, String>,
}

async fn merge_pull_request(
    State(state): State<DashboardState>,
    AxumPath(id): AxumPath<String>,
    body: Option<Json<MergePullRequestBody>>,
) -> Response {
    let resolutions = body.map(|Json(b)| b.resolutions).unwrap_or_default();
    let store = PullRequestStore::from_repo(state.repo.path());
    let pull_request = match store.get(&id) {
        Ok(pr) => pr,
        Err(chita_pr::PrError::NotFound(_)) => {
            return (StatusCode::NOT_FOUND, "Pull request not found").into_response()
        }
        Err(chita_pr::PrError::InvalidId(_)) => {
            return (StatusCode::BAD_REQUEST, "Invalid pull request id").into_response()
        }
        Err(error) => {
            eprintln!("Failed to load pull request {id}: {error}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Could not load pull request").into_response();
        }
    };

    if pull_request.status != chita_pr::PullRequestStatus::Open {
        return (StatusCode::CONFLICT, "El pull request no está abierto").into_response();
    }

    // If the target branch is currently checked out, require a clean worktree
    // BEFORE mutating refs so we can safely sync worktree/index after merge.
    let current_branch = match state.repo.current_branch().await {
        Ok(branch) => branch,
        Err(error) => {
            eprintln!("Failed to resolve current branch before merge {id}: {error}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "No se pudo resolver la rama actual").into_response();
        }
    };
    let syncing_target_worktree = current_branch.as_deref() == Some(pull_request.target_branch.as_str());
    if syncing_target_worktree {
        match state.repo.status().await {
            Ok(status) => {
                if !status.staged.is_empty() || !status.unstaged.is_empty() {
                    return (
                        StatusCode::CONFLICT,
                        "No se puede mezclar: la rama destino está checkeada y el working tree tiene cambios locales. Haz commit/stash o limpia antes de mezclar.",
                    )
                        .into_response();
                }
            }
            Err(error) => {
                eprintln!("Failed to check working tree before merge {id}: {error}");
                return (StatusCode::INTERNAL_SERVER_ERROR, "No se pudo verificar el estado del working tree").into_response();
            }
        }
    }

    let comparison = match build_pull_request_comparison(&state.repo, &pull_request).await {
        Ok(comparison) => comparison,
        Err(error) => {
            eprintln!("Failed to compare pull request {id} before merge: {error}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Could not compare pull request").into_response();
        }
    };

    if !comparison.can_merge {
        let reason = comparison
            .merge_block_reason
            .unwrap_or_else(|| "No se puede fusionar este pull request".to_string());
        return (StatusCode::CONFLICT, reason).into_response();
    }

    // Branch protection / merge policy
    let policy = {
        let chita_dir = state.repo.path().join(".chita");
        let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
            Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
            Err(_) => state.repo.storage().config(),
        };
        cfg.policies.clone()
    };
    let target_protected = policy.protected_branches.iter().any(|b| b == &pull_request.target_branch);
    if target_protected && policy.require_approval {
        let approvals = pull_request.approvals.len() as u32;
        if approvals < policy.min_approvals {
            return (StatusCode::CONFLICT, format!("Rama protegida '{}': se requiere al menos {} aprobación(es) antes de mezclar (actual: {}).", pull_request.target_branch, policy.min_approvals, approvals)).into_response();
        }
    }

    let source_commit = match comparison.source_commit.clone() {
        Some(commit) => commit,
        None => return (StatusCode::CONFLICT, "La rama origen no tiene commit").into_response(),
    };
    let target_commit = match comparison.target_commit.clone() {
        Some(commit) => commit,
        None => return (StatusCode::CONFLICT, "La rama destino no tiene commit").into_response(),
    };

    let merge_commit = match comparison.merge_kind.as_str() {
        "fast_forward" => source_commit.clone(),
        "merge_commit" => {
            match perform_three_way_merge(
                &state.repo,
                &source_commit,
                &target_commit,
                &pull_request.source_branch,
                &pull_request.target_branch,
                &state.auth.identity_name,
                &resolutions,
            )
            .await
            {
                Ok(commit) => commit,
                Err(MergeExecError::Conflicts(conflicts)) => {
                    let base_hex = match find_merge_base(&state.repo,
                        chita_core::ids::CommitId::from_hex(&source_commit).unwrap(),
                        chita_core::ids::CommitId::from_hex(&target_commit).unwrap(),
                    ).await { Ok(Some(b)) => b.to_hex(), _ => String::new() };
                    let details = if base_hex.is_empty() { vec![] } else {
                        build_merge_conflict_details(&state.repo, &base_hex, &target_commit, &source_commit, &conflicts).await
                    };
                    return (StatusCode::CONFLICT, Json(serde_json::json!({
                        "error": "Conflictos de merge",
                        "conflicts": conflicts,
                        "details": details,
                        "hint": "Resuelve enviando resolutions por path (source/target/base) y vuelve a intentar merge."
                    }))).into_response();
                }
                Err(MergeExecError::Other(message)) => {
                    eprintln!("3-way merge failed for {id}: {message}");
                    return (StatusCode::INTERNAL_SERVER_ERROR, message).into_response();
                }
            }
        }
        _ => {
            return (StatusCode::CONFLICT, "Este pull request no se puede mezclar").into_response();
        }
    };

    let target_ref = format!("refs/heads/{}", pull_request.target_branch);
    let merge_oid = match chita_core::ids::ObjectId::from_hex(&merge_commit) {
        Ok(oid) => oid,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Commit de mezcla inválido").into_response(),
    };
    if let Err(error) = state.repo.storage().index().set_ref(&target_ref, merge_oid).await {
        eprintln!("Failed to update {target_ref} for pull request {id}: {error}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "No se pudo actualizar la rama destino").into_response();
    }

    if syncing_target_worktree {
        // The target branch ref was moved; materialize the new commit into the
        // checked-out worktree/index so the workspace matches the merged state.
        if let Err(error) = state.repo.checkout(&pull_request.target_branch, false).await {
            eprintln!("Merged {id} but failed to sync worktree: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("La rama se mezcló, pero no se pudo sincronizar el working tree: {error}"),
            )
                .into_response();
        }
    }


    chita_repository::hooks::run_post_hook_warn(
        state.repo.path(),
        "post-merge",
        &[
            ("CHITA_TARGET_BRANCH", pull_request.target_branch.clone()),
            ("CHITA_SOURCE_BRANCH", pull_request.source_branch.clone()),
            ("CHITA_MERGE_KIND", comparison.merge_kind.clone()),
            ("CHITA_MERGE_COMMIT", merge_commit.clone()),
            ("CHITA_PR_ID", id.clone()),
        ],
    );

    match store.mark_merged(&id, &merge_commit, &state.auth.identity_name) {
        Ok(updated) => {
            emit_activity(&state, "pr.merged", format!("PR mezclada: {} -> {}", pull_request.source_branch, pull_request.target_branch), serde_json::json!({"pr_id": updated.id, "merge_commit": updated.merged_commit, "target": updated.target_branch, "source": updated.source_branch}));
            Json(updated).into_response()
        },
        Err(error) => {
            eprintln!("Merged ref but failed to persist PR {id}: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "La rama se actualizo, pero no se pudo registrar la mezcla").into_response()
        }
    }
}

async fn resolve_branch_commit(
    repo: &Repository,
    branch: &str,
) -> std::result::Result<chita_core::ids::CommitId, RepositoryError> {
    let reference = format!("refs/heads/{branch}");
    let resolved = repo
        .storage()
        .index()
        .resolve_ref(&reference)
        .await?
        .ok_or_else(|| RepositoryError::InvalidRevSpec {
            spec: branch.to_string(),
        })?;
    Ok(chita_core::ids::CommitId::from(resolved))
}

async fn collect_commit_ids_from(
    repo: &Repository,
    start: chita_core::ids::CommitId,
    limit: usize,
) -> std::result::Result<Vec<chita_core::ids::CommitId>, RepositoryError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut ordered = Vec::new();
    queue.push_back(start);

    while let Some(id) = queue.pop_front() {
        if !seen.insert(id) {
            continue;
        }
        ordered.push(id);
        if ordered.len() >= limit {
            break;
        }
        let commit = repo.show_commit(&id.to_hex()).await?;
        for parent in commit.parent_ids() {
            queue.push_back(*parent);
        }
    }

    Ok(ordered)
}

async fn is_ancestor(
    repo: &Repository,
    ancestor: chita_core::ids::CommitId,
    descendant: chita_core::ids::CommitId,
) -> std::result::Result<bool, RepositoryError> {
    if ancestor == descendant {
        return Ok(true);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut stack = vec![descendant];
    while let Some(current) = stack.pop() {
        if !seen.insert(current) {
            continue;
        }
        if current == ancestor {
            return Ok(true);
        }
        let commit = repo.show_commit(&current.to_hex()).await?;
        for parent in commit.parent_ids() {
            stack.push(*parent);
        }
    }
    Ok(false)
}

async fn build_pull_request_comparison(
    repo: &Repository,
    pull_request: &chita_pr::PullRequest,
) -> std::result::Result<PullRequestComparison, RepositoryError> {
    build_branch_comparison(
        repo,
        &pull_request.source_branch,
        &pull_request.target_branch,
        pull_request.status == chita_pr::PullRequestStatus::Open,
    ).await
}

async fn build_branch_comparison(
    repo: &Repository,
    source_branch: &str,
    target_branch: &str,
    pr_open: bool,
) -> std::result::Result<PullRequestComparison, RepositoryError> {
    let source = resolve_branch_commit(repo, source_branch).await.ok();
    let target = resolve_branch_commit(repo, target_branch).await.ok();

    let (ahead_by, behind_by, merge_kind, can_merge, merge_block_reason, commits, files, insertions, deletions, truncated, conflicts) =
        match (source, target) {
            (Some(source_id), Some(target_id)) => {
                let source_is_ancestor = is_ancestor(repo, source_id, target_id).await?;
                let target_is_ancestor = is_ancestor(repo, target_id, source_id).await?;

                let source_history = collect_commit_ids_from(repo, source_id, 500).await?;
                let target_history = collect_commit_ids_from(repo, target_id, 500).await?;
                let target_set: std::collections::BTreeSet<_> = target_history.iter().copied().collect();
                let source_set: std::collections::BTreeSet<_> = source_history.iter().copied().collect();
                let ahead_ids: Vec<_> = source_history
                    .iter()
                    .copied()
                    .filter(|id| !target_set.contains(id))
                    .collect();
                let behind_by = target_history.iter().filter(|id| !source_set.contains(id)).count();
                let ahead_by = ahead_ids.len();

                let mut commits = Vec::new();
                for id in ahead_ids.iter().take(RECENT_COMMIT_LIMIT) {
                    let commit = repo.show_commit(&id.to_hex()).await?;
                    commits.push(commit_summary(commit));
                }

                let (files, insertions, deletions, truncated) =
                    diff_trees_for_revisions(repo, &target_id.to_hex(), &source_id.to_hex()).await?;

                let (merge_kind, can_merge, merge_block_reason, conflicts) = if source_id == target_id {
                    ("up_to_date".to_string(), false, Some("No hay cambios nuevos para mezclar".to_string()), Vec::new())
                } else if target_is_ancestor {
                    if pr_open {
                        ("fast_forward".to_string(), true, None, Vec::new())
                    } else {
                        ("fast_forward".to_string(), false, Some("El pull request ya no está abierto".to_string()), Vec::new())
                    }
                } else if source_is_ancestor {
                    ("target_ahead".to_string(), false, Some("La rama destino ya contiene la rama origen".to_string()), Vec::new())
                } else {
                    let base = find_merge_base(repo, source_id, target_id).await?;
                    if let Some(base_id) = base {
                        let conflicts = compute_merge_conflicts(repo, &base_id.to_hex(), &target_id.to_hex(), &source_id.to_hex()).await?;
                        if conflicts.is_empty() {
                            if pr_open {
                                ("merge_commit".to_string(), true, None, Vec::new())
                            } else {
                                ("merge_commit".to_string(), false, Some("El pull request ya no está abierto".to_string()), Vec::new())
                            }
                        } else {
                            ("diverged".to_string(), false, Some(format!("Conflictos en {} archivo(s): merge manual requerido", conflicts.len())), conflicts)
                        }
                    } else {
                        ("diverged".to_string(), false, Some("Las ramas no comparten ancestro común".to_string()), Vec::new())
                    }
                };

                (ahead_by, behind_by, merge_kind, can_merge, merge_block_reason, commits, files, insertions, deletions, truncated, conflicts)
            }
            (None, Some(_)) => (0, 0, "missing_source".to_string(), false, Some("La rama origen no existe".to_string()), Vec::new(), Vec::new(), 0, 0, false, Vec::new()),
            (Some(_), None) => (0, 0, "missing_target".to_string(), false, Some("La rama destino no existe".to_string()), Vec::new(), Vec::new(), 0, 0, false, Vec::new()),
            (None, None) => (0, 0, "missing_both".to_string(), false, Some("Las ramas origen y destino no existen".to_string()), Vec::new(), Vec::new(), 0, 0, false, Vec::new()),
        };

    Ok(PullRequestComparison {
        source_exists: source.is_some(),
        target_exists: target.is_some(),
        source_commit: source.map(|id| id.to_hex()),
        target_commit: target.map(|id| id.to_hex()),
        ahead_by,
        behind_by,
        merge_kind,
        can_merge,
        merge_block_reason,
        commits,
        files,
        insertions,
        deletions,
        truncated,
        conflicts,
    })
}

async fn find_merge_base(
    repo: &Repository,
    a: chita_core::ids::CommitId,
    b: chita_core::ids::CommitId,
) -> std::result::Result<Option<chita_core::ids::CommitId>, RepositoryError> {
    let a_history = collect_commit_ids_from(repo, a, 1000).await?;
    let a_set: std::collections::BTreeSet<_> = a_history.into_iter().collect();
    let b_history = collect_commit_ids_from(repo, b, 1000).await?;
    for id in b_history {
        if a_set.contains(&id) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

async fn compute_merge_conflicts(
    repo: &Repository,
    base: &str,
    ours: &str,
    theirs: &str,
) -> std::result::Result<Vec<String>, RepositoryError> {
    let base_files = flatten_tree(repo, repo.show_tree(base).await?, &mut false).await?;
    let ours_files = flatten_tree(repo, repo.show_tree(ours).await?, &mut false).await?;
    let theirs_files = flatten_tree(repo, repo.show_tree(theirs).await?, &mut false).await?;

    let mut paths = std::collections::BTreeSet::new();
    paths.extend(base_files.keys().cloned());
    paths.extend(ours_files.keys().cloned());
    paths.extend(theirs_files.keys().cloned());

    let mut conflicts = Vec::new();
    for path in paths {
        let b = base_files.get(&path);
        let o = ours_files.get(&path);
        let t = theirs_files.get(&path);
        match (b, o, t) {
            (Some(bf), Some(of), Some(tf)) => {
                let o_changed = of.object_id != bf.object_id || of.mode != bf.mode;
                let t_changed = tf.object_id != bf.object_id || tf.mode != bf.mode;
                if o_changed && t_changed && (of.object_id != tf.object_id || of.mode != tf.mode) {
                    conflicts.push(path);
                }
            }
            (Some(_), Some(_), None) => {
                // deleted in theirs, exists in base and ours: conflict only if ours changed
                let bf = b.unwrap();
                let of = o.unwrap();
                if of.object_id != bf.object_id || of.mode != bf.mode {
                    conflicts.push(path);
                }
            }
            (Some(_), None, Some(_)) => {
                let bf = b.unwrap();
                let tf = t.unwrap();
                if tf.object_id != bf.object_id || tf.mode != bf.mode {
                    conflicts.push(path);
                }
            }
            (None, Some(of), Some(tf)) => {
                if of.object_id != tf.object_id || of.mode != tf.mode {
                    conflicts.push(path);
                }
            }
            _ => {}
        }
    }
    Ok(conflicts)
}

#[derive(Serialize)]
struct MergeConflictDetail {
    path: String,
    base: Option<String>,
    target: Option<String>,
    source: Option<String>,
    marked: Option<String>,
    binary: bool,
}

async fn build_merge_conflict_details(
    repo: &Repository,
    base_hex: &str,
    target_hex: &str,
    source_hex: &str,
    conflicts: &[String],
) -> Vec<MergeConflictDetail> {
    let mut out = Vec::new();
    let base_files = flatten_tree(repo, match repo.show_tree(base_hex).await { Ok(t)=>t, Err(_)=>return out }, &mut false).await.unwrap_or_default();
    let ours_files = flatten_tree(repo, match repo.show_tree(target_hex).await { Ok(t)=>t, Err(_)=>return out }, &mut false).await.unwrap_or_default(); // target
    let theirs_files = flatten_tree(repo, match repo.show_tree(source_hex).await { Ok(t)=>t, Err(_)=>return out }, &mut false).await.unwrap_or_default(); // source
    for path in conflicts {
        let b = base_files.get(path);
        let o = ours_files.get(path);
        let t = theirs_files.get(path);
        let base = match b {
            Some(file) => match repo.storage().object_store().get(&file.object_id).await { Ok(Some(bytes)) => String::from_utf8(bytes).ok(), _ => None },
            None => None,
        };
        let target = match o {
            Some(file) => match repo.storage().object_store().get(&file.object_id).await { Ok(Some(bytes)) => String::from_utf8(bytes).ok(), _ => None },
            None => None,
        };
        let source = match t {
            Some(file) => match repo.storage().object_store().get(&file.object_id).await { Ok(Some(bytes)) => String::from_utf8(bytes).ok(), _ => None },
            None => None,
        };
        let binary = (b.is_some() && base.is_none()) || (o.is_some() && target.is_none()) || (t.is_some() && source.is_none());
        let marked = if !binary {
            let tgt_s = target.clone().unwrap_or_default();
            let src_s = source.clone().unwrap_or_default();
            Some(format!("<<<<<<< target\n{}\n=======\n{}\n>>>>>>> source\n", tgt_s, src_s))
        } else { None };
        out.push(MergeConflictDetail { path: path.clone(), base, target, source, marked, binary });
    }
    out
}

enum MergeExecError {
    Conflicts(Vec<String>),
    Other(String),
}

async fn perform_three_way_merge(
    repo: &Repository,
    source_commit_hex: &str,
    target_commit_hex: &str,
    source_branch: &str,
    target_branch: &str,
    actor: &str,
    resolutions: &std::collections::BTreeMap<String, String>,
) -> std::result::Result<String, MergeExecError> {
    let source_id = chita_core::ids::CommitId::from_hex(source_commit_hex)
        .map_err(|_| MergeExecError::Other("Commit origen inválido".to_string()))?;
    let target_id = chita_core::ids::CommitId::from_hex(target_commit_hex)
        .map_err(|_| MergeExecError::Other("Commit destino inválido".to_string()))?;

    let base_id = find_merge_base(repo, source_id, target_id)
        .await
        .map_err(|e| MergeExecError::Other(format!("No se pudo calcular la base de merge: {e}")))?
        .ok_or_else(|| MergeExecError::Other("No hay ancestro común".to_string()))?;

    let base_hex = base_id.to_hex();
    let conflicts = compute_merge_conflicts(repo, &base_hex, target_commit_hex, source_commit_hex)
        .await
        .map_err(|e| MergeExecError::Other(format!("No se pudieron calcular conflictos: {e}")))?;
    let unresolved: Vec<String> = conflicts.iter().filter(|p| !resolutions.contains_key(*p)).cloned().collect();
    if !unresolved.is_empty() {
        return Err(MergeExecError::Conflicts(unresolved));
    }

    let base_files = flatten_tree(repo, repo.show_tree(&base_hex).await.map_err(repo_err)?, &mut false).await.map_err(repo_err)?;
    let ours_files = flatten_tree(repo, repo.show_tree(target_commit_hex).await.map_err(repo_err)?, &mut false).await.map_err(repo_err)?;
    let theirs_files = flatten_tree(repo, repo.show_tree(source_commit_hex).await.map_err(repo_err)?, &mut false).await.map_err(repo_err)?;

    let mut paths = std::collections::BTreeSet::new();
    paths.extend(base_files.keys().cloned());
    paths.extend(ours_files.keys().cloned());
    paths.extend(theirs_files.keys().cloned());

    let mut merged: BTreeMap<String, TreeFile> = BTreeMap::new();
    for path in paths {
        let b = base_files.get(&path);
        let o = ours_files.get(&path);      // target
        let t = theirs_files.get(&path);    // source
        let resolution = resolutions.get(&path).map(|s| s.as_str());
        let pick = |side: &str| -> Option<TreeFile> {
            match side {
                "target" | "ours" => o.cloned(),
                "source" | "theirs" => t.cloned(),
                "base" => b.cloned(),
                _ => None,
            }
        };
        let chosen = match (b, o, t) {
            (Some(bf), Some(of), Some(tf)) => {
                let o_changed = of.object_id != bf.object_id || of.mode != bf.mode;
                let t_changed = tf.object_id != bf.object_id || tf.mode != bf.mode;
                if !o_changed && !t_changed { Some(of.clone()) }
                else if o_changed && !t_changed { Some(of.clone()) }
                else if !o_changed && t_changed { Some(tf.clone()) }
                else if of.object_id == tf.object_id && of.mode == tf.mode { Some(of.clone()) }
                else {
                    if let Some(r) = resolution { pick(r) } else { return Err(MergeExecError::Conflicts(vec![path])); }
                }
            }
            (Some(bf), Some(of), None) => {
                let o_changed = of.object_id != bf.object_id || of.mode != bf.mode;
                if o_changed {
                    if let Some(r) = resolution { pick(r) } else { return Err(MergeExecError::Conflicts(vec![path])); }
                } else { None }
            }
            (Some(bf), None, Some(tf)) => {
                let t_changed = tf.object_id != bf.object_id || tf.mode != bf.mode;
                if t_changed {
                    if let Some(r) = resolution { pick(r) } else { return Err(MergeExecError::Conflicts(vec![path])); }
                } else { None }
            }
            (Some(_), None, None) => {
                if let Some(r) = resolution { pick(r) } else { None }
            },
            (None, Some(of), Some(tf)) => {
                if of.object_id == tf.object_id && of.mode == tf.mode { Some(of.clone()) }
                else if let Some(r) = resolution { pick(r) } else { return Err(MergeExecError::Conflicts(vec![path])); }
            }
            (None, Some(of), None) => Some(of.clone()),
            (None, None, Some(tf)) => Some(tf.clone()),
            (None, None, None) => None,
        };
        if let Some(file) = chosen {
            merged.insert(path, file);
        }
    }

    let mut builder = chita_repository::TreeBuilder::new();
    for (path, file) in merged {
        builder.add_entry(path, file.object_id, file.mode.as_octal());
    }
    let tree_id = builder
        .build(repo.storage())
        .await
        .map_err(|e| MergeExecError::Other(format!("No se pudo construir el árbol de merge: {e}")))?;

    let author = chita_core::crypto::AuthorInfo {
        name: actor.to_string(),
        email: format!("{}@local", actor),
        timestamp: chrono::Utc::now(),
        tz_offset: 0,
    };
    let message = format!("Merge pull request: {} -> {}", source_branch, target_branch);
    let commit = Commit::new(
        tree_id,
        vec![target_id, source_id],
        author.clone(),
        author,
        message,
        None,
    );
    commit
        .validate()
        .map_err(|e| MergeExecError::Other(format!("Commit de merge inválido: {e}")))?;
    let commit_data = chita_protocol::to_cbor(&commit)
        .map_err(|e| MergeExecError::Other(format!("No se pudo serializar el commit de merge: {e}")))?;
    let object_id = repo
        .storage()
        .object_store()
        .put(chita_core::ObjectKind::Commit, &commit_data)
        .await
        .map_err(|e| MergeExecError::Other(format!("No se pudo guardar el commit de merge: {e}")))?;
    let commit_id = chita_core::ids::CommitId::from(object_id);
    Ok(commit_id.to_hex())
}

fn repo_err(e: RepositoryError) -> MergeExecError {
    MergeExecError::Other(e.to_string())
}

async fn diff_trees_for_revisions(
    repo: &Repository,
    old_revision: &str,
    new_revision: &str,
) -> std::result::Result<(Vec<CommitFileChange>, usize, usize, bool), RepositoryError> {
    let new_tree = repo.show_tree(new_revision).await?;
    let old_tree = repo.show_tree(old_revision).await?;

    let mut truncated = false;
    let old_files = flatten_tree(repo, old_tree, &mut truncated).await?;
    let new_files = flatten_tree(repo, new_tree, &mut truncated).await?;
    let paths = old_files
        .keys()
        .chain(new_files.keys())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut files = Vec::new();
    let mut insertions = 0;
    let mut total_deletions = 0;
    let mut remaining_diff_bytes = MAX_COMMIT_DIFF_BYTES;

    for path in paths {
        let old = old_files.get(&path);
        let new = new_files.get(&path);
        if matches!((old, new), (Some(old), Some(new)) if old.object_id == new.object_id && old.mode == new.mode)
        {
            continue;
        }
        if files.len() == MAX_COMMIT_DIFF_FILES {
            truncated = true;
            break;
        }

        let status = match (old, new) {
            (None, Some(_)) => "added",
            (Some(_), None) => "deleted",
            (Some(old), Some(new)) if old.mode != new.mode => "mode_changed",
            (Some(_), Some(_)) => "modified",
            (None, None) => continue,
        };
        let old_bytes = match old {
            Some(file) => load_tree_blob(repo, &file.object_id).await?,
            None => Vec::new(),
        };
        let new_bytes = match new {
            Some(file) => load_tree_blob(repo, &file.object_id).await?,
            None => Vec::new(),
        };
        let too_large = old_bytes.len() > MAX_DIFF_FILE_BYTES || new_bytes.len() > MAX_DIFF_FILE_BYTES;
        let old_text = std::str::from_utf8(&old_bytes).ok();
        let new_text = std::str::from_utf8(&new_bytes).ok();
        let binary = old_bytes.contains(&0)
            || new_bytes.contains(&0)
            || old_text.is_none()
            || new_text.is_none();

        let (additions, deletions, diff, file_truncated) = if binary || too_large {
            (0, 0, None, too_large)
        } else {
            let diff = TextDiff::from_lines(old_text.unwrap_or_default(), new_text.unwrap_or_default());
            let mut additions = 0;
            let mut deletions = 0;
            for change in diff.iter_all_changes() {
                match change.tag() {
                    ChangeTag::Insert => additions += 1,
                    ChangeTag::Delete => deletions += 1,
                    ChangeTag::Equal => {}
                }
            }

            let mut unified = diff.unified_diff();
            unified.context_radius(3);
            let rendered = format!("--- a/{path}\n+++ b/{path}\n{}", unified);
            let file_truncated = rendered.len() > remaining_diff_bytes;
            let diff = truncate_utf8(rendered, remaining_diff_bytes);
            remaining_diff_bytes = remaining_diff_bytes.saturating_sub(diff.len());
            (additions, deletions, Some(diff), file_truncated)
        };

        insertions += additions;
        total_deletions += deletions;
        truncated |= file_truncated;
        files.push(CommitFileChange {
            path,
            status,
            additions,
            deletions,
            binary,
            truncated: file_truncated,
            diff,
        });
    }

    Ok((files, insertions, total_deletions, truncated))
}

async fn require_dashboard_session(
    State(auth): State<DashboardAuth>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let token = request
        .headers()
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|cookie| {
                cookie
                    .trim()
                    .strip_prefix("chita_session=")
                    .map(str::to_string)
            })
        });

    if token
        .as_deref()
        .map(|token| constant_time_eq(token.as_bytes(), auth.token.as_bytes()))
        .unwrap_or(false)
    {
        let mut response = next.run(request).await;
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |difference, (left, right)| difference | (left ^ right))
        == 0
}

/// Pick the identity configured through the CLI, falling back to the repository copy.
fn default_identity(cli_identity: Option<String>, repository_identity: Option<String>) -> Option<String> {
    cli_identity.or(repository_identity)
}

async fn nodes(State(state): State<DashboardState>) -> Json<NetworkSnapshot> {
    let mut snap = state.network.read().await.clone();
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    for p in &mut snap.peers {
        p.alias = cfg.network.peer_aliases.get(&p.peer_id).cloned();
    }
    Json(snap)
}

async fn events(
    State(state): State<DashboardState>,
) -> Sse<impl Stream<Item = std::result::Result<Event, Infallible>>> {
    let mut interval = tokio::time::interval(LIVE_SNAPSHOT_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let stream = stream::unfold((state, interval), |(state, mut interval)| async move {
        interval.tick().await;
        let event = match build_snapshot(&state).await {
            Ok(snapshot) => json_event("snapshot", &snapshot),
            Err(error) => {
                eprintln!("Failed to build dashboard live snapshot: {error}");
                Event::default()
                    .event("dashboard-error")
                    .data("Failed to refresh dashboard data")
            }
        };
        Some((Ok(event), (state, interval)))
    });

    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn tree(State(state): State<DashboardState>, Query(query): Query<TreeQuery>) -> Response {
    let revision = query.revision.unwrap_or_else(|| "HEAD".to_string());
    let path = query.path.unwrap_or_default();
    if !valid_repository_path(&path) {
        return (StatusCode::BAD_REQUEST, "Invalid repository path").into_response();
    }

    match build_tree(&state.repo, &revision, &path).await {
        Ok(listing) => Json(listing).into_response(),
        Err(error) => {
            eprintln!("Failed to load dashboard tree `{revision}:{path}`: {error}");
            (StatusCode::NOT_FOUND, "Could not load repository tree").into_response()
        }
    }
}

async fn file_preview(
    State(state): State<DashboardState>,
    Query(query): Query<TreeQuery>,
) -> Response {
    let revision = query.revision.unwrap_or_else(|| "HEAD".to_string());
    let path = query.path.unwrap_or_default();
    if path.is_empty() || !valid_repository_path(&path) {
        return (StatusCode::BAD_REQUEST, "Invalid repository file path").into_response();
    }

    let content = match state.repo.show_blob(&revision, &path).await {
        Ok(content) => content,
        Err(error) => {
            eprintln!("Failed to load dashboard file `{revision}:{path}`: {error}");
            return (StatusCode::NOT_FOUND, "Could not load repository file").into_response();
        }
    };
    if content.len() > MAX_FILE_PREVIEW_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            "File is too large to preview in the dashboard",
        )
            .into_response();
    }

    Json(BlobPreview {
        path,
        content: String::from_utf8_lossy(&content).into_owned(),
    })
    .into_response()
}

async fn commit_details(
    State(state): State<DashboardState>,
    AxumPath(revision): AxumPath<String>,
) -> Response {
    match build_commit_details(&state.repo, &revision).await {
        Ok(details) => Json(details).into_response(),
        Err(error) => {
            eprintln!("Failed to load dashboard commit `{revision}`: {error}");
            (StatusCode::NOT_FOUND, "Could not load commit details").into_response()
        }
    }
}

async fn build_snapshot(
    state: &DashboardState,
) -> std::result::Result<DashboardSnapshot, RepositoryError> {
    Ok(DashboardSnapshot {
        overview: load_overview(state).await?,
        network: state.network.read().await.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
    })
}

async fn load_overview(
    state: &DashboardState,
) -> std::result::Result<DashboardOverview, RepositoryError> {
    if let Some(snapshot) = state.overview_cache.read().await.as_ref() {
        if snapshot.updated_at.elapsed() < OVERVIEW_CACHE_TTL {
            return Ok(snapshot.value.clone());
        }
    }

    let _refresh_guard = state.overview_refresh.lock().await;
    if let Some(snapshot) = state.overview_cache.read().await.as_ref() {
        if snapshot.updated_at.elapsed() < OVERVIEW_CACHE_TTL {
            return Ok(snapshot.value.clone());
        }
    }

    let mut value = build_overview(&state.repo).await?;
    // Prefer real clone/invite URL (peerId@ip:port) over the plain chita://<name> fallback.
    let chita_dir = state.repo.path().join(".chita");
    let cfg = match chita_storage::FsStorage::open(&chita_dir).await {
        Ok(fs) => fs.config_store().load().await.unwrap_or_else(|_| state.repo.storage().config()),
        Err(_) => state.repo.storage().config(),
    };
    let net = state.network.read().await;
    let local_peer_id = net.local_peer_id.clone();
    drop(net);
    if let (Some(pid), Some(addr)) = (local_peer_id.as_ref(), cfg.network.listen_addr.as_ref()) {
        let parts: Vec<&str> = addr.trim().trim_start_matches('/').split('/').collect();
        if parts.len() >= 4 && parts[0] == "ip4" && parts[2] == "tcp" {
            let repo_name = state.repo.path().file_name().and_then(|s| s.to_str()).unwrap_or("repo");
            value.repository_url = format!("chita://{}@{}:{}/{}", pid, parts[1], parts[3], repo_name);
        }
    }
    *state.overview_cache.write().await = Some(CachedOverview {
        value: value.clone(),
        updated_at: Instant::now(),
    });
    Ok(value)
}

async fn build_overview(
    repo: &Repository,
) -> std::result::Result<DashboardOverview, RepositoryError> {
    let status = repo.status().await?;
    let commits = repo
        .log(Some(RECENT_COMMIT_LIMIT), None, None, None)
        .await?;
    let branch_refs = repo.storage().index().list_refs("refs/heads/").await?;
    let head_ref = repo.storage().index().get_ref("HEAD").await?;
    let current_branch = match head_ref {
        Some(reference) if reference.symbolic => reference
            .symbolic_target
            .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_string)),
        _ => None,
    };
    let mut branches = Vec::new();
    for reference in branch_refs {
        if let Some(name) = reference.name.strip_prefix("refs/heads/") {
            branches.push(BranchSummary {
                name: name.to_string(),
                target_commit: reference.target.to_string(),
                is_current: current_branch.as_deref() == Some(name),
            });
        }
    }

    let repository = repository_name(repo.path());
    Ok(DashboardOverview {
        repository: repository.clone(),
        repository_path: repo.path().display().to_string(),
        repository_url: format!("chita://{}", repository),
        current_branch,
        branches,
        staged: status
            .staged
            .into_iter()
            .map(|entry| ChangedPath {
                path: entry.path,
                status: format!("{:?}", entry.status),
            })
            .collect(),
        unstaged: status
            .unstaged
            .into_iter()
            .map(|change| match change {
                WorktreeChange::Modified { path, .. } => ChangedPath {
                    path,
                    status: "Modified".to_string(),
                },
                WorktreeChange::Deleted { path, .. } => ChangedPath {
                    path,
                    status: "Deleted".to_string(),
                },
                WorktreeChange::TypeChange { path, .. } => ChangedPath {
                    path,
                    status: "Type change".to_string(),
                },
            })
            .collect(),
        untracked: status.untracked,
        commits: commits.into_iter().map(commit_summary).collect(),
    })
}

async fn build_tree(
    repo: &Repository,
    revision: &str,
    path: &str,
) -> std::result::Result<TreeListing, RepositoryError> {
    let mut tree: Tree = repo.show_tree(revision).await?;
    let mut components = Vec::new();
    for component in path.split('/') {
        if !component.is_empty() {
            components.push(component.to_string());
        }
    }
    for component in components {
        let entry = tree
            .get_entry(&component)
            .ok_or_else(|| RepositoryError::InvalidRevSpec {
                spec: format!("{revision}:{path}"),
            })?;
        if entry.mode != FileMode::Directory {
            return Err(RepositoryError::InvalidRevSpec {
                spec: format!("{revision}:{path}"),
            });
        }

        let data = repo
            .storage()
            .object_store()
            .get(&entry.object_id)
            .await?
            .ok_or_else(|| RepositoryError::ObjectNotFound {
                id: entry.object_id.to_hex(),
            })?;
        tree = chita_protocol::from_cbor(&data)?;
    }

    Ok(TreeListing {
        revision: revision.to_string(),
        path: path.to_string(),
        entries: tree
            .entries()
            .iter()
            .map(|entry: &TreeEntry| TreeEntrySummary {
                name: entry.name.clone(),
                path: if path.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{path}/{}", entry.name)
                },
                kind: if entry.mode == FileMode::Directory {
                    "directory"
                } else {
                    "file"
                },
                object_id: entry.object_id.to_hex(),
            })
            .collect(),
    })
}

async fn build_commit_details(
    repo: &Repository,
    revision: &str,
) -> std::result::Result<CommitDetails, RepositoryError> {
    let commit = repo.show_commit(revision).await?;
    let parent_id = commit.parent_ids().first().map(ToString::to_string);
    let new_tree = repo.show_tree(revision).await?;
    let old_tree = match parent_id.as_deref() {
        Some(parent) => repo.show_tree(parent).await?,
        None => Tree::empty(),
    };

    let mut truncated = false;
    let old_files = flatten_tree(repo, old_tree, &mut truncated).await?;
    let new_files = flatten_tree(repo, new_tree, &mut truncated).await?;
    let paths = old_files
        .keys()
        .chain(new_files.keys())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut files = Vec::new();
    let mut insertions = 0;
    let mut total_deletions = 0;
    let mut remaining_diff_bytes = MAX_COMMIT_DIFF_BYTES;

    for path in paths {
        let old = old_files.get(&path);
        let new = new_files.get(&path);
        if matches!((old, new), (Some(old), Some(new)) if old.object_id == new.object_id && old.mode == new.mode)
        {
            continue;
        }
        if files.len() == MAX_COMMIT_DIFF_FILES {
            truncated = true;
            break;
        }

        let status = match (old, new) {
            (None, Some(_)) => "added",
            (Some(_), None) => "deleted",
            (Some(old), Some(new)) if old.mode != new.mode => "mode_changed",
            (Some(_), Some(_)) => "modified",
            (None, None) => continue,
        };
        let old_bytes = match old {
            Some(file) => load_tree_blob(repo, &file.object_id).await?,
            None => Vec::new(),
        };
        let new_bytes = match new {
            Some(file) => load_tree_blob(repo, &file.object_id).await?,
            None => Vec::new(),
        };
        let too_large =
            old_bytes.len() > MAX_DIFF_FILE_BYTES || new_bytes.len() > MAX_DIFF_FILE_BYTES;
        let old_text = std::str::from_utf8(&old_bytes).ok();
        let new_text = std::str::from_utf8(&new_bytes).ok();
        let binary = old_bytes.contains(&0)
            || new_bytes.contains(&0)
            || old_text.is_none()
            || new_text.is_none();

        let (additions, deletions, diff, file_truncated) = if binary || too_large {
            (0, 0, None, too_large)
        } else {
            let diff =
                TextDiff::from_lines(old_text.unwrap_or_default(), new_text.unwrap_or_default());
            let mut additions = 0;
            let mut deletions = 0;
            for change in diff.iter_all_changes() {
                match change.tag() {
                    ChangeTag::Insert => additions += 1,
                    ChangeTag::Delete => deletions += 1,
                    ChangeTag::Equal => {}
                }
            }

            let mut unified = diff.unified_diff();
            unified.context_radius(3);
            let rendered = format!("--- a/{path}\n+++ b/{path}\n{}", unified);
            let file_truncated = rendered.len() > remaining_diff_bytes;
            let diff = truncate_utf8(rendered, remaining_diff_bytes);
            remaining_diff_bytes = remaining_diff_bytes.saturating_sub(diff.len());
            (additions, deletions, Some(diff), file_truncated)
        };

        insertions += additions;
        total_deletions += deletions;
        truncated |= file_truncated;
        files.push(CommitFileChange {
            path,
            status,
            additions,
            deletions,
            binary,
            truncated: file_truncated,
            diff,
        });
    }

    Ok(CommitDetails {
        commit: commit_summary(commit),
        parent_id,
        files,
        insertions,
        deletions: total_deletions,
        truncated,
    })
}

async fn flatten_tree(
    repo: &Repository,
    root: Tree,
    truncated: &mut bool,
) -> std::result::Result<BTreeMap<String, TreeFile>, RepositoryError> {
    let mut files = BTreeMap::new();
    let mut pending = vec![(root, String::new())];
    let mut visited_entries = 0;

    while let Some((tree, parent_path)) = pending.pop() {
        for entry in tree.entries() {
            visited_entries += 1;
            if visited_entries > MAX_TREE_DIFF_ENTRIES {
                *truncated = true;
                return Ok(files);
            }
            let path = if parent_path.is_empty() {
                entry.name.clone()
            } else {
                format!("{parent_path}/{}", entry.name)
            };

            if entry.mode == FileMode::Directory {
                let data = repo
                    .storage()
                    .object_store()
                    .get(&entry.object_id)
                    .await?
                    .ok_or_else(|| RepositoryError::ObjectNotFound {
                        id: entry.object_id.to_hex(),
                    })?;
                let tree: Tree = chita_protocol::from_cbor(&data)?;
                pending.push((tree, path));
            } else if matches!(
                entry.mode,
                FileMode::Regular | FileMode::Executable | FileMode::Symlink
            ) {
                files.insert(
                    path,
                    TreeFile {
                        object_id: entry.object_id,
                        mode: entry.mode,
                    },
                );
            }
        }
    }

    Ok(files)
}

async fn load_tree_blob(
    repo: &Repository,
    object_id: &chita_core::ids::ObjectId,
) -> std::result::Result<Vec<u8>, RepositoryError> {
    repo.storage()
        .object_store()
        .get(object_id)
        .await?
        .ok_or_else(|| RepositoryError::ObjectNotFound {
            id: object_id.to_hex(),
        })
}

fn truncate_utf8(mut value: String, max_bytes: usize) -> String {
    if value.len() > max_bytes {
        let mut end = max_bytes;
        while !value.is_char_boundary(end) {
            end -= 1;
        }
        value.truncate(end);
    }
    value
}

fn valid_repository_path(path: &str) -> bool {
    if path.starts_with('/') || path.contains('\\') {
        return false;
    }

    for component in path.split('/') {
        if component == "." || component == ".." {
            return false;
        }
    }
    true
}

fn json_event<T: Serialize>(event_name: &str, value: &T) -> Event {
    match serde_json::to_string(value) {
        Ok(payload) => Event::default().event(event_name).data(payload),
        Err(error) => {
            eprintln!("Failed to serialize dashboard event `{event_name}`: {error}");
            Event::default()
                .event("dashboard-error")
                .data("Failed to serialize dashboard data")
        }
    }
}

async fn initialize_mesh(
    repo: Repository,
    network: std::sync::Arc<RwLock<NetworkSnapshot>>,
    identity: Option<libp2p::identity::Keypair>,
) {
    let mesh_config = match PrivateMeshConfig::try_from(&repo.config().network) {
        Ok(config) => config,
        Err(error) => {
            let local_peer_id = network.read().await.local_peer_id.clone();
            let state = if matches!(&error, chita_p2p::MeshError::ListenAddressRequired) {
                NetworkState::NotConfigured
            } else {
                NetworkState::Error
            };
            update_network(
                &network,
                NetworkSnapshot {
                    state,
                    message: error.to_string(),
                    local_peer_id,
                    peers: Vec::new(),
                },
            )
            .await;
            return;
        }
    };

    if let Err(error) = mesh_config.connectivity() {
        let local_peer_id = network.read().await.local_peer_id.clone();
        update_network(
            &network,
            NetworkSnapshot {
                state: NetworkState::NotConfigured,
                message: error.to_string(),
                local_peer_id,
                peers: Vec::new(),
            },
        )
        .await;
        return;
    }

    let Some(identity) = identity else {
        publish_mesh_error(
            &network,
            "The dashboard identity is unavailable".to_string(),
        )
        .await;
        return;
    };

    let mut mesh = match PrivateMesh::new(mesh_config, identity) {
        Ok(mesh) => mesh,
        Err(error) => {
            publish_mesh_error(&network, error.to_string()).await;
            return;
        }
    };
    if let Err(error) = mesh.start() {
        publish_mesh_error(&network, error.to_string()).await;
        return;
    }

    let local_peer_id = mesh.local_peer_id().to_string();
    update_network(
        &network,
        NetworkSnapshot {
            state: NetworkState::Connecting,
            message: "Connecting to configured private NetBird peers".to_string(),
            local_peer_id: Some(local_peer_id),
            peers: Vec::new(),
        },
    )
    .await;
    tokio::spawn(track_mesh(mesh, network));
}

async fn track_mesh(mut mesh: PrivateMesh, network: std::sync::Arc<RwLock<NetworkSnapshot>>) {
    let local_peer_id = mesh.local_peer_id().to_string();
    let mut peers = BTreeMap::<String, PeerSnapshot>::new();

    loop {
        match mesh.next_event().await {
            SwarmEvent::ConnectionEstablished { peer_id, .. } => {
                let id = peer_id.to_string();
                peers
                    .entry(id.clone())
                    .and_modify(|peer| {
                        peer.connected = true;
                        peer.last_error = None;
                    })
                    .or_insert(PeerSnapshot {
                        peer_id: id,
                        connected: true,
                        latency_ms: None,
                        last_error: None,
                        alias: None,
                    });
            }
            SwarmEvent::ConnectionClosed { peer_id, .. } => {
                let id = peer_id.to_string();
                peers
                    .entry(id.clone())
                    .and_modify(|peer| peer.connected = false)
                    .or_insert(PeerSnapshot {
                        peer_id: id,
                        connected: false,
                        latency_ms: None,
                        last_error: None,
                        alias: None,
                    });
            }
            SwarmEvent::OutgoingConnectionError {
                peer_id: Some(peer_id),
                error,
                ..
            } => {
                let id = peer_id.to_string();
                peers
                    .entry(id.clone())
                    .and_modify(|peer| peer.last_error = Some(error.to_string()))
                    .or_insert(PeerSnapshot {
                        peer_id: id,
                        connected: false,
                        latency_ms: None,
                        last_error: Some(error.to_string()),
                        alias: None,
                    });
            }
            SwarmEvent::Behaviour(MeshBehaviourEvent::Ping(event)) => {
                let id = event.peer.to_string();
                let peer = peers.entry(id.clone()).or_insert(PeerSnapshot {
                    peer_id: id,
                    connected: true,
                    latency_ms: None,
                    last_error: None,
                    alias: None,
                });
                match event.result {
                    Ok(round_trip_time) => {
                        peer.connected = true;
                        peer.latency_ms = Some(round_trip_time.as_millis());
                        peer.last_error = None;
                    }
                    Err(error) => peer.last_error = Some(error.to_string()),
                }
            }
            SwarmEvent::Behaviour(MeshBehaviourEvent::Sync(_)) => {
                // Sync requests are handled by `chita sync`; dashboard ignores them for now.
            }
            _ => {}
        }

        let connected_count = peers.values().filter(|peer| peer.connected).count();
        update_network(
            &network,
            NetworkSnapshot {
                state: if connected_count > 0 {
                    NetworkState::Connected
                } else {
                    NetworkState::Connecting
                },
                message: if connected_count > 0 {
                    format!("{connected_count} private peer(s) connected")
                } else {
                    "Waiting for private peer connections".to_string()
                },
                local_peer_id: Some(local_peer_id.clone()),
                peers: peers.values().cloned().collect(),
            },
        )
        .await;
    }
}

async fn publish_mesh_error(network: &RwLock<NetworkSnapshot>, message: String) {
    eprintln!("Chita Admin private mesh unavailable: {message}");
    let local_peer_id = network.read().await.local_peer_id.clone();
    update_network(
        network,
        NetworkSnapshot {
            state: NetworkState::Error,
            message,
            local_peer_id,
            peers: Vec::new(),
        },
    )
    .await;
}

async fn update_network(network: &RwLock<NetworkSnapshot>, snapshot: NetworkSnapshot) {
    *network.write().await = snapshot;
}

fn repository_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn commit_summary(commit: Commit) -> CommitSummary {
    let id = commit.id().to_string();
    let parent_ids = commit.parent_ids().iter().map(|p| p.to_string()).collect();
    CommitSummary {
        short_id: id.chars().take(12).collect(),
        id,
        message: commit.message().to_string(),
        author: commit.author().name.clone(),
        timestamp: commit.author().timestamp.to_rfc3339(),
        parent_ids,
    }
}

fn open_browser(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map(|_| ())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn().map(|_| ())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = url;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "automatic browser launch is not supported on this platform",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use chita_core::config::ChitaConfig;
    use futures::StreamExt;
    use tempfile::TempDir;
    use tower::ServiceExt;

    async fn create_repository() -> (TempDir, Repository) {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path(), ChitaConfig::default())
            .await
            .unwrap();
        (temp_dir, repo)
    }

    async fn json_request(router: Router, uri: &str) -> (StatusCode, serde_json::Value) {
        let response = router
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::COOKIE, "chita_session=test-session-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let payload = serde_json::from_slice(&body).unwrap();
        (status, payload)
    }

    #[tokio::test]
    async fn dashboard_binds_only_to_loopback() {
        let listener = bind_loopback().await.unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
    }

    #[test]
    fn default_identity_prefers_cli_configuration() {
        assert_eq!(
            default_identity(Some("cli".to_string()), Some("repository".to_string())),
            Some("cli".to_string())
        );
        assert_eq!(
            default_identity(None, Some("repository".to_string())),
            Some("repository".to_string())
        );
        assert_eq!(default_identity(None, None), None);
    }

    #[tokio::test]
    async fn overview_returns_empty_history_and_unborn_branch() {
        let (_temp_dir, repo) = create_repository().await;
        let (status, payload) = json_request(router(repo), "/api/overview").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(payload["commits"], serde_json::json!([]));
        assert_eq!(payload["branches"], serde_json::json!([]));
        assert_eq!(payload["current_branch"], "main");
    }

    #[tokio::test]
    async fn pull_requests_empty_by_default() {
        let (_temp_dir, repo) = create_repository().await;
        let (status, payload) = json_request(router(repo), "/api/pull-requests").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(payload, serde_json::json!([]));
    }

    #[tokio::test]
    async fn pull_requests_lists_created_records() {
        let (_temp_dir, repo) = create_repository().await;
        let store = PullRequestStore::from_repo(repo.path());
        store
            .create(chita_pr::NewPullRequest {
                title: "Demo PR".to_string(),
                description: String::new(),
                source_branch: "feat/demo".to_string(),
                target_branch: "main".to_string(),
                author: "tester".to_string(),
                assignee: None,
            })
            .unwrap();

        let (status, payload) = json_request(router(repo), "/api/pull-requests").await;

        assert_eq!(status, StatusCode::OK);
        let items = payload.as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["source_branch"], "feat/demo");
        assert_eq!(items[0]["status"], "open");
    }

    #[tokio::test]
    async fn protected_api_requires_session_and_exchange_sets_http_only_cookie() {
        let (_temp_dir, repo) = create_repository().await;
        let router = router(repo);
        let unauthorized = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/overview")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let replay = router.clone();
        let exchange = router
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"token":"test-session-token"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(exchange.status(), StatusCode::OK);
        assert_eq!(
            exchange.headers().get(header::SET_COOKIE).unwrap(),
            "chita_session=test-session-token; HttpOnly; SameSite=Strict; Path=/"
        );

        let replayed_exchange = replay
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"token":"test-session-token"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(replayed_exchange.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn concurrent_overview_requests_share_repository_refresh() {
        let (_temp_dir, repo) = create_repository().await;
        let app = router(repo);
        let (first, second) = tokio::join!(
            json_request(app.clone(), "/api/overview"),
            json_request(app, "/api/overview"),
        );

        assert_eq!(first.0, StatusCode::OK);
        assert_eq!(second.0, StatusCode::OK);
        assert_eq!(first.1["repository"], second.1["repository"]);
    }

    #[tokio::test]
    async fn overview_returns_recent_commits_and_status() {
        let (_temp_dir, repo) = create_repository().await;
        tokio::fs::write(repo.path().join("README.md"), "hello")
            .await
            .unwrap();
        repo.add("README.md").await.unwrap();
        repo.commit("<script>alert('dashboard')</script>", None, false, None)
            .await
            .unwrap();
        tokio::fs::write(repo.path().join("todo.txt"), "untracked")
            .await
            .unwrap();
        let expected_repository_name = repository_name(repo.path());

        let (status, payload) = json_request(router(repo), "/api/overview").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            payload["commits"][0]["message"],
            "<script>alert('dashboard')</script>"
        );
        assert_eq!(payload["repository"], expected_repository_name);
        assert_eq!(payload["untracked"], serde_json::json!(["todo.txt"]));
        assert_eq!(payload["branches"][0]["name"], "main");
        assert_eq!(payload["branches"][0]["is_current"], true);
    }

    #[tokio::test]
    async fn code_routes_return_committed_tree_and_safe_blob_preview() {
        let (_temp_dir, repo) = create_repository().await;
        tokio::fs::create_dir(repo.path().join("src"))
            .await
            .unwrap();
        tokio::fs::write(repo.path().join("src\\main.rs"), "fn main() {}")
            .await
            .unwrap();
        repo.add("src").await.unwrap();
        repo.commit("add source", None, false, None).await.unwrap();

        let (tree_status, tree) = json_request(router(repo.clone()), "/api/tree?path=src").await;
        assert_eq!(tree_status, StatusCode::OK);
        assert_eq!(tree["entries"][0]["name"], "main.rs");
        assert_eq!(tree["entries"][0]["kind"], "file");

        let (blob_status, blob) = json_request(router(repo), "/api/blob?path=src%2Fmain.rs").await;
        assert_eq!(blob_status, StatusCode::OK);
        assert_eq!(blob["content"], "fn main() {}");
    }

    #[tokio::test]
    async fn commit_details_include_text_diff_binary_status_and_root_tree_changes() {
        let (_temp_dir, repo) = create_repository().await;
        tokio::fs::write(repo.path().join("README.md"), "one\nold\n")
            .await
            .unwrap();
        repo.add("README.md").await.unwrap();
        repo.commit("initial", None, false, None).await.unwrap();

        tokio::fs::write(repo.path().join("README.md"), "one\nnew\n")
            .await
            .unwrap();
        tokio::fs::write(repo.path().join("notes.txt"), "created\n")
            .await
            .unwrap();
        tokio::fs::write(repo.path().join("image.bin"), [0u8, 1, 2])
            .await
            .unwrap();
        repo.add("README.md").await.unwrap();
        repo.add("notes.txt").await.unwrap();
        repo.add("image.bin").await.unwrap();
        repo.commit("update files", None, false, None)
            .await
            .unwrap();
        let commit_id = repo.show_commit("HEAD").await.unwrap().id().to_string();

        let (status, payload) =
            json_request(router(repo.clone()), &format!("/api/commits/{commit_id}")).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(payload["commit"]["id"], commit_id);
        assert_eq!(payload["insertions"], 2);
        assert_eq!(payload["deletions"], 1);
        let files = payload["files"].as_array().unwrap();
        let readme = files
            .iter()
            .find(|file| file["path"] == "README.md")
            .unwrap();
        assert_eq!(readme["status"], "modified");
        assert_eq!(readme["additions"], 1);
        assert_eq!(readme["deletions"], 1);
        assert!(readme["diff"].as_str().unwrap().contains("+new"));
        assert!(readme["diff"].as_str().unwrap().contains("-old"));
        let binary = files
            .iter()
            .find(|file| file["path"] == "image.bin")
            .unwrap();
        assert_eq!(binary["binary"], true);
        let added = files
            .iter()
            .find(|file| file["path"] == "notes.txt")
            .unwrap();
        assert_eq!(added["status"], "added");

        let (tree_status, tree) =
            json_request(router(repo), &format!("/api/tree?revision={commit_id}")).await;
        assert_eq!(tree_status, StatusCode::OK);
        assert_eq!(tree["revision"], commit_id);
        assert_eq!(tree["entries"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn code_routes_reject_parent_path_components() {
        let (_temp_dir, repo) = create_repository().await;
        let response = router(repo)
            .oneshot(
                Request::builder()
                    .uri("/api/tree?path=..")
                    .header(header::COOKIE, "chita_session=test-session-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn nodes_report_mesh_not_started_in_test_router() {
        let (_temp_dir, repo) = create_repository().await;
        let (status, payload) = json_request(router(repo), "/api/nodes").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(payload["state"], "not_configured");
        assert_eq!(payload["peers"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn mesh_without_identity_reports_network_state_without_blocking_admin() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let mut config = ChitaConfig::default();
        config.network.listen_addr = Some("/ip4/100.100.0.10/tcp/4001".to_string());
        config.network.bootstrap_peers = vec!["/ip4/100.100.0.11/tcp/4001".to_string()];
        let repo = Repository::init(&repo_path, config).await.unwrap();
        let network = std::sync::Arc::new(RwLock::new(NetworkSnapshot {
            state: NetworkState::Checking,
            message: "checking".to_string(),
            local_peer_id: None,
            peers: Vec::new(),
        }));

        initialize_mesh(repo, network.clone(), None).await;
        let snapshot = network.read().await.clone();

        assert!(matches!(snapshot.state, NetworkState::NotConfigured));
        assert_eq!(snapshot.message, "No default CHITA identity is configured");
        assert!(snapshot.peers.is_empty());
    }

    #[tokio::test]
    async fn mesh_with_invalid_overlay_address_reports_visible_error() {
        let temp_dir = TempDir::new().unwrap();
        let repo_path = temp_dir.path().join("repo");
        let mut config = ChitaConfig::default();
        config.network.listen_addr = Some("/ip4/8.8.8.8/tcp/4001".to_string());
        config.network.bootstrap_peers = vec!["/ip4/100.100.0.11/tcp/4001".to_string()];
        let repo = Repository::init(&repo_path, config).await.unwrap();
        let network = std::sync::Arc::new(RwLock::new(NetworkSnapshot {
            state: NetworkState::Checking,
            message: "checking".to_string(),
            local_peer_id: None,
            peers: Vec::new(),
        }));

        initialize_mesh(repo, network.clone(), None).await;
        let snapshot = network.read().await.clone();

        assert!(matches!(snapshot.state, NetworkState::Error));
        assert!(snapshot
            .message
            .contains("not a private NetBird overlay address"));
        assert!(snapshot.peers.is_empty());
    }

    #[tokio::test]
    async fn dashboard_page_serves_vue_or_actionable_build_fallback() {
        let (_temp_dir, repo) = create_repository().await;
        let response = router(repo)
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("Chita Admin"));
        assert!(html.contains("id=\"app\""));
    }

    #[tokio::test]
    async fn sse_route_uses_event_stream_content_type() {
        let (_temp_dir, repo) = create_repository().await;
        let response = router(repo)
            .oneshot(
                Request::builder()
                    .uri("/api/events")
                    .header(header::COOKIE, "chita_session=test-session-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get("content-type").unwrap(),
            "text/event-stream"
        );
    }

    #[tokio::test]
    async fn sse_stream_emits_a_live_repository_snapshot() {
        let (_temp_dir, repo) = create_repository().await;
        let response = router(repo)
            .oneshot(
                Request::builder()
                    .uri("/api/events")
                    .header(header::COOKIE, "chita_session=test-session-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut chunks = response.into_body().into_data_stream();
        let chunk = tokio::time::timeout(Duration::from_secs(2), chunks.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let event = String::from_utf8_lossy(&chunk);

        assert!(event.contains("event: snapshot"));
        assert!(event.contains("\"timestamp\""));
        assert!(event.contains("\"repository\""));
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct TagItem { name: String, target: Option<String>, message: Option<String>, created_at: Option<String> }

async fn tags_list(State(state): State<DashboardState>) -> Response {
    let mut out = Vec::new();
    let tags_dir = state.repo.path().join(".chita").join("refs").join("tags");
    if let Ok(mut rd) = tokio::fs::read_dir(&tags_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.is_empty() { continue; }
            let target = tokio::fs::read_to_string(entry.path()).await.ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            out.push(TagItem { name, target, message: None, created_at: None });
        }
    }
    out.sort_by(|a,b| a.name.cmp(&b.name));
    Json(out).into_response()
}

#[derive(Debug, Deserialize)]
struct CreateTagBody { name: String, target: Option<String>, message: Option<String> }

async fn tags_create(State(state): State<DashboardState>, Json(body): Json<CreateTagBody>) -> Response {
    let name = body.name.trim();
    if name.is_empty() { return (StatusCode::BAD_REQUEST, "Tag name is required").into_response(); }
    let target = body.target.unwrap_or_else(|| "HEAD".to_string());
    // resolve target to commit hex
    let commit = match resolve_branch_commit(&state.repo, &target).await {
        Ok(id) => id.to_hex(),
        Err(_) => {
            // try direct resolve via storage
            let resolved = state.repo.storage().index().resolve_ref(&target).await.ok().flatten();
            match resolved {
                Some(id) => chita_core::ids::CommitId::from(id).to_hex(),
                None => {
                    // try hex
                    if chita_core::ids::CommitId::from_hex(&target).is_ok() { target.clone() } else {
                        return (StatusCode::BAD_REQUEST, format!("Target no válido: {target}")).into_response();
                    }
                }
            }
        }
    };
    let tags_dir = state.repo.path().join(".chita").join("refs").join("tags");
    if let Err(e) = tokio::fs::create_dir_all(&tags_dir).await { return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(); }
    let path = tags_dir.join(name);
    if let Err(e) = tokio::fs::write(&path, format!("{}\n", commit)).await { return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(); }
    emit_activity(&state, "tag.created", format!("Tag creado: {}", name), serde_json::json!({"name":name, "target":commit, "message": body.message}));
    Json(TagItem { name: name.to_string(), target: Some(commit), message: body.message, created_at: Some(chrono::Utc::now().to_rfc3339()) }).into_response()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct ReleaseItem { id: String, name: String, tag: String, body: Option<String>, draft: bool, prerelease: bool, created_at: String, author: Option<String> }

fn releases_path(repo_path: &Path) -> std::path::PathBuf { repo_path.join(".chita").join("releases.json") }

async fn releases_list(State(state): State<DashboardState>) -> Response {
    let p = releases_path(state.repo.path());
    let mut items: Vec<ReleaseItem> = if p.exists() {
        serde_json::from_str(&tokio::fs::read_to_string(&p).await.unwrap_or_default()).unwrap_or_default()
    } else { vec![] };
    items.sort_by(|a,b| b.created_at.cmp(&a.created_at));
    Json(items).into_response()
}

#[derive(Debug, Deserialize)]
struct CreateReleaseBody { name: String, tag: String, body: Option<String>, draft: Option<bool>, prerelease: Option<bool> }

fn ensure_role_allowed(state: &DashboardState, action: &str) -> std::result::Result<crate::handlers::policy::Policy, (StatusCode, String)> {
    let policy = crate::handlers::policy::load_policy(state.repo.path());
    let role = crate::handlers::policy::role_for(&policy, &state.auth.identity_name);
    let ok = match action {
        "policy.manage" => crate::handlers::policy::can_manage_policy(role.as_ref()),
        "release.create" | "release.publish" => crate::handlers::policy::can_publish_release(role.as_ref()) || policy.director.is_empty(),
        "release.sign" | "artifact.sign" => crate::handlers::policy::can_sign_release(role.as_ref()) || policy.director.is_empty(),
        _ => false,
    };
    if ok { Ok(policy) } else { Err((StatusCode::FORBIDDEN, format!("No autorizado: rol insuficiente para {action}"))) }
}

async fn releases_create(State(state): State<DashboardState>, Json(body): Json<CreateReleaseBody>) -> Response {
    if let Err((code,msg)) = ensure_role_allowed(&state, "release.create") { return (code, msg).into_response(); }
    let name = body.name.trim().to_string();
    let tag = body.tag.trim().to_string();
    if name.is_empty() || tag.is_empty() { return (StatusCode::BAD_REQUEST, "Nombre y tag son obligatorios").into_response(); }
    let p = releases_path(state.repo.path());
    let mut items: Vec<ReleaseItem> = if p.exists() { serde_json::from_str(&tokio::fs::read_to_string(&p).await.unwrap_or_default()).unwrap_or_default() } else { vec![] };
    let item = ReleaseItem { id: uuid::Uuid::new_v4().to_string(), name: name.clone(), tag: tag.clone(), body: body.body, draft: body.draft.unwrap_or(false), prerelease: body.prerelease.unwrap_or(false), created_at: chrono::Utc::now().to_rfc3339(), author: Some(state.auth.identity_name.clone()) };
    items.push(item.clone());
    if let Some(parent) = p.parent() { let _ = tokio::fs::create_dir_all(parent).await; }
    if let Err(e) = tokio::fs::write(&p, serde_json::to_string_pretty(&items).unwrap_or("[]".to_string())).await { return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(); }
    emit_activity(&state, "release.created", format!("Release creado: {} ({})", name, tag), serde_json::json!({"id":item.id,"name":name,"tag":tag}));
    Json(item).into_response()
}

#[derive(Debug, Serialize)]
struct ArtifactItem { name: String, path: String, size: Option<u64>, created_at: Option<String>, run_id: Option<String>, workflow: Option<String> }

async fn artifacts_list(State(state): State<DashboardState>) -> Response {
    let root = state.repo.path().join(".chita").join("artifacts");
    let mut out = Vec::new();
    fn walk(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<ArtifactItem>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, base, out); }
                else if p.is_file() {
                    let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    let meta = std::fs::metadata(&p).ok();
                    let size = meta.as_ref().map(|m| m.len());
                    let created_at = meta.and_then(|m| m.modified().ok()).map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
                    let parts: Vec<&str> = rel.split('/').collect();
                    let workflow = parts.get(0).map(|s| s.to_string());
                    let run_id = parts.get(1).map(|s| s.to_string());
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| rel.clone());
                    out.push(ArtifactItem { name, path: rel, size, created_at, run_id, workflow });
                }
            }
        }
    }
    if root.exists() { walk(&root, &root, &mut out); }
    out.sort_by(|a,b| b.created_at.cmp(&a.created_at));
    Json(out).into_response()
}


#[derive(Debug, Serialize, Deserialize, Clone)]
struct ReleaseSignature { signer: String, pubkey: String, signature: String, manifest_sha256: String, signed_at: String }

#[derive(Debug, Deserialize)]
struct SignReleaseBody { id: String }

#[derive(Debug, Deserialize)]
struct VerifyReleaseBody { id: String }


#[derive(Debug, Serialize)]
struct IdentityOption {
    name: String,
    public_key_hex: Option<String>,
    fingerprint: Option<String>,
    is_current: bool,
}


#[derive(Debug, Deserialize)]
struct MarketplaceInstallBody { id: String }

#[derive(Debug, Deserialize)]
struct MarketplaceReviewBody { target: Option<String> }


#[derive(Debug, Deserialize)]
struct RukitoConfigBody {
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    enabled: Option<bool>,
}

async fn marketplace_rukito_config_get(State(state): State<DashboardState>) -> Response {
    let cfg = crate::handlers::addons::load_rukito_config(state.repo.path());
    Json(crate::handlers::addons::to_public(&cfg)).into_response()
}

async fn marketplace_rukito_config_set(State(state): State<DashboardState>, Json(body): Json<RukitoConfigBody>) -> Response {
    let mut cfg = crate::handlers::addons::load_rukito_config(state.repo.path());
    if let Some(v) = body.provider { cfg.provider = v; }
    if let Some(v) = body.base_url { cfg.base_url = v; }
    if let Some(v) = body.model { cfg.model = v; }
    if let Some(v) = body.api_key {
        // allow empty string to keep existing? no: empty means clear; special "***" means unchanged
        if v != "***KEEP***" { cfg.api_key = v; }
    }
    if let Some(v) = body.enabled { cfg.enabled = v; }
    match crate::handlers::addons::save_rukito_config(state.repo.path(), &cfg) {
        Ok(()) => {
            emit_activity(&state, "addon.config.updated", "Configuración de Rukito Review actualizada".to_string(), serde_json::json!({"addon_id":"rukito-review","provider":cfg.provider,"model":cfg.model,"enabled":cfg.enabled}));
            Json(crate::handlers::addons::to_public(&cfg)).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
async fn marketplace_catalog() -> Response {
    Json(crate::handlers::addons::catalog()).into_response()
}

async fn marketplace_installed(State(state): State<DashboardState>) -> Response {
    Json(crate::handlers::addons::load_installed(state.repo.path())).into_response()
}

async fn marketplace_install(State(state): State<DashboardState>, Json(body): Json<MarketplaceInstallBody>) -> Response {
    let exists = crate::handlers::addons::catalog().iter().any(|a| a.id == body.id);
    if !exists { return (StatusCode::NOT_FOUND, "Addon no encontrado").into_response(); }
    match crate::handlers::addons::install_addon(state.repo.path(), &body.id) {
        Ok(st) => {
            emit_activity(&state, "addon.installed", format!("Addon instalado: {}", body.id), serde_json::json!({"addon_id": body.id}));
            Json(serde_json::json!({"ok":true, "installed": st.installed})).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn marketplace_uninstall(State(state): State<DashboardState>, Json(body): Json<MarketplaceInstallBody>) -> Response {
    match crate::handlers::addons::uninstall_addon(state.repo.path(), &body.id) {
        Ok(st) => {
            emit_activity(&state, "addon.uninstalled", format!("Addon desinstalado: {}", body.id), serde_json::json!({"addon_id": body.id}));
            Json(serde_json::json!({"ok":true, "installed": st.installed})).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn marketplace_review(State(state): State<DashboardState>, Json(body): Json<MarketplaceReviewBody>) -> Response {
    let installed = crate::handlers::addons::load_installed(state.repo.path());
    if !installed.installed.iter().any(|x| x == "rukito-review") {
        return (StatusCode::CONFLICT, "Rukito Review no está instalado en este repo").into_response();
    }
    let target = body.target.unwrap_or_else(|| "working_tree".to_string());
    match crate::handlers::addons::run_review(&state.repo, &target).await {
        Ok(run) => {
            emit_activity(&state, "addon.review.completed", format!("Rukito Review completado: {} hallazgos", run.findings.len()), serde_json::json!({"addon_id":"rukito-review","target": run.target, "findings": run.findings.len()}));
            Json(run).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
#[derive(Debug, Deserialize)]
struct IdentitiesQuery {
    light: Option<bool>,
}

async fn identities_list(State(state): State<DashboardState>, Query(q): Query<IdentitiesQuery>) -> Response {
    let mut out: Vec<IdentityOption> = Vec::new();
    let current = state.auth.identity_name.clone();
    let light = q.light.unwrap_or(false);

    // local keystore identities (best effort; decrypt with env passphrase when available)
    let ks_path = chita_identity::default_keystore_path().ok();
    if let Some(path) = ks_path {
        let ks = chita_identity::FsKeystore::new(path);
        if let Ok(names) = ks.list().await {
            let pass = if light { None } else { std::env::var("CHITA_KEYSTORE_PASS").ok() };
            for name in names {
                let mut public_key_hex = None;
                let mut fingerprint = None;
                if let Some(pass) = pass.as_ref() {
                    if let Ok(key) = ks.load(&name, pass).await {
                        let hex = key.public_key().to_bytes().iter().map(|b| format!("{:02x}", b)).collect::<String>();
                        fingerprint = Some(hex.chars().take(12).collect::<String>());
                        public_key_hex = Some(hex);
                    }
                }
                out.push(IdentityOption { is_current: name == current, name, public_key_hex, fingerprint });
            }
        }
    }

    // ensure current identity is present
    if !out.iter().any(|i| i.name == current) {
        out.push(IdentityOption { name: current.clone(), public_key_hex: None, fingerprint: None, is_current: true });
    }


    // stable sort: current first, then name
    out.sort_by(|a,b| b.is_current.cmp(&a.is_current).then(a.name.cmp(&b.name)));
    Json(out).into_response()
}
async fn policy_get(State(state): State<DashboardState>) -> Response {
    let mut policy = crate::handlers::policy::load_policy(state.repo.path());
    if policy.director.is_empty() { policy.director = state.auth.identity_name.clone(); let _ = crate::handlers::policy::save_policy(state.repo.path(), &policy); }
    Json(policy).into_response()
}

async fn policy_set(State(state): State<DashboardState>, Json(mut body): Json<crate::handlers::policy::Policy>) -> Response {
    let mut current = crate::handlers::policy::load_policy(state.repo.path());
    if current.director.is_empty() { current.director = state.auth.identity_name.clone(); }
    let role = crate::handlers::policy::role_for(&current, &state.auth.identity_name);
    if !crate::handlers::policy::can_manage_policy(role.as_ref()) {
        return (StatusCode::FORBIDDEN, "Solo el Director puede modificar la política").into_response();
    }
    if body.director.trim().is_empty() { body.director = current.director.clone(); }
    body.updated_at = chrono::Utc::now().to_rfc3339();
    if let Err(e) = crate::handlers::policy::save_policy(state.repo.path(), &body) { return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(); }
    emit_activity(&state, "policy.roles.updated", "Política de roles actualizada".to_string(), serde_json::json!({"director": body.director}));
    Json(body).into_response()
}

fn release_manifest_bytes(item: &ReleaseItem) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "id": item.id, "name": item.name, "tag": item.tag, "body": item.body,
        "draft": item.draft, "prerelease": item.prerelease, "created_at": item.created_at, "author": item.author
    })).unwrap_or_default()
}

async fn releases_sign(State(state): State<DashboardState>, Json(body): Json<SignReleaseBody>) -> Response {
    if let Err((code,msg)) = ensure_role_allowed(&state, "release.sign") { return (code, msg).into_response(); }
    let p = releases_path(state.repo.path());
    let mut items: Vec<ReleaseItem> = if p.exists() { serde_json::from_str(&tokio::fs::read_to_string(&p).await.unwrap_or_default()).unwrap_or_default() } else { vec![] };
    let Some(item) = items.iter().find(|r| r.id == body.id).cloned() else { return (StatusCode::NOT_FOUND, "Release no encontrado").into_response(); };
    let manifest = release_manifest_bytes(&item);
    let sha = crate::handlers::policy::sha256_hex(&manifest);
    match crate::handlers::policy::sign_bytes(&state.auth.identity_name, &manifest).await {
        Ok((signature, pubkey)) => {
            let sig = ReleaseSignature { signer: state.auth.identity_name.clone(), pubkey, signature, manifest_sha256: sha, signed_at: chrono::Utc::now().to_rfc3339() };
            let sig_path = state.repo.path().join(".chita").join("releases").join(format!("{}.sig.json", item.id));
            if let Some(parent) = sig_path.parent() { let _ = tokio::fs::create_dir_all(parent).await; }
            let _ = tokio::fs::write(&sig_path, serde_json::to_string_pretty(&sig).unwrap_or_default()).await;
            emit_activity(&state, "release.signed", format!("Release firmado: {}", item.name), serde_json::json!({"id":item.id,"signer":sig.signer}));
            Json(serde_json::json!({"ok":true,"signature":sig})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, format!("No se pudo firmar: {e}")).into_response(),
    }
}

async fn releases_verify(State(state): State<DashboardState>, Json(body): Json<VerifyReleaseBody>) -> Response {
    let p = releases_path(state.repo.path());
    let items: Vec<ReleaseItem> = if p.exists() { serde_json::from_str(&tokio::fs::read_to_string(&p).await.unwrap_or_default()).unwrap_or_default() } else { vec![] };
    let Some(item) = items.iter().find(|r| r.id == body.id).cloned() else { return (StatusCode::NOT_FOUND, "Release no encontrado").into_response(); };
    let sig_path = state.repo.path().join(".chita").join("releases").join(format!("{}.sig.json", item.id));
    let Ok(sig_raw) = tokio::fs::read_to_string(&sig_path).await else { return Json(serde_json::json!({"ok":false,"status":"unsigned"})).into_response(); };
    let Ok(sig) = serde_json::from_str::<ReleaseSignature>(&sig_raw) else { return Json(serde_json::json!({"ok":false,"status":"invalid_signature_file"})).into_response(); };
    let manifest = release_manifest_bytes(&item);
    let sha = crate::handlers::policy::sha256_hex(&manifest);
    if sha != sig.manifest_sha256 { return Json(serde_json::json!({"ok":false,"status":"hash_mismatch","expected":sig.manifest_sha256,"actual":sha})).into_response(); }
    let valid = crate::handlers::policy::verify_bytes(&sig.pubkey, &manifest, &sig.signature).unwrap_or(false);
    let policy = crate::handlers::policy::load_policy(state.repo.path());
    let role = crate::handlers::policy::role_for(&policy, &sig.signer);
    let authorized = crate::handlers::policy::can_sign_release(role.as_ref());
    Json(serde_json::json!({"ok": valid && authorized, "status": if !valid {"invalid_signature"} else if !authorized {"signer_not_authorized"} else {"verified"}, "signer": sig.signer, "pubkey": sig.pubkey, "signed_at": sig.signed_at })).into_response()
}


#[derive(Debug, Deserialize)]
struct PublishReleaseBody { id: String }

async fn releases_publish(State(state): State<DashboardState>, Json(body): Json<PublishReleaseBody>) -> Response {
    if let Err((code,msg)) = ensure_role_allowed(&state, "release.publish") { return (code, msg).into_response(); }
    let p = releases_path(state.repo.path());
    let mut items: Vec<ReleaseItem> = if p.exists() { serde_json::from_str(&tokio::fs::read_to_string(&p).await.unwrap_or_default()).unwrap_or_default() } else { vec![] };
    let Some(idx) = items.iter().position(|r| r.id == body.id) else { return (StatusCode::NOT_FOUND, "Release no encontrado").into_response(); };
    // require signature
    let sig_path = state.repo.path().join(".chita").join("releases").join(format!("{}.sig.json", items[idx].id));
    if !sig_path.exists() { return (StatusCode::CONFLICT, "No se puede publicar: el release no está firmado").into_response(); }
    // verify signature before publish
    let sig_raw = tokio::fs::read_to_string(&sig_path).await.unwrap_or_default();
    let Ok(sig) = serde_json::from_str::<ReleaseSignature>(&sig_raw) else { return (StatusCode::CONFLICT, "Firma inválida").into_response(); };
    let manifest = release_manifest_bytes(&items[idx]);
    let sha = crate::handlers::policy::sha256_hex(&manifest);
    let valid = sha == sig.manifest_sha256 && crate::handlers::policy::verify_bytes(&sig.pubkey, &manifest, &sig.signature).unwrap_or(false);
    if !valid { return (StatusCode::CONFLICT, "No se puede publicar: firma inválida o manifiesto alterado").into_response(); }
    let policy = crate::handlers::policy::load_policy(state.repo.path());
    let role = crate::handlers::policy::role_for(&policy, &sig.signer);
    if !crate::handlers::policy::can_sign_release(role.as_ref()) { return (StatusCode::FORBIDDEN, "No se puede publicar: firmante no autorizado por política").into_response(); }
    items[idx].draft = false;
    let _ = tokio::fs::write(&p, serde_json::to_string_pretty(&items).unwrap_or("[]".to_string())).await;
    emit_activity(&state, "release.published", format!("Release publicado: {}", items[idx].name), serde_json::json!({"id":items[idx].id,"tag":items[idx].tag}));
    Json(items[idx].clone()).into_response()
}
