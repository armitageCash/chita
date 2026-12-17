//! Reference management for branches.

use chita_core::ids::{CommitId, ObjectId};
use chita_core::refs::{BranchName, RefName};
use chita_core::traits::{Index, RefEntry, Storage};
use std::sync::Arc;

use crate::error::{RepositoryError, Result};

/// Branch information.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchInfo {
    pub name: String,
    pub target_commit: CommitId,
    pub is_current: bool,
}

/// Reference manager for creating, deleting, and listing branches.
pub struct RefManager<'a> {
    index: &'a dyn Index,
    storage: &'a dyn Storage,
}

impl<'a> RefManager<'a> {
    /// Create a new RefManager.
    pub fn new(index: &'a dyn Index, storage: &'a dyn Storage) -> Self {
        Self { index, storage }
    }

    /// Create a new branch pointing to the given commit (or HEAD if None).
    pub async fn create_branch(&self, name: &str, target: Option<CommitId>) -> Result<()> {
        let branch_name = BranchName::new(name)
            .map_err(|e| RepositoryError::InvalidRef { details: e.to_string() })?;
        let ref_name = RefName::branch(&branch_name);

        if self.index.get_ref(ref_name.as_str()).await?.is_some() {
            return Err(RepositoryError::InvalidRef {
                details: format!("Branch '{}' already exists", name),
            });
        }

        let target_commit = match target {
            Some(commit) => commit,
            None => {
                let head = self.index.resolve_ref("HEAD").await?.ok_or(RepositoryError::UnbornBranch {
                    branch: "HEAD".to_string(),
                })?;
                CommitId::from(head)
            }
        };

        // Ensure target exists in object store.
        let exists = self.storage.object_store().has(&ObjectId::from(target_commit)).await?;
        if !exists {
            return Err(RepositoryError::ObjectNotFound {
                id: target_commit.to_hex(),
            });
        }

        self.index.set_ref(ref_name.as_str(), target_commit.into()).await?;
        Ok(())
    }

    /// Delete a branch.
    pub async fn delete_branch(&self, name: &str, force: bool) -> Result<()> {
        let branch_name = BranchName::new(name)
            .map_err(|e| RepositoryError::InvalidRef { details: e.to_string() })?;
        let ref_name = RefName::branch(&branch_name);

        let branch_ref = self.index.get_ref(ref_name.as_str()).await?.ok_or(RepositoryError::InvalidRef {
            details: format!("Branch '{}' does not exist", name),
        })?;

        if !force {
            if let Some(head_ref) = self.index.get_ref("HEAD").await? {
                if head_ref.symbolic && head_ref.symbolic_target.as_deref() == Some(ref_name.as_str()) {
                    return Err(RepositoryError::InvalidRef {
                        details: format!("Cannot delete current branch '{}'. Use --force to delete it.", name),
                    });
                }
            }
            // also block if detached HEAD points to same commit? no, only symbolic current branch.
            let _ = branch_ref;
        }

        self.index.delete_ref(ref_name.as_str()).await?;
        Ok(())
    }

    /// List all branches.
    pub async fn list_branches(&self) -> Result<Vec<BranchInfo>> {
        let refs = self.index.list_refs("refs/heads/").await?;
        let head = self.index.get_ref("HEAD").await?;
        let current_target = head
            .as_ref()
            .and_then(|h| h.symbolic_target.clone());

        let mut branches = Vec::new();
        for entry in refs {
            if let Some(name) = entry.name.strip_prefix("refs/heads/") {
                let is_current = current_target.as_deref() == Some(entry.name.as_str());
                branches.push(BranchInfo {
                    name: name.to_string(),
                    target_commit: CommitId::from(entry.target),
                    is_current,
                });
            }
        }
        branches.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(branches)
    }

    /// Get the current branch name if HEAD is symbolic.
    pub async fn current_branch(&self) -> Result<Option<String>> {
        let head_ref = self.index.get_ref("HEAD").await?;
        Ok(head_ref.and_then(|entry| {
            if !entry.symbolic {
                return None;
            }
            entry
                .symbolic_target
                .and_then(|t| t.strip_prefix("refs/heads/").map(str::to_string))
        }))
    }

    /// Resolve a branch name to its ref entry.
    pub async fn get_branch(&self, name: &str) -> Result<RefEntry> {
        let branch_name = BranchName::new(name)
            .map_err(|e| RepositoryError::InvalidRef { details: e.to_string() })?;
        let ref_name = RefName::branch(&branch_name);
        self.index.get_ref(ref_name.as_str()).await?.ok_or(RepositoryError::InvalidRef {
            details: format!("Branch '{}' does not exist", name),
        })
    }

    /// Check if a branch is unborn (target commit missing).
    pub async fn is_unborn_branch(&self, name: &str) -> Result<bool> {
        let entry = self.get_branch(name).await?;
        let exists = self.storage.object_store().has(&entry.target).await?;
        Ok(!exists)
    }
}
