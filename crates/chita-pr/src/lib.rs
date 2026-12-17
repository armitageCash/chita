//! chita-pr - Pull request model and persistence.
//!
//! This crate defines the minimal pull-request domain used by the CLI and the
//! local Admin dashboard. Pull requests are persisted as JSON documents under
//! `<repository>/.chita/pull-requests/<id>.json`, which keeps the feature
//! self-contained until the full forge backend lands.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Lifecycle status of a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullRequestStatus {
    Open,
    Merged,
    Closed,
}

impl Default for PullRequestStatus {
    fn default() -> Self {
        Self::Open
    }
}

/// A comment recorded on a pull request timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub created_at: String,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// An approval recorded on a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestApproval {
    pub author: String,
    pub created_at: String,
}

/// A stored pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub id: String,
    pub title: String,
    pub description: String,
    pub source_branch: String,
    pub target_branch: String,
    pub status: PullRequestStatus,
    pub author: String,
    #[serde(default)]
    pub assignee: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub comments: Vec<PullRequestComment>,
    #[serde(default)]
    pub approvals: Vec<PullRequestApproval>,
    #[serde(default)]
    pub merged_commit: Option<String>,
    #[serde(default)]
    pub merged_by: Option<String>,
}

/// Input required to open a new pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPullRequest {
    pub title: String,
    pub description: String,
    pub source_branch: String,
    pub target_branch: String,
    pub author: String,
    pub assignee: Option<String>,
}

/// Errors produced by the pull-request domain.
#[derive(Debug, thiserror::Error)]
pub enum PrError {
    #[error("pull request title cannot be empty")]
    EmptyTitle,

    #[error("source and target branches must differ")]
    SameBranch,

    #[error("source and target branches cannot be empty")]
    EmptyBranch,

    #[error("pull request '{0}' is not open")]
    NotOpen(String),

    #[error("comment body cannot be empty")]
    EmptyComment,

    #[error("pull request '{0}' not found")]
    NotFound(String),

    #[error("pull request id '{0}' is invalid")]
    InvalidId(String),

    #[error("failed to access storage: {0}")]
    Io(#[from] std::io::Error),

    #[error("failed to encode or decode pull request: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, PrError>;

/// File-backed pull-request store rooted at a directory.
#[derive(Debug, Clone)]
pub struct PullRequestStore {
    directory: PathBuf,
}

impl PullRequestStore {
    /// Create a store rooted at an explicit directory.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    /// Create a store for a repository root, using `.chita/pull-requests`.
    pub fn from_repo(repo_root: impl AsRef<Path>) -> Self {
        Self::new(repo_root.as_ref().join(".chita").join("pull-requests"))
    }

    /// Open a new pull request.
    pub fn create(&self, request: NewPullRequest) -> Result<PullRequest> {
        validate(&request)?;
        std::fs::create_dir_all(&self.directory)?;

        let timestamp = chrono::Utc::now().to_rfc3339();
        let pull_request = PullRequest {
            id: uuid::Uuid::new_v4().simple().to_string(),
            title: request.title.trim().to_string(),
            description: request.description.trim().to_string(),
            source_branch: request.source_branch.trim().to_string(),
            target_branch: request.target_branch.trim().to_string(),
            status: PullRequestStatus::Open,
            author: request.author.trim().to_string(),
            assignee: request.assignee.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
            created_at: timestamp.clone(),
            updated_at: timestamp,
            comments: Vec::new(),
            approvals: Vec::new(),
            merged_commit: None,
            merged_by: None,
        };

        self.write(&pull_request)?;
        Ok(pull_request)
    }

    /// List every stored pull request, newest first.
    pub fn list(&self) -> Result<Vec<PullRequest>> {
        if !self.directory.exists() {
            return Ok(Vec::new());
        }

        let mut items = Vec::new();
        for entry in std::fs::read_dir(&self.directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let data = std::fs::read_to_string(&path)?;
            if let Ok(pull_request) = serde_json::from_str::<PullRequest>(&data) {
                items.push(pull_request);
            }
        }

        items.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        Ok(items)
    }

    /// Load a single pull request by id.
    pub fn get(&self, id: &str) -> Result<PullRequest> {
        let path = self.path_for(id)?;
        if !path.exists() {
            return Err(PrError::NotFound(id.to_string()));
        }
        let data = std::fs::read_to_string(&path)?;
        Ok(serde_json::from_str(&data)?)
    }

    /// Append a comment to the pull-request timeline.
    pub fn add_comment(&self, id: &str, author: &str, body: &str) -> Result<PullRequest> {
        if body.trim().is_empty() {
            return Err(PrError::EmptyComment);
        }

        let mut pull_request = self.get(id)?;
        pull_request.comments.push(PullRequestComment {
            id: uuid::Uuid::new_v4().simple().to_string(),
            author: author.trim().to_string(),
            body: body.trim().to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: None,
        });
        pull_request.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&pull_request)?;
        Ok(pull_request)
    }

    /// Edit a comment body (author-only at API layer; store just updates).
    pub fn update_comment(&self, id: &str, comment_id: &str, body: &str) -> Result<PullRequest> {
        if body.trim().is_empty() {
            return Err(PrError::EmptyComment);
        }
        let mut pull_request = self.get(id)?;
        let comment = pull_request.comments.iter_mut().find(|c| c.id == comment_id)
            .ok_or_else(|| PrError::NotFound(format!("comment {comment_id}")))?;
        comment.body = body.trim().to_string();
        comment.updated_at = Some(chrono::Utc::now().to_rfc3339());
        pull_request.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&pull_request)?;
        Ok(pull_request)
    }

