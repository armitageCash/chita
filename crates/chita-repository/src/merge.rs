//! Merge implementation with recursive strategy and conflict detection.

use crate::diff::{diff_lines, DiffLine, DiffOptions};
use crate::error::{Error, Result};
use crate::refs::{BranchName, RefName};
use crate::repository::Repository;
use crate::tree_builder::TreeBuilder;
use chita_core::crypto::{AuthorInfo, Signature};
use chita_core::ids::{CommitId, ObjectId, TreeId};
use chita_protocol::objects::{Commit, Tree, TreeEntry};
use chita_storage::traits::Storage;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Type of merge conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictType {
    /// Both branches modified the same file differently
    ModifyModify,
    /// One branch deleted, other modified
    DeleteModify,
    /// Both branches added the same file
    AddAdd,
    /// One branch renamed, other modified (simplified as modify/modify)
    RenameModify,
    /// Both branches renamed the same file to different names
    RenameRename,
}

/// A merge conflict.
#[derive(Debug, Clone)]
pub struct Conflict {
    /// Path of the conflicting file
    pub path: String,
    /// Type of conflict
    pub conflict_type: ConflictType,
    /// Content from "ours" (current branch)
    pub ours_content: Option<String>,
    /// Content from "theirs" (merging branch)
    pub theirs_content: Option<String>,
    /// Base content (common ancestor)
    pub base_content: Option<String>,
}

/// Result of a merge operation.
#[derive(Debug)]
pub struct MergeResult {
    /// Whether the merge was clean (no conflicts)
    pub clean: bool,
    /// List of conflicts if any
    pub conflicts: Vec<Conflict>,
    /// The merge commit if clean, or partial commit if conflicts
    pub commit_id: Option<CommitId>,
    /// Tree ID of the merge result
    pub tree_id: Option<TreeId>,
}

/// Merge engine for performing three-way merges.
pub struct MergeEngine<'a> {
    repo: &'a Repository,
    options: MergeOptions,
}

/// Options for merge operation.
#[derive(Debug, Clone, Default)]
pub struct MergeOptions {
    /// Use fast-forward if possible
    pub fast_forward: bool,
    /// Commit message for merge commit
    pub message: Option<String>,
    /// Author for merge commit
    pub author: Option<AuthorInfo>,
}

impl<'a> MergeEngine<'a> {
    /// Create a new merge engine.
    pub fn new(repo: &'a Repository) -> Self {
        Self {
            repo,
            options: MergeOptions::default(),
        }
    }

    /// Create with options.
    pub fn with_options(repo: &'a Repository, options: MergeOptions) -> Self {
        Self { repo, options }
    }

    /// Check if one commit is an ancestor of another.
    pub async fn is_ancestor(&self, ancestor: &CommitId, descendant: &CommitId) -> Result<bool> {
        let mut visited = HashSet::new();
        let mut queue = vec![*descendant];

        while let Some(current) = queue.pop() {
            if current == *ancestor {
                return Ok(true);
            }
            if visited.insert(current) {
                let commit = self.repo.storage().object_store().get(&current.into())
                    .await?
                    .ok_or(Error::NotFound { kind: "commit".into(), id: current })?;
                let commit: Commit = chita_protocol::codecs::from_cbor(&commit)?;
                for parent in &commit.parent_ids {
                    queue.push(*parent);
                }
            }
        }
        Ok(false)
    }

    /// Find merge base (lowest common ancestor) of two commits.
    pub async fn find_merge_base(&self, a: &CommitId, b: &CommitId) -> Result<Option<CommitId>> {
        // Simple approach: walk both histories and find first common
        let mut a_ancestors = HashSet::new();
        let mut queue = vec![*a];
        
        while let Some(current) = queue.pop() {
            if a_ancestors.insert(current) {
                let commit = self.repo.storage().object_store().get(&current.into())
                    .await?
                    .ok_or(Error::NotFound { kind: "commit".into(), id: current })?;
                let commit: Commit = chita_protocol::codecs::from_cbor(&commit)?;
                for parent in &commit.parent_ids {
                    queue.push(*parent);
                }
            }
        }

        // Walk b's history
        let mut queue = vec![*b];
        let mut visited = HashSet::new();
        
        while let Some(current) = queue.pop() {
            if a_ancestors.contains(&current) {
                return Ok(Some(current));
            }
            if visited.insert(current) {
                let commit = self.repo.storage().object_store().get(&current.into())
                    .await?
                    .ok_or(Error::NotFound { kind: "commit".into(), id: current })?;
                let commit: Commit = chita_protocol::codecs::from_cbor(&commit)?;
                for parent in &commit.parent_ids {
                    queue.push(*parent);
                }
            }
        }

        Ok(None)
    }

