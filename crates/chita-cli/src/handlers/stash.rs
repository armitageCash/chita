//! stash command handler (MVP)

use crate::cli::{OutputFormat, StashCommand};
use crate::error::{CliError, Result};
use crate::output::format_output;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StashEntry {
    id: String,
    message: String,
    created_at: String,
    head: Option<String>,
    files: Vec<StashFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StashFile {
    path: String,
    kind: String, // unstaged|untracked|staged
    content_hex: Option<String>,
    deleted: bool,
}

fn stash_dir(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("stash") }
fn now_id() -> String { chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string() }
fn hex_encode(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02x}", b)).collect() }
fn hex_decode(s: &str) -> std::result::Result<Vec<u8>, String> {
    if s.len() % 2 != 0 { return Err("hex invalido".to_string()); }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i+2], 16).map_err(|e| e.to_string())).collect()
}

fn load_stashes(repo_path: &Path) -> Result<Vec<StashEntry>> {
    let dir = stash_dir(repo_path);
    if !dir.exists() { return Ok(Vec::new()); }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).map_err(CliError::Io)? {
        let e = e.map_err(CliError::Io)?;
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if let Ok(v) = serde_json::from_str::<StashEntry>(&s) { out.push(v); }
            }
        }
    }
    out.sort_by(|a,b| b.id.cmp(&a.id));
    Ok(out)
}
fn save_stash(repo_path: &Path, entry: &StashEntry) -> Result<()> {
    let dir = stash_dir(repo_path);
    std::fs::create_dir_all(&dir).map_err(CliError::Io)?;
    let p = dir.join(format!("{}.json", entry.id));
    let json = serde_json::to_string_pretty(entry).map_err(|e| CliError::Generic{message:e.to_string()})?;
    std::fs::write(p, json).map_err(CliError::Io)
}
fn remove_stash(repo_path: &Path, id: &str) -> Result<()> {
    let p = stash_dir(repo_path).join(format!("{}.json", id));
    if p.exists() { std::fs::remove_file(p).map_err(CliError::Io)?; }
    Ok(())
}

pub async fn cmd_stash_async(command: StashCommand, repo_path: &Path, format: OutputFormat) -> Result<String> {
    match command {
        StashCommand::List => cmd_list(repo_path, format),
        StashCommand::Show { index } => cmd_show(repo_path, index, format),
        StashCommand::Drop { index } => cmd_drop(repo_path, index, format),
        StashCommand::Apply { index } => cmd_apply(repo_path, index, false, format).await,
        StashCommand::Pop { index } => cmd_apply(repo_path, index, true, format).await,
        StashCommand::Push { message, include_untracked } => cmd_push(repo_path, message, include_untracked, format).await,
    }
}

fn cmd_list(repo_path: &Path, format: OutputFormat) -> Result<String> {
    let stashes = load_stashes(repo_path)?;
    #[derive(Serialize)] struct Out { stashes: Vec<StashEntry> }
    format_output(&Out { stashes }, format)
}
fn cmd_show(repo_path: &Path, index: usize, format: OutputFormat) -> Result<String> {
    let stashes = load_stashes(repo_path)?;
    let entry = stashes.get(index).ok_or_else(|| CliError::Generic{message: format!("stash@{{{}}} no existe", index)})?;
    format_output(entry, format)
}
fn cmd_drop(repo_path: &Path, index: usize, format: OutputFormat) -> Result<String> {
    let stashes = load_stashes(repo_path)?;
    let entry = stashes.get(index).ok_or_else(|| CliError::Generic{message: format!("stash@{{{}}} no existe", index)})?;
    remove_stash(repo_path, &entry.id)?;
    #[derive(Serialize)] struct Out { message: String, id: String }
    format_output(&Out { message: format!("Dropped stash@{{{}}}", index), id: entry.id.clone() }, format)
}