    /// Delete a comment.
    pub fn delete_comment(&self, id: &str, comment_id: &str) -> Result<PullRequest> {
        let mut pull_request = self.get(id)?;
        let before = pull_request.comments.len();
        pull_request.comments.retain(|c| c.id != comment_id);
        if pull_request.comments.len() == before {
            return Err(PrError::NotFound(format!("comment {comment_id}")));
        }
        pull_request.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&pull_request)?;
        Ok(pull_request)
    }

    /// Set or clear the assignee.
    pub fn set_assignee(&self, id: &str, assignee: Option<String>) -> Result<PullRequest> {
        let mut pull_request = self.get(id)?;
        pull_request.assignee = assignee.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        pull_request.updated_at = chrono::Utc::now().to_rfc3339();
        self.write(&pull_request)?;
        Ok(pull_request)
    }

    /// Record an approval by an actor (idempotent per author).
    pub fn approve(&self, id: &str, author: &str) -> Result<PullRequest> {
        let mut pull_request = self.get(id)?;
        if pull_request.status != PullRequestStatus::Open {
            return Err(PrError::NotOpen(id.to_string()));
        }
        let author = author.trim().to_string();
        if !pull_request.approvals.iter().any(|a| a.author == author) {
            pull_request.approvals.push(PullRequestApproval {
                author,
                created_at: chrono::Utc::now().to_rfc3339(),
            });
            pull_request.updated_at = chrono::Utc::now().to_rfc3339();
            self.write(&pull_request)?;
        }
        Ok(pull_request)
    }

    /// Record a successful merge by its resulting commit.
    pub fn mark_merged(&self, id: &str, merge_commit: &str, merged_by: &str) -> Result<PullRequest> {
        let mut pull_request = self.get(id)?;
        if pull_request.status != PullRequestStatus::Open {
            return Err(PrError::NotOpen(id.to_string()));
        }

        pull_request.status = PullRequestStatus::Merged;
        pull_request.merged_commit = Some(merge_commit.to_string());
        pull_request.merged_by = Some(merged_by.trim().to_string());
        pull_request.updated_at = chrono::Utc::now().to_rfc3339();
                pull_request.comments.push(PullRequestComment {
            id: uuid::Uuid::new_v4().simple().to_string(),
            author: merged_by.trim().to_string(),
            body: format!("Merge commit: {}.", &merge_commit[..merge_commit.len().min(12)]),
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: None,
        });
        self.write(&pull_request)?;
        Ok(pull_request)
    }

    fn write(&self, pull_request: &PullRequest) -> Result<()> {
        let data = serde_json::to_string_pretty(pull_request)?;
        std::fs::write(self.path_for(&pull_request.id)?, data)?;
        Ok(())
    }

    /// Merge an incoming PR JSON into local store (conflict-safe, deterministic).
    /// If local does not exist, writes incoming. If exists, merges by id.
    pub fn merge_json(&self, incoming_json: &str) -> Result<PullRequest> {
        let incoming: PullRequest = serde_json::from_str(incoming_json)?;
        std::fs::create_dir_all(&self.directory)?;
        let path = self.path_for(&incoming.id)?;
        if !path.exists() {
            std::fs::write(&path, serde_json::to_string_pretty(&incoming)?)?;
            return Ok(incoming);
        }
        let local_data = std::fs::read_to_string(&path)?;
        let local: PullRequest = serde_json::from_str(&local_data)?;
        let merged = merge_pull_requests(local, incoming);
        std::fs::write(&path, serde_json::to_string_pretty(&merged)?)?;
        Ok(merged)
    }

    fn path_for(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|character| character.is_ascii_hexdigit()) {
            return Err(PrError::InvalidId(id.to_string()));
        }
        Ok(self.directory.join(format!("{id}.json")))
    }
}

