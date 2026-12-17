//! Checkout operations for switching branches and commits.

use chita_core::ids::{CommitId, ObjectId};
use chita_core::traits::{Index, Storage};
use chita_protocol::objects::{FileMode, Tree};
use chita_storage::index::IndexOps;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;

use crate::error::{RepositoryError, Result};
use crate::refs::RefManager;
use crate::status::{compute_status, FsWorktreeScanner};

/// Options for checkout operation.
#[derive(Clone, Debug, Default)]
pub struct CheckoutOptions {
    /// Force checkout even with uncommitted changes.
    pub force: bool,
}

/// Checkout a branch or commit.
///
/// - Branch name: updates worktree/index and sets HEAD symbolic to the branch.
/// - Commit hex/id: updates worktree/index and sets HEAD detached to the commit.
pub async fn checkout(
    repo_path: &Path,
    storage: Arc<dyn Storage>,
    core_index: &dyn Index,
    staging_index: Arc<dyn IndexOps>,
    target: &str,
    options: CheckoutOptions,
) -> Result<CheckoutResult> {
    if !options.force {
        let mut scanner = FsWorktreeScanner::new(repo_path, staging_index.clone());
        let status = compute_status(staging_index.clone(), &mut scanner).await?;
        if !status.staged.is_empty() || !status.unstaged.is_empty() {
            return Err(RepositoryError::UncommittedChanges {
                details: "Working tree has uncommitted changes. Use --force to override.".to_string(),
            });
        }
    }

    // Branch checkout
    if let Ok(branch_name) = chita_core::refs::BranchName::new(target) {
        let ref_name = chita_core::refs::RefName::branch(&branch_name);
        let branch_ref = core_index
            .get_ref(ref_name.as_str())
            .await?
            .ok_or(RepositoryError::InvalidRef {
                details: format!("Branch '{}' does not exist", target),
            })?;

        let target_exists = storage.object_store().has(&branch_ref.target).await?;
        if !target_exists {
            return Err(RepositoryError::UnbornBranch {
                branch: target.to_string(),
            });
        }

        let commit_id = CommitId::from(branch_ref.target);
        update_worktree(repo_path, storage.clone(), staging_index.clone(), commit_id).await?;
        core_index.set_symbolic_ref("HEAD", ref_name.as_str()).await?;

        return Ok(CheckoutResult {
            target: target.to_string(),
            commit_id: commit_id.to_hex(),
            detached: false,
        });
    }

    // Detached checkout by commit id
    let commit_id = CommitId::from_hex(target).map_err(|_| RepositoryError::InvalidRef {
        details: format!("Invalid target for checkout: '{}'", target),
    })?;
    let exists = storage.object_store().has(&ObjectId::from(commit_id)).await?;
    if !exists {
        return Err(RepositoryError::ObjectNotFound {
            id: target.to_string(),
        });
    }

    update_worktree(repo_path, storage.clone(), staging_index.clone(), commit_id).await?;
    core_index.set_ref("HEAD", ObjectId::from(commit_id)).await?;

    Ok(CheckoutResult {
        target: target.to_string(),
        commit_id: commit_id.to_hex(),
        detached: true,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckoutResult {
    pub target: String,
    pub commit_id: String,
    pub detached: bool,
}

pub(crate) async fn update_worktree(
    repo_path: &Path,
    storage: Arc<dyn Storage>,
    staging_index: Arc<dyn IndexOps>,
    commit_id: CommitId,
) -> Result<()> {
    let commit_data = storage
        .object_store()
        .get(&ObjectId::from(commit_id))
        .await?
        .ok_or(RepositoryError::ObjectNotFound { id: commit_id.to_hex() })?;

    let commit: chita_protocol::objects::Commit = chita_protocol::codecs::from_cbor(&commit_data)
        .map_err(RepositoryError::Protocol)?;
    let tree_id = commit.tree_id();

    let tree_data = storage
        .object_store()
        .get(&ObjectId::from(tree_id))
        .await?
        .ok_or(RepositoryError::ObjectNotFound { id: tree_id.to_hex() })?;
    let tree: Tree = chita_protocol::codecs::from_cbor(&tree_data)
        .map_err(RepositoryError::Protocol)?;

    let previous: std::collections::BTreeSet<String> = staging_index
        .list()
        .await?
        .into_iter()
        .map(|e| e.path)
        .collect();

    staging_index.clear().await?;
    let mut written: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    write_tree_to_worktree(repo_path, storage, staging_index, &tree, "", &mut written).await?;

    // Remove tracked files that are not present in the target tree.
    for path in previous.difference(&written) {
        let full = repo_path.join(path);
        if full.exists() {
            let _ = fs::remove_file(&full).await;
            // Best-effort cleanup of empty parent dirs.
            let mut parent = full.parent();
            while let Some(dir) = parent {
                if dir == repo_path { break; }
                let mut rd = match fs::read_dir(dir).await { Ok(r) => r, Err(_) => break };
                let is_empty = rd.next_entry().await.ok().flatten().is_none();
                if is_empty { let _ = fs::remove_dir(dir).await; parent = dir.parent(); } else { break; }
            }
        }
    }

    Ok(())
}


pub(crate) async fn reset_index_to_commit(
    storage: Arc<dyn Storage>,
    staging_index: Arc<dyn IndexOps>,
    commit_id: CommitId,
) -> Result<()> {
    let commit_data = storage
        .object_store()
        .get(&ObjectId::from(commit_id))
        .await?
        .ok_or(RepositoryError::ObjectNotFound { id: commit_id.to_hex() })?;
    let commit: chita_protocol::objects::Commit = chita_protocol::codecs::from_cbor(&commit_data)
        .map_err(RepositoryError::Protocol)?;
    let tree_id = commit.tree_id();
    let tree_data = storage
        .object_store()
        .get(&ObjectId::from(tree_id))
        .await?
        .ok_or(RepositoryError::ObjectNotFound { id: tree_id.to_hex() })?;
    let tree: Tree = chita_protocol::codecs::from_cbor(&tree_data)
        .map_err(RepositoryError::Protocol)?;
    staging_index.clear().await?;
    let mut written = std::collections::BTreeSet::new();
    // write only index entries by walking tree but do not touch worktree
    index_tree(staging_index, storage, &tree, "", &mut written).await?;
    Ok(())
}

fn index_tree<'a>(
    staging_index: Arc<dyn IndexOps>,
    storage: Arc<dyn Storage>,
    tree: &'a Tree,
    prefix: &'a str,
    written: &'a mut std::collections::BTreeSet<String>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        for entry in tree.entries() {
            let path = if prefix.is_empty() { entry.name.clone() } else { format!("{}/{}", prefix, entry.name) };
            match entry.mode {
                FileMode::Directory => {
                    let tree_data = storage.object_store().get(&entry.object_id).await?
                        .ok_or(RepositoryError::ObjectNotFound { id: entry.object_id.to_hex() })?;
                    let sub_tree: Tree = chita_protocol::codecs::from_cbor(&tree_data).map_err(RepositoryError::Protocol)?;
                    index_tree(staging_index.clone(), storage.clone(), &sub_tree, &path, written).await?;
                }
                FileMode::Regular | FileMode::Executable | FileMode::Symlink | FileMode::Submodule => {
                    staging_index.add(&path, entry.object_id, entry.mode).await?;
                    written.insert(path);
                }
            }
        }
        Ok(())
    })
}