async fn cmd_push(repo_path: &Path, message: Option<String>, include_untracked: bool, format: OutputFormat) -> Result<String> {
    let repo = chita_repository::Repository::open(repo_path).await?;
    let index = repo.index();
    let mut scanner = chita_repository::status::FsWorktreeScanner::new(repo_path, index.clone());
    scanner.scan().await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    let status = chita_repository::status::compute_status(index.clone(), &mut scanner).await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    let head = repo.head_commit().await.map_err(|e| CliError::Generic{message:e.to_string()})?.map(|c| c.to_hex());

    let mut files: Vec<StashFile> = Vec::new();

    for c in &status.unstaged {
        let (path, deleted) = match c {
            chita_storage::index::WorktreeChange::Modified { path, .. } => (path.clone(), false),
            chita_storage::index::WorktreeChange::Deleted { path, .. } => (path.clone(), true),
            chita_storage::index::WorktreeChange::TypeChange { path, .. } => (path.clone(), false),
        };
        let full = repo_path.join(&path);
        let content_hex = if !deleted && full.exists() { Some(hex_encode(&std::fs::read(&full).map_err(CliError::Io)?)) } else { None };
        files.push(StashFile { path: path.clone(), kind: "unstaged".to_string(), content_hex, deleted });
    }

    // staged: snapshot current worktree content for staged paths
    for e in &status.staged {
        let path = e.path.clone();
        if files.iter().any(|f| f.path == path) { continue; }
        let full = repo_path.join(&path);
        let (content_hex, deleted) = if full.exists() { (Some(hex_encode(&std::fs::read(&full).map_err(CliError::Io)?)), false) } else { (None, true) };
        files.push(StashFile { path, kind: "staged".to_string(), content_hex, deleted });
    }

    if include_untracked {
        for p in &status.untracked {
            let full = repo_path.join(p);
            if full.exists() {
                files.push(StashFile { path: p.clone(), kind: "untracked".to_string(), content_hex: Some(hex_encode(&std::fs::read(&full).map_err(CliError::Io)?)), deleted: false });
            }
        }
    }

    if files.is_empty() {
        return Err(CliError::Generic{message: "No hay cambios locales para stashear (usa --include-untracked para incluir no seguidos)".to_string()});
    }

    let entry = StashEntry {
        id: now_id(),
        message: message.unwrap_or_else(|| "WIP stash".to_string()),
        created_at: chrono::Utc::now().to_rfc3339(),
        head,
        files: files.clone(),
    };
    save_stash(repo_path, &entry)?;

    // Revert tracked changes to index; remove stashed untracked.
    for f in &files {
        let full = repo_path.join(&f.path);
        match f.kind.as_str() {
            "untracked" => { if full.exists() { let _ = std::fs::remove_file(&full); } }
            _ => {
                if let Ok(Some(entry_idx)) = index.get(&f.path).await {
                    // restore blob from object store
                    if let Ok(Some(bytes)) = repo.storage().object_store().get(&entry_idx.object_id).await {
                        if let Some(parent) = full.parent() { let _ = std::fs::create_dir_all(parent); }
                        let _ = std::fs::write(&full, &bytes);
                    }
                } else if full.exists() {
                    let _ = std::fs::remove_file(&full);
                }
            }
        }
    }

    #[derive(Serialize)] struct Out { message: String, id: String, files: usize }
    format_output(&Out { message: "Cambios guardados en stash".to_string(), id: entry.id, files: entry.files.len() }, format)
}

async fn cmd_apply(repo_path: &Path, index: usize, drop: bool, format: OutputFormat) -> Result<String> {
    let stashes = load_stashes(repo_path)?;
    let entry = stashes.get(index).ok_or_else(|| CliError::Generic{message: format!("stash@{{{}}} no existe", index)})?.clone();
    for f in &entry.files {
        let full = repo_path.join(&f.path);
        if f.deleted {
            if full.exists() { std::fs::remove_file(&full).map_err(CliError::Io)?; }
        } else if let Some(hx) = &f.content_hex {
            let bytes = hex_decode(hx).map_err(|e| CliError::Generic{message:e})?;
            if let Some(parent) = full.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
            std::fs::write(&full, bytes).map_err(CliError::Io)?;
        }
    }
    if drop { remove_stash(repo_path, &entry.id)?; }
    #[derive(Serialize)] struct Out { message: String, id: String, files: usize, dropped: bool }
    format_output(&Out { message: if drop { "Stash aplicado y eliminado".to_string() } else { "Stash aplicado".to_string() }, id: entry.id, files: entry.files.len(), dropped: drop }, format)
}