/// Deterministically merge two PR snapshots (same id). Safe for concurrent local-first edits.
pub fn merge_pull_requests(local: PullRequest, remote: PullRequest) -> PullRequest {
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

    // approvals: union by author (earliest created_at wins deterministically)
    let mut approvals: Vec<PullRequestApproval> = Vec::new();
    for a in local.approvals.iter().cloned().chain(remote.approvals.iter().cloned()) {
        if let Some(existing) = approvals.iter_mut().find(|x| x.author == a.author) {
            if a.created_at < existing.created_at {
                existing.created_at = a.created_at;
            }
        } else {
            approvals.push(a);
        }
    }
    approvals.sort_by(|a, b| a.author.cmp(&b.author));

    // status: merged wins, then closed, then open
    let status = match (local.status, remote.status) {
        (PullRequestStatus::Merged, _) | (_, PullRequestStatus::Merged) => PullRequestStatus::Merged,
        (PullRequestStatus::Closed, _) | (_, PullRequestStatus::Closed) => PullRequestStatus::Closed,
        _ => PullRequestStatus::Open,
    };

    let remote_newer = remote.updated_at >= local.updated_at;
    merged.title = if remote_newer { remote.title.clone() } else { local.title.clone() };
    merged.description = if remote_newer { remote.description.clone() } else { local.description.clone() };
    merged.assignee = if remote_newer {
        remote.assignee.clone().or(local.assignee.clone())
    } else {
        local.assignee.clone().or(remote.assignee.clone())
    };
    merged.status = status;
    merged.updated_at = if local.updated_at >= remote.updated_at { local.updated_at.clone() } else { remote.updated_at.clone() };
    merged.comments = comments;
    merged.approvals = approvals;
    merged.merged_commit = remote.merged_commit.clone().or(local.merged_commit.clone());
    merged.merged_by = remote.merged_by.clone().or(local.merged_by.clone());
    // keep identity/branch/author/created_at from local
    merged
}

