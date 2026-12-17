use crate::cli::{OutputFormat, WorkspaceCommand};
use crate::error::{CliError, Result};
use crate::output::format_output;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRepo {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub archived: bool,
    pub added_at: String,
    #[serde(default)]
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceRegistry {
    #[serde(default)]
    pub repos: Vec<WorkspaceRepo>,
}

fn workspace_file() -> Result<PathBuf> {
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .map_err(|_| CliError::Generic { message: "could not resolve home directory".to_string() })?;
    Ok(base.join(".chita").join("workspace.json"))
}

pub fn load_workspace() -> Result<WorkspaceRegistry> {
    let path = workspace_file()?;
    if !path.exists() { return Ok(WorkspaceRegistry::default()); }
    let content = std::fs::read_to_string(&path).map_err(CliError::Io)?;
    let reg = serde_json::from_str(&content).map_err(|e| CliError::Generic { message: format!("invalid workspace registry: {e}") })?;
    Ok(reg)
}

pub fn save_workspace(reg: &WorkspaceRegistry) -> Result<()> {
    let path = workspace_file()?;
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
    let json = serde_json::to_string_pretty(reg).map_err(|e| CliError::Generic { message: e.to_string() })?;
    std::fs::write(path, json).map_err(CliError::Io)?;
    Ok(())
}

fn normalize_path(p: &str) -> Result<String> {
    let pb = PathBuf::from(p);
    let abs = if pb.is_absolute() { pb } else { std::env::current_dir().map_err(|e| CliError::Generic { message: e.to_string() })?.join(pb) };
    Ok(abs.to_string_lossy().to_string())
}

pub fn add_repo(path: &str, name: Option<String>) -> Result<WorkspaceRepo> {
    let mut reg = load_workspace()?;
    let norm = normalize_path(path)?;
    let p = PathBuf::from(&norm);
    if !p.join(".chita").exists() {
        return Err(CliError::Generic { message: format!("not a chita repo: {norm}") });
    }
    if reg.repos.iter().any(|r| r.path.eq_ignore_ascii_case(&norm)) {
        return Err(CliError::Generic { message: "repo already registered".to_string() });
    }
    let repo_name = name.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        p.file_name().and_then(|s| s.to_str()).unwrap_or("repo").to_string()
    });
    let rec = WorkspaceRepo {
        name: repo_name,
        path: norm,
        archived: false,
        added_at: chrono::Utc::now().to_rfc3339(),
        last_opened_at: None,
    };
    reg.repos.push(rec.clone());
    save_workspace(&reg)?;
    Ok(rec)
}

pub fn list_repos() -> Result<Vec<WorkspaceRepo>> {
    let mut reg = load_workspace()?;
    reg.repos.sort_by(|a,b| a.archived.cmp(&b.archived).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(reg.repos)
}

pub fn archive_repo(path: &str, archived: bool) -> Result<WorkspaceRepo> {
    let mut reg = load_workspace()?;
    let norm = normalize_path(path)?;
    let rec = reg.repos.iter_mut().find(|r| r.path.eq_ignore_ascii_case(&norm))
        .ok_or_else(|| CliError::Generic { message: "repo not found in workspace".to_string() })?;
    rec.archived = archived;
    let out = rec.clone();
    save_workspace(&reg)?;
    Ok(out)
}

pub fn remove_repo(path: &str) -> Result<()> {
    let mut reg = load_workspace()?;
    let norm = normalize_path(path)?;
    let before = reg.repos.len();
    reg.repos.retain(|r| !r.path.eq_ignore_ascii_case(&norm));
    if reg.repos.len() == before {
        return Err(CliError::Generic { message: "repo not found in workspace".to_string() });
    }
    save_workspace(&reg)
}

pub fn cmd_workspace(command: WorkspaceCommand, format: OutputFormat) -> Result<String> {
    match command {
        WorkspaceCommand::List => format_output(&list_repos()?, format),
        WorkspaceCommand::Add { path, name } => format_output(&add_repo(&path, name)?, format),
        WorkspaceCommand::Remove { path } => { remove_repo(&path)?; format_output(&serde_json::json!({"removed": path}), format) }
        WorkspaceCommand::Archive { path } => format_output(&archive_repo(&path, true)?, format),
        WorkspaceCommand::Unarchive { path } => format_output(&archive_repo(&path, false)?, format),
    }
}