fn write_tree_to_worktree<'a>(
    repo_path: &'a Path,
    storage: Arc<dyn Storage>,
    staging_index: Arc<dyn IndexOps>,
    tree: &'a Tree,
    prefix: &'a str,
    written: &'a mut std::collections::BTreeSet<String>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        for entry in tree.entries() {
            let path = if prefix.is_empty() {
                entry.name.clone()
            } else {
                format!("{}/{}", prefix, entry.name)
            };

            match entry.mode {
                FileMode::Directory => {
                    let tree_data = storage
                        .object_store()
                        .get(&entry.object_id)
                        .await?
                        .ok_or(RepositoryError::ObjectNotFound {
                            id: entry.object_id.to_hex(),
                        })?;
                    let sub_tree: Tree = chita_protocol::codecs::from_cbor(&tree_data)
                        .map_err(RepositoryError::Protocol)?;

                    let dir_path = repo_path.join(&path);
                    fs::create_dir_all(&dir_path)
                        .await
                        .map_err(|e| RepositoryError::Io { details: e.to_string() })?;

                    write_tree_to_worktree(repo_path, storage.clone(), staging_index.clone(), &sub_tree, &path, written).await?;
                }
                FileMode::Regular | FileMode::Executable => {
                    let blob_data = storage
                        .object_store()
                        .get(&entry.object_id)
                        .await?
                        .ok_or(RepositoryError::ObjectNotFound {
                            id: entry.object_id.to_hex(),
                        })?;

                    let file_path = repo_path.join(&path);
                    if let Some(parent) = file_path.parent() {
                        fs::create_dir_all(parent)
                            .await
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    }
                    fs::write(&file_path, &blob_data)
                        .await
                        .map_err(|e| RepositoryError::Io { details: e.to_string() })?;

                    #[cfg(unix)]
                    if entry.mode == FileMode::Executable {
                        use std::os::unix::fs::PermissionsExt;
                        let mut perms = fs::metadata(&file_path)
                            .await
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?
                            .permissions();
                        perms.set_mode(0o755);
                        fs::set_permissions(&file_path, perms)
                            .await
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    }

                    staging_index.add(&path, entry.object_id, entry.mode).await?;
                    written.insert(path);
                }
                FileMode::Symlink => {
                    let blob_data = storage
                        .object_store()
                        .get(&entry.object_id)
                        .await?
                        .ok_or(RepositoryError::ObjectNotFound {
                            id: entry.object_id.to_hex(),
                        })?;
                    let target = String::from_utf8(blob_data).map_err(|e| {
                        RepositoryError::InvalidObject {
                            details: format!("symlink target is not utf-8: {e}"),
                        }
                    })?;
                    let link_path = repo_path.join(&path);
                    if let Some(parent) = link_path.parent() {
                        fs::create_dir_all(parent)
                            .await
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    }
                    #[cfg(unix)]
                    {
                        std::os::unix::fs::symlink(&target, &link_path)
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    }
                    #[cfg(windows)]
                    {
                        let _ = std::os::windows::fs::symlink_file(&target, &link_path)
                            .map_err(|e| RepositoryError::Io { details: e.to_string() })?;
                    }
                    staging_index.add(&path, entry.object_id, entry.mode).await?;
                    written.insert(path);
                }
                FileMode::Submodule => {
                    staging_index.add(&path, entry.object_id, entry.mode).await?;
                    written.insert(path);
                }
            }
        }
        Ok(())
    })
}
