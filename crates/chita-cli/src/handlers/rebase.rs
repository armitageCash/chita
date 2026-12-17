//! rebase command handler (MVP)

use crate::cli::{OutputFormat, RebaseArgs};
use crate::error::{CliError, Result};
use crate::output::format_output;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
struct RebaseState {
    original_head: String,
    upstream: String,
    started_at: String,
}

fn state_path(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("rebase-state.json") }

fn load_state(repo_path: &Path) -> Option<RebaseState> {
    std::fs::read_to_string(state_path(repo_path)).ok().and_then(|s| serde_json::from_str(&s).ok())
}
fn save_state(repo_path: &Path, st: &RebaseState) -> Result<()> {
    let p = state_path(repo_path);
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
    std::fs::write(p, serde_json::to_string_pretty(st).map_err(|e| CliError::Generic{message:e.to_string()})?).map_err(CliError::Io)
}
fn clear_state(repo_path: &Path) {
    let p = state_path(repo_path); if p.exists() { let _ = std::fs::remove_file(p); }
}

pub async fn cmd_rebase_async(args: RebaseArgs, repo_path: &Path, format: OutputFormat) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;

    if args.abort {
        let st = load_state(repo_path).ok_or_else(|| CliError::Generic{message:"No hay rebase en curso".to_string()})?;
        repo.reset(&st.original_head, chita_repository::ResetMode::Hard).await.map_err(|e| CliError::Generic{message:e.to_string()})?;
        clear_state(repo_path);
        #[derive(Serialize)] struct Out { message: String, original_head: String }
        return format_output(&Out { message: "Rebase abortado".to_string(), original_head: st.original_head }, format);
    }

    if args.continue_rebase {
        if load_state(repo_path).is_none() {
            return Err(CliError::Generic{message:"No hay rebase en curso".to_string()});
        }
        return Err(CliError::Generic{message:"rebase --continue no disponible en MVP (no hay rebase pausado por conflictos). Usa --abort.".to_string()});
    }

    let upstream = args.upstream.ok_or_else(|| CliError::Generic{message:"Debes indicar <upstream> (o usar --abort/--continue)".to_string()})?;
    if load_state(repo_path).is_some() {
        return Err(CliError::Generic{message:"Ya hay un rebase en curso. Usa --continue o --abort".to_string()});
    }

    // ensure clean worktree
    let index = repo.index();
    let mut scanner = chita_repository::status::FsWorktreeScanner::new(repo_path, index.clone());
    scanner.scan().await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    let status = chita_repository::status::compute_status(index.clone(), &mut scanner).await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    if !status.staged.is_empty() || !status.unstaged.is_empty() || !status.untracked.is_empty() {
        return Err(CliError::Generic{message:"El working tree debe estar limpio antes de rebase (haz commit o stash)".to_string()});
    }

    let head = repo.head_commit().await.map_err(|e| CliError::Generic{message:e.to_string()})?
        .ok_or_else(|| CliError::Generic{message:"HEAD no tiene commits".to_string()})?;
    let upstream_id = repo.resolve_revision(&upstream).await.map_err(|e| CliError::Generic{message:e.to_string()})?;

    if head == upstream_id {
        #[derive(Serialize)] struct Out { message: String }
        return format_output(&Out { message: "Ya estás actualizado (HEAD == upstream)".to_string() }, format);
    }

    // ancestry checks
    let head_is_ancestor = is_ancestor(&repo, &head, &upstream_id).await?;
    if head_is_ancestor {
        // fast-forward to upstream
        repo.reset(&upstream, chita_repository::ResetMode::Hard).await.map_err(|e| CliError::Generic{message:e.to_string()})?;
        #[derive(Serialize)] struct Out { message: String, head: String, upstream: String, action: String }
        return format_output(&Out { message: "Rebase fast-forward aplicado".to_string(), head: head.to_hex(), upstream: upstream_id.to_hex(), action: "fast_forward".to_string() }, format);
    }

    let upstream_is_ancestor = is_ancestor(&repo, &upstream_id, &head).await?;
    if upstream_is_ancestor {
        #[derive(Serialize)] struct Out { message: String }
        return format_output(&Out { message: "Nada que rebasear (upstream ya es ancestro de HEAD)".to_string() }, format);
    }

    // Diverged: MVP safe refusal
    // save state for transparency? no state created because we didn't start.
    #[derive(Serialize)] struct Out { message: String, head: String, upstream: String, status: String }
    format_output(&Out {
        message: "Rebase divergente no aplicado en MVP: historial compartido/ramas divergentes requieren replay con resolución de conflictos. Usa PR merge 3-vías por ahora; el rebase completo (local-only, --continue/--abort) queda como siguiente incremento.".to_string(),
        head: head.to_hex(),
        upstream: upstream_id.to_hex(),
        status: "diverged_not_supported_mvp".to_string(),
    }, format)
}


async fn is_ancestor(repo: &chita_repository::Repository, ancestor: &chita_core::ids::CommitId, descendant: &chita_core::ids::CommitId) -> Result<bool> {
    use chita_core::traits::{Storage as _, ObjectStore as _};
    let mut visited = std::collections::HashSet::new();
    let mut queue = vec![*descendant];
    while let Some(current) = queue.pop() {
        if current == *ancestor { return Ok(true); }
        if !visited.insert(current) { continue; }
        let Some(bytes) = repo.storage().object_store().get(&chita_core::ids::ObjectId::from(current)).await.map_err(|e| CliError::Generic{message:e.to_string()})? else { continue; };
        let commit: chita_protocol::objects::Commit = chita_protocol::codecs::from_cbor(&bytes).map_err(|e| CliError::Generic{message:e.to_string()})?;
        for p in commit.parent_ids() { queue.push(*p); }
    }
    Ok(false)
}