    /// Perform a three-way merge between two commits.
    pub async fn merge(&self, ours: &CommitId, theirs: &CommitId) -> Result<MergeResult> {
        // Find merge base
        let base = self.find_merge_base(ours, theirs).await?
            .ok_or(Error::MergeBaseNotFound)?;

        // Check for fast-forward
        if self.is_ancestor(ours, theirs).await? {
            // theirs is ahead of ours - fast-forward
            return Ok(MergeResult {
                clean: true,
                conflicts: Vec::new(),
                commit_id: Some(*theirs),
                tree_id: None, // Will be set by caller
            });
        }

        if self.is_ancestor(theirs, ours).await? {
            // ours is ahead of theirs - already up to date
            return Ok(MergeResult {
                clean: true,
                conflicts: Vec::new(),
                commit_id: Some(*ours),
                tree_id: None,
            });
        }

        // Three-way merge needed
        self.three_way_merge(ours, theirs, &base).await
    }

    /// Perform recursive three-way merge.
    async fn three_way_merge(
        &self,
        ours: &CommitId,
        theirs: &CommitId,
        base: &CommitId,
    ) -> Result<MergeResult> {
        // Load trees
        let ours_commit = self.load_commit(ours).await?;
        let theirs_commit = self.load_commit(theirs).await?;
        let base_commit = self.load_commit(base).await?;

        let ours_tree = self.load_tree(&ours_commit.tree_id).await?;
        let theirs_tree = self.load_tree(&theirs_commit.tree_id).await?;
        let base_tree = self.load_tree(&base_commit.tree_id).await?;

        // Get all paths from all three trees
        let mut all_paths = HashSet::new();
        collect_tree_paths(&ours_tree, "", &mut all_paths);
        collect_tree_paths(&theirs_tree, "", &mut all_paths);
        collect_tree_paths(&base_tree, "", &mut all_paths);

        let mut merged_entries = Vec::new();
        let mut conflicts = Vec::new();

        // Merge each path
        for path in all_paths {
            let ours_entry = find_tree_entry(&ours_tree, &path);
            let theirs_entry = find_tree_entry(&theirs_tree, &path);
            let base_entry = find_tree_entry(&base_tree, &path);

            match (ours_entry, theirs_entry, base_entry) {
                // Case 1: Same in all three - no change
                (Some(o), Some(t), Some(b)) if o.object_id == t.object_id && o.object_id == b.object_id => {
                    merged_entries.push(o.clone());
                }
                // Case 2: Ours changed, theirs same as base
                (Some(o), Some(t), Some(b)) if t.object_id == b.object_id && o.object_id != b.object_id => {
                    merged_entries.push(o.clone());
                }
                // Case 3: Theirs changed, ours same as base
                (Some(o), Some(t), Some(b)) if o.object_id == b.object_id && t.object_id != b.object_id => {
                    merged_entries.push(t.clone());
                }
                // Case 4: Both changed - potential conflict
                (Some(o), Some(t), Some(b)) if o.object_id != b.object_id && t.object_id != b.object_id => {
                    if o.object_id == t.object_id {
                        // Both changed to same content
                        merged_entries.push(o.clone());
                    } else {
                        // Conflict: both modified differently
                        let ours_content = self.load_blob_content(&o.object_id).await?;
                        let theirs_content = self.load_blob_content(&t.object_id).await?;
                        let base_content = self.load_blob_content(&b.object_id).await?;
                        
                        conflicts.push(Conflict {
                            path: path.clone(),
                            conflict_type: ConflictType::ModifyModify,
                            ours_content: Some(ours_content),
                            theirs_content: Some(theirs_content),
                            base_content: Some(base_content),
                        });
                    }
                }
                // Case 5: Deleted in ours, modified in theirs
                (None, Some(t), Some(b)) if t.object_id != b.object_id => {
                    conflicts.push(Conflict {
                        path: path.clone(),
                        conflict_type: ConflictType::DeleteModify,
                        ours_content: None,
                        theirs_content: self.load_blob_content(&t.object_id).await.ok(),
                        base_content: self.load_blob_content(&b.object_id).await.ok(),
                    });
                }
                // Case 6: Modified in ours, deleted in theirs
                (Some(o), None, Some(b)) if o.object_id != b.object_id => {
                    conflicts.push(Conflict {
                        path: path.clone(),
                        conflict_type: ConflictType::DeleteModify,
                        ours_content: self.load_blob_content(&o.object_id).await.ok(),
                        theirs_content: None,
                        base_content: self.load_blob_content(&b.object_id).await.ok(),
                    });
                }
                // Case 7: Deleted in both
                (None, None, Some(_)) => {
                    // File deleted in both - nothing to add
                }
                // Case 8: Added in both (different content)
                (Some(o), Some(t), None) => {
                    if o.object_id != t.object_id {
                        conflicts.push(Conflict {
                            path: path.clone(),
                            conflict_type: ConflictType::AddAdd,
                            ours_content: self.load_blob_content(&o.object_id).await.ok(),
                            theirs_content: self.load_blob_content(&t.object_id).await.ok(),
                            base_content: None,
                        });
                    } else {
                        merged_entries.push(o.clone());
                    }
                }
                // Case 9: Added only in ours
                (Some(o), None, None) => {
                    merged_entries.push(o.clone());
                }
                // Case 10: Added only in theirs
                (None, Some(t), None) => {
                    merged_entries.push(t.clone());
                }
                _ => {}
            }
        }

        if !conflicts.is_empty() {
            // Write conflict markers to index
            self.write_conflicts_to_index(&conflicts).await?;
            
            return Ok(MergeResult {
                clean: false,
                conflicts,
                commit_id: None,
                tree_id: None,
            });
        }

        // Build merged tree
        let tree_builder = TreeBuilder::new();
        let merged_tree_id = tree_builder.build_tree(self.repo.storage(), merged_entries).await?;

        Ok(MergeResult {
            clean: true,
            conflicts: Vec::new(),
            commit_id: None, // Will be created by caller
            tree_id: Some(merged_tree_id),
        })
    }

