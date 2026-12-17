use crate::error::{CliError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub id: String,
    pub ts: String,
    pub repo: String,
    #[serde(default)]
    pub actor: Option<String>,
    pub kind: String,
    pub summary: String,
    #[serde(default)]
    pub meta: serde_json::Value,
}

fn events_path(repo_path: &Path) -> PathBuf {
    repo_path.join(".chita").join("events.jsonl")
}

pub fn append_event(repo_path: &Path, mut event: ActivityEvent) -> Result<ActivityEvent> {
    let path = events_path(repo_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(CliError::Io)?;
    }
    if event.id.trim().is_empty() {
        event.id = uuid::Uuid::new_v4().simple().to_string();
    }
    if event.ts.trim().is_empty() {
        event.ts = chrono::Utc::now().to_rfc3339();
    }
    if event.repo.trim().is_empty() {
        event.repo = repo_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("repo")
            .to_string();
    }
    let line = serde_json::to_string(&event)
        .map_err(|e| CliError::Generic { message: e.to_string() })?;
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(CliError::Io)?;
    writeln!(f, "{}", line).map_err(CliError::Io)?;
    Ok(event)
}

pub fn list_events(repo_path: &Path, limit: usize) -> Result<Vec<ActivityEvent>> {
    let path = events_path(repo_path);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(&path).map_err(CliError::Io)?;
    let mut out: Vec<ActivityEvent> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<ActivityEvent>(l).ok())
        .collect();
    out.sort_by(|a, b| b.ts.cmp(&a.ts));
    if out.len() > limit {
        out.truncate(limit);
    }
    Ok(out)
}

pub fn make_event(
    repo_path: &Path,
    actor: Option<String>,
    kind: impl Into<String>,
    summary: impl Into<String>,
    meta: serde_json::Value,
) -> ActivityEvent {
    ActivityEvent {
        id: uuid::Uuid::new_v4().simple().to_string(),
        ts: chrono::Utc::now().to_rfc3339(),
        repo: repo_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("repo")
            .to_string(),
        actor,
        kind: kind.into(),
        summary: summary.into(),
        meta,
    }
}
