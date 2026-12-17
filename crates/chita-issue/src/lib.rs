//! chita-issue - Issue model and persistence.
//!
//! Minimal issue domain for local-first forge metadata. Issues are persisted as
//! JSON documents under `<repository>/.chita/issues/<id>.json`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Lifecycle status of an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueStatus {
    Open,
    Closed,
}

impl Default for IssueStatus {
    fn default() -> Self {
        Self::Open
    }
}

/// A comment recorded on an issue timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub created_at: String,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// A stored issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    pub status: IssueStatus,
    pub author: String,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub comments: Vec<IssueComment>,
}

/// Input required to open a new issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewIssue {
    pub title: String,
    pub body: String,
    pub author: String,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
}

/// Errors returned by the issue store.
#[derive(Debug, thiserror::Error)]
pub enum IssueError {
    #[error("Issue title cannot be empty")]
    EmptyTitle,
    #[error("Issue '{0}' was not found")]
    NotFound(String),
    #[error("Invalid issue id '{0}'")]
    InvalidId(String),
    #[error("Issue '{0}' is not open")]
    NotOpen(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, IssueError>;

/// File-backed issue store rooted at a repository path.
#[derive(Debug, Clone)]
pub struct IssueStore {
    directory: PathBuf,
}

impl IssueStore {
    pub fn from_repo(repo_path: impl AsRef<Path>) -> Self {
        Self {
            directory: repo_path
                .as_ref()
                .join(".chita")
                .join("issues"),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn create(&self, request: NewIssue) -> Result<Issue> {
        if request.title.trim().is_empty() {
            return Err(IssueError::EmptyTitle);
        }
        std::fs::create_dir_all(&self.directory)?;
        let timestamp = chrono::Utc::now().to_rfc3339();
        let mut labels = normalize_labels(request.labels);
        labels.sort();
        labels.dedup();
        let issue = Issue {
            id: uuid::Uuid::new_v4().simple().to_string(),
            title: request.title.trim().to_string(),
            body: request.body,
            status: IssueStatus::Open,
            author: request.author.trim().to_string(),
            assignee: normalize_optional(request.assignee),
            labels,
            created_at: timestamp.clone(),
            updated_at: timestamp,
            comments: Vec::new(),
        };
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn list(&self) -> Result<Vec<Issue>> {
        if !self.directory.exists() {
            return Ok(Vec::new());
        }
        let mut issues = Vec::new();
        for entry in std::fs::read_dir(&self.directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let data = std::fs::read_to_string(path)?;
            issues.push(serde_json::from_str::<Issue>(&data)?);
        }
        issues.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(issues)
    }

    pub fn get(&self, id: &str) -> Result<Issue> {
        let path = self.path_for(id)?;
        if !path.exists() {
            return Err(IssueError::NotFound(id.to_string()));
        }
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }

    pub fn add_comment(&self, id: &str, author: &str, body: &str) -> Result<Issue> {
        let mut issue = self.get(id)?;
        if issue.status != IssueStatus::Open {
            return Err(IssueError::NotOpen(id.to_string()));
        }
        let body = body.trim();
        if body.is_empty() {
            return Ok(issue);
        }
        let timestamp = chrono::Utc::now().to_rfc3339();
        issue.comments.push(IssueComment {
            id: uuid::Uuid::new_v4().simple().to_string(),
            author: author.trim().to_string(),
            body: body.to_string(),
            created_at: timestamp.clone(),
            updated_at: None,
        });
        issue.updated_at = timestamp;
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn update_comment(&self, id: &str, comment_id: &str, body: &str) -> Result<Issue> {
        let mut issue = self.get(id)?;
        let body = body.trim();
        if body.is_empty() {
            return Err(IssueError::EmptyTitle); // reuse simple validation
        }
        let comment = issue.comments.iter_mut().find(|c| c.id == comment_id)
            .ok_or_else(|| IssueError::NotFound(format!("comment {comment_id}")))?;
        comment.body = body.to_string();
        comment.updated_at = Some(chrono::Utc::now().to_rfc3339());
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn delete_comment(&self, id: &str, comment_id: &str) -> Result<Issue> {
        let mut issue = self.get(id)?;
        let before = issue.comments.len();
        issue.comments.retain(|c| c.id != comment_id);
        if issue.comments.len() == before {
            return Err(IssueError::NotFound(format!("comment {comment_id}")));
        }
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn close(&self, id: &str) -> Result<Issue> {
        let mut issue = self.get(id)?;
        if issue.status == IssueStatus::Closed {
            return Ok(issue);
        }
        issue.status = IssueStatus::Closed;
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn reopen(&self, id: &str) -> Result<Issue> {
        let mut issue = self.get(id)?;
        if issue.status == IssueStatus::Open {
            return Ok(issue);
        }
        issue.status = IssueStatus::Open;
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn set_assignee(&self, id: &str, assignee: Option<String>) -> Result<Issue> {
        let mut issue = self.get(id)?;
        issue.assignee = normalize_optional(assignee);
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn set_labels(&self, id: &str, labels: Vec<String>) -> Result<Issue> {
        let mut issue = self.get(id)?;
        let mut labels = normalize_labels(labels);
        labels.sort();
        labels.dedup();
        issue.labels = labels;
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    pub fn update(&self, id: &str, title: Option<String>, body: Option<String>) -> Result<Issue> {
        let mut issue = self.get(id)?;
        if let Some(title) = title {
            let title = title.trim().to_string();
            if title.is_empty() {
                return Err(IssueError::EmptyTitle);
            }
            issue.title = title;
        }
        if let Some(body) = body {
            issue.body = body;
        }
        issue.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&issue)?;
        Ok(issue)
    }

    fn write(&self, issue: &Issue) -> Result<()> {
        let data = serde_json::to_string_pretty(issue)?;
        std::fs::write(self.path_for(&issue.id)?, data)?;
        Ok(())
    }

    /// Merge an incoming issue JSON into local store (conflict-safe, deterministic).
    pub fn merge_json(&self, incoming_json: &str) -> Result<Issue> {
        let incoming: Issue = serde_json::from_str(incoming_json)?;
        std::fs::create_dir_all(&self.directory)?;
        let path = self.path_for(&incoming.id)?;
        if !path.exists() {
            std::fs::write(&path, serde_json::to_string_pretty(&incoming)?)?;
            return Ok(incoming);
        }
        let local_data = std::fs::read_to_string(&path)?;
        let local: Issue = serde_json::from_str(&local_data)?;
        let merged = merge_issues(local, incoming);
        std::fs::write(&path, serde_json::to_string_pretty(&merged)?)?;
        Ok(merged)
    }

    fn path_for(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(IssueError::InvalidId(id.to_string()));
        }
        Ok(self.directory.join(format!("{id}.json")))
    }
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    })
}

fn normalize_labels(labels: Vec<String>) -> Vec<String> {
    labels
        .into_iter()
        .filter_map(|l| {
            let t = l.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        })
        .collect()
}

/// Deterministically merge two issue snapshots (same id).
pub fn merge_issues(local: Issue, remote: Issue) -> Issue {
    let mut merged = local.clone();

    // comments: union by id
    let mut comments = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for c in local.comments.iter().cloned().chain(remote.comments.iter().cloned()) {
        if seen.insert(c.id.clone()) {
            comments.push(c);
        }
    }
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    // labels: union
    let mut labels: Vec<String> = local.labels.iter().cloned().chain(remote.labels.iter().cloned()).collect();
    labels.sort();
    labels.dedup();

    // status: closed wins
    let status = match (local.status, remote.status) {
        (IssueStatus::Closed, _) | (_, IssueStatus::Closed) => IssueStatus::Closed,
        _ => IssueStatus::Open,
    };

    let remote_newer = remote.updated_at >= local.updated_at;
    merged.title = if remote_newer { remote.title.clone() } else { local.title.clone() };
    merged.body = if remote_newer { remote.body.clone() } else { local.body.clone() };
    merged.assignee = if remote_newer {
        remote.assignee.clone().or(local.assignee.clone())
    } else {
        local.assignee.clone().or(remote.assignee.clone())
    };
    merged.status = status;
    merged.updated_at = if local.updated_at >= remote.updated_at { local.updated_at.clone() } else { remote.updated_at.clone() };
    merged.comments = comments;
    merged.labels = labels;
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample() -> NewIssue {
        NewIssue {
            title: "Bug".to_string(),
            body: "desc".to_string(),
            author: "tester".to_string(),
            assignee: None,
            labels: vec!["bug".to_string()],
        }
    }

    #[test]
    fn create_then_list_roundtrip() {
        let temp = TempDir::new().unwrap();
        let store = IssueStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);
    }

    #[test]
    fn merge_unions_comments_labels_and_closed_wins() {
        let local = Issue {
            id: "abc123".into(), title: "t".into(), body: "b".into(),
            status: IssueStatus::Open, author: "a".into(), assignee: None,
            labels: vec!["bug".into()], created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T01:00:00Z".into(),
            comments: vec![IssueComment { id: "c1".into(), author: "a".into(), body: "hi".into(), created_at: "2026-01-01T01:00:00Z".into() }],
        };
        let mut remote = local.clone();
        remote.updated_at = "2026-01-01T02:00:00Z".into();
        remote.comments.push(IssueComment { id: "c2".into(), author: "b".into(), body: "yo".into(), created_at: "2026-01-01T02:00:00Z".into() });
        remote.labels.push("ui".into());
        remote.status = IssueStatus::Closed;
        remote.assignee = Some("bob".into());

        let merged = merge_issues(local, remote);
        assert_eq!(merged.comments.len(), 2);
        assert_eq!(merged.labels, vec!["bug".to_string(), "ui".to_string()]);
        assert_eq!(merged.status, IssueStatus::Closed);
        assert_eq!(merged.assignee.as_deref(), Some("bob"));
    }
}