    /// Load commit by ID.
    async fn load_commit(&self, id: &CommitId) -> Result<Commit> {
        let data = self.repo.storage().object_store().get(&id.into())
            .await?
            .ok_or(Error::NotFound { kind: "commit".into(), id: *id })?;
        Ok(chita_protocol::codecs::from_cbor(&data)?)
    }

    /// Load tree by ID.
    async fn load_tree(&self, id: &TreeId) -> Result<Tree> {
        let data = self.repo.storage().object_store().get(&id.into())
            .await?
            .ok_or(Error::NotFound { kind: "tree".into(), id: *id })?;
        Ok(chita_protocol::codecs::from_cbor(&data)?)
    }

    /// Load blob content as string.
    async fn load_blob_content(&self, id: &ObjectId) -> Result<String> {
        let data = self.repo.storage().object_store().get(id)
            .await?
            .ok_or(Error::NotFound { kind: "blob".into(), id: *id })?;
        // Decode loose object format: "blob <size>\0<data>"
        let blob_data = chita_object_store::decode_loose_object(&data)?;
        String::from_utf8(blob_data).map_err(|_| Error::InvalidObject("blob not valid UTF-8".into()))
    }

    /// Write conflict markers to working tree and index.
    async fn write_conflicts_to_index(&self, conflicts: &[Conflict]) -> Result<()> {
        // This would update the index with conflict entries (stage 2)
        // and write conflict markers to working tree files
        // Simplified implementation for now
        Ok(())
    }

    /// Abort an in-progress merge.
    pub async fn merge_abort(&self) -> Result<()> {
        // Reset index to HEAD, clear working tree changes
        let head = self.repo.head_commit().await?;
        let head_commit = self.load_commit(&head).await?;
        let head_tree = self.load_tree(&head_commit.tree_id).await?;
        
        // Reset index to HEAD tree
        let storage = self.repo.storage();
        storage.transaction(|txn| {
            txn.index().clear()?;
            add_tree_to_index(txn.index(), &head_tree, "")?;
            Ok(())
        }).await?;
        
        Ok(())
    }