fn validate(request: &NewPullRequest) -> Result<()> {
    if request.title.trim().is_empty() {
        return Err(PrError::EmptyTitle);
    }
    if request.source_branch.trim().is_empty() || request.target_branch.trim().is_empty() {
        return Err(PrError::EmptyBranch);
    }
    if request.source_branch.trim() == request.target_branch.trim() {
        return Err(PrError::SameBranch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample() -> NewPullRequest {
        NewPullRequest {
            title: "Add dashboard PR view".to_string(),
            description: "Initial pull request".to_string(),
            source_branch: "feat/dashboard-demo".to_string(),
            target_branch: "main".to_string(),
            author: "tester".to_string(),
            assignee: None,
        }
    }

    #[test]
    fn create_then_list_roundtrip() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());

        let created = store.create(sample()).unwrap();
        assert_eq!(created.status, PullRequestStatus::Open);
        assert_eq!(created.source_branch, "feat/dashboard-demo");

        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, created.id);
    }

    #[test]
    fn get_returns_created_pull_request() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();

        let loaded = store.get(&created.id).unwrap();
        assert_eq!(loaded, created);
    }

    #[test]
    fn get_missing_returns_not_found() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        assert!(matches!(
            store.get("deadbeef"),
            Err(PrError::NotFound(_))
        ));
    }

    #[test]
    fn empty_title_is_rejected() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let mut request = sample();
        request.title = "   ".to_string();
        assert!(matches!(store.create(request), Err(PrError::EmptyTitle)));
    }

    #[test]
    fn same_branch_is_rejected() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let mut request = sample();
        request.target_branch = request.source_branch.clone();
        assert!(matches!(store.create(request), Err(PrError::SameBranch)));
    }

    #[test]
    fn list_on_missing_directory_is_empty() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn status_serializes_lowercase() {
        let json = serde_json::to_string(&PullRequestStatus::Merged).unwrap();
        assert_eq!(json, "\"merged\"");
    }

    #[test]
    fn invalid_id_is_rejected() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        assert!(matches!(
            store.get("../escape"),
            Err(PrError::InvalidId(_))
        ));
    }

    #[test]
    fn add_comment_appends_to_timeline() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();

        let updated = store
            .add_comment(&created.id, "tester", "  looks good  ")
            .unwrap();

        assert_eq!(updated.comments.len(), 1);
        assert_eq!(updated.comments[0].author, "tester");
        assert_eq!(updated.comments[0].body, "looks good");
        assert_eq!(store.get(&created.id).unwrap().comments.len(), 1);
    }

    #[test]
    fn empty_comment_is_rejected() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();

        assert!(matches!(
            store.add_comment(&created.id, "tester", "   "),
            Err(PrError::EmptyComment)
        ));
    }

    #[test]
    fn mark_merged_records_commit_and_blocks_second_merge() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();

        let merged = store.mark_merged(&created.id, "abc123", "tester").unwrap();
        assert_eq!(merged.status, PullRequestStatus::Merged);
        assert_eq!(merged.merged_commit.as_deref(), Some("abc123"));
        assert_eq!(merged.merged_by.as_deref(), Some("tester"));
        assert!(merged.comments.iter().any(|c| c.body.contains("Mezcló el pull request")));
        assert!(matches!(
            store.mark_merged(&created.id, "def456", "tester"),
            Err(PrError::NotOpen(_))
        ));
    }

    #[test]
    fn approve_is_idempotent_per_author() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let created = store.create(sample()).unwrap();
        let once = store.approve(&created.id, "alice").unwrap();
        let twice = store.approve(&created.id, "alice").unwrap();
        assert_eq!(once.approvals.len(), 1);
        assert_eq!(twice.approvals.len(), 1);
    }

    #[test]
    fn legacy_documents_without_new_fields_still_load() {
        let temp = TempDir::new().unwrap();
        let store = PullRequestStore::from_repo(temp.path());
        let directory = temp.path().join(".chita").join("pull-requests");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("deadbeef.json"),
            r#"{
                "id": "deadbeef",
                "title": "Legacy",
                "description": "",
                "source_branch": "feat/x",
                "target_branch": "main",
                "status": "open",
                "author": "tester",
                "created_at": "2026-01-01T00:00:00+00:00",
                "updated_at": "2026-01-01T00:00:00+00:00"
            }"#,
        )
        .unwrap();

        let loaded = store.get("deadbeef").unwrap();
        assert!(loaded.comments.is_empty());
        assert_eq!(loaded.merged_commit, None);
    }

    #[test]
    fn merge_unions_comments_and_approvals_deterministically() {
        let local = PullRequest {
            id: "abc123".into(), title: "t".into(), description: "d".into(),
            source_branch: "s".into(), target_branch: "main".into(),
            status: PullRequestStatus::Open, author: "a".into(), assignee: None,
            created_at: "2026-01-01T00:00:00Z".into(), updated_at: "2026-01-01T01:00:00Z".into(),
            comments: vec![PullRequestComment { id: "c1".into(), author: "a".into(), body: "hi".into(), created_at: "2026-01-01T01:00:00Z".into(), updated_at: None }],
            approvals: vec![PullRequestApproval { author: "alice".into(), created_at: "2026-01-01T01:00:00Z".into() }],
            merged_commit: None, merged_by: None,
        };
        let mut remote = local.clone();
        remote.updated_at = "2026-01-01T02:00:00Z".into();
        remote.comments.push(PullRequestComment { id: "c2".into(), author: "b".into(), body: "yo".into(), created_at: "2026-01-01T02:00:00Z".into(), updated_at: None });
        remote.approvals.push(PullRequestApproval { author: "bob".into(), created_at: "2026-01-01T02:00:00Z".into() });
        remote.assignee = Some("bob".into());

        let merged = merge_pull_requests(local.clone(), remote.clone());
        assert_eq!(merged.comments.len(), 2);
        assert_eq!(merged.approvals.len(), 2);
        assert_eq!(merged.assignee.as_deref(), Some("bob"));

        // merged status wins
        let mut remote_merged = remote.clone();
        remote_merged.status = PullRequestStatus::Merged;
        remote_merged.merged_commit = Some("deadbeef".into());
        remote_merged.merged_by = Some("tester".into());
        let merged2 = merge_pull_requests(local, remote_merged);
        assert_eq!(merged2.status, PullRequestStatus::Merged);
        assert_eq!(merged2.merged_commit.as_deref(), Some("deadbeef"));
    }
}