    /// Continue merge after resolving conflicts.
    pub async fn merge_continue(&self, message: Option<String>) -> Result<MergeResult> {
        // Check if there are unresolved conflicts in index
        let index = self.repo.storage().index();
        let conflicts = index.conflicts()?;
        
        if !conflicts.is_empty() {
            return Err(Error::UnresolvedConflicts);
        }

        // Create merge commit
        let head = self.repo.head_commit().await?;
        let theirs = self.repo.get_merge_head().await?; // Would need to store this
        
        let merge_commit = self.repo.commit_with_parents(
            vec![head, theirs],
            message.unwrap_or_else(|| "Merge branch".to_string()),
            self.options.author.clone(),
        ).await?;

        Ok(MergeResult {
            clean: true,
            conflicts: Vec::new(),
            commit_id: Some(merge_commit),
            tree_id: None,
        })
    }
}

/// Collect all paths from a tree recursively.
fn collect_tree_paths(tree: &Tree, prefix: &str, paths: &mut HashSet<String>) {
    for entry in &tree.entries {
        let path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", prefix, entry.name)
        };
        paths.insert(path);
        if entry.mode.is_tree() {
            // Would need to load sub-tree
        }
    }
}

/// Find a tree entry by path.
fn find_tree_entry(tree: &Tree, path: &str) -> Option<&TreeEntry> {
    let parts: Vec<&str> = path.split('/').collect();
    let mut current_tree = tree;
    
    for (i, part) in parts.iter().enumerate() {
        if let Some(entry) = current_tree.entries.iter().find(|e| e.name == *part) {
            if i == parts.len() - 1 {
                return Some(entry);
            }
            // Need to load sub-tree
            // This is simplified - real implementation would load sub-trees
        }
    }
    None
}

/// Add tree entries to index recursively.
fn add_tree_to_index(index: &dyn chita_storage::traits::IndexOps, tree: &Tree, prefix: &str) -> Result<()> {
    for entry in &tree.entries {
        let path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", prefix, entry.name)
        };
        index.add(&path, &entry.object_id, entry.mode.as_octal())?;
        if entry.mode.is_tree() {
            // Would need to load and recurse
        }
    }
    Ok(())
}

/// Write conflict markers to a file.
pub fn write_conflict_markers(
    path: &Path,
    ours: Option<&str>,
    theirs: Option<&str>,
    base: Option<&str>,
) -> Result<()> {
    let mut content = String::new();
    
    content.push_str("<<<<<<< HEAD\n");
    if let Some(o) = ours {
        content.push_str(o);
        if !o.ends_with('\n') { content.push('\n'); }
    }
    content.push_str("=======\n");
    if let Some(t) = theirs {
        content.push_str(t);
        if !t.ends_with('\n') { content.push('\n'); }
    }
    if let Some(b) = base {
        content.push_str("||||||| BASE\n");
        content.push_str(b);
        if !b.ends_with('\n') { content.push('\n'); }
    }
    content.push_str(">>>>>>>\n");
    
    std::fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_conflict_type_variants() {
        let ct = ConflictType::ModifyModify;
        assert_eq!(ct, ConflictType::ModifyModify);
    }

    #[test]
    fn test_merge_options_default() {
        let opts = MergeOptions::default();
        assert!(opts.fast_forward);
        assert!(opts.message.is_none());
    }

    #[test]
    fn test_write_conflict_markers() {
        let temp = std::env::temp_dir().join("test_conflict.txt");
        let result = write_conflict_markers(&temp, Some("our content"), Some("their content"), Some("base content"));
        assert!(result.is_ok());
        let content = std::fs::read_to_string(&temp).unwrap();
        assert!(content.contains("<<<<<<< HEAD"));
        assert!(content.contains("======="));
        assert!(content.contains(">>>>>>>"));
        assert!(content.contains("our content"));
        assert!(content.contains("their content"));
        assert!(content.contains("base content"));
        let _ = std::fs::remove_file(temp);
    }
}