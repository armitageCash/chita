//! SQLite-backed index implementation for staging area.

use chita_core::ids::ObjectId;
use chita_core::error::ChitaError;
use chita_protocol::objects::FileMode;
use sqlx::Row;
use std::sync::Arc;

use crate::error::{Result, StorageError};
use crate::pool::SqlitePool;

/// Index entry for the staging area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    /// Path relative to repository root (UTF-8).
    pub path: String,
    /// Object ID of the staged content.
    pub object_id: ObjectId,
    /// File mode (regular, executable, symlink).
    pub mode: FileMode,
    /// Stage: 0=normal, 1=added, 2=conflict.
    pub stage: u8,
}

/// Worktree change detected during status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorktreeChange {
    /// File was modified.
    Modified { path: String, old_oid: ObjectId, new_oid: ObjectId },
    /// File was deleted.
    Deleted { path: String, old_oid: ObjectId },
    /// File mode changed.
    TypeChange { path: String, old_mode: FileMode, new_mode: FileMode },
}

/// Result of status computation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusResult {
    /// Staged changes (in index).
    pub staged: Vec<IndexEntry>,
    /// Unstaged changes (working tree differs from index).
    pub unstaged: Vec<WorktreeChange>,
    /// Untracked files (not in index).
    pub untracked: Vec<String>,
}

/// Trait for scanning working tree files.
pub trait WorktreeScanner: Send + Sync {
    /// List all files in the working tree.
    fn list_files(&self) -> Vec<String>;
    
    /// Get file mode for a path.
    fn file_mode(&self, path: &str) -> Option<FileMode>;
    
    /// Compute object ID for a file.
    fn compute_object_id(&self, path: &str) -> Option<ObjectId>;
}

/// Trait for index operations (for Storage trait).
#[async_trait::async_trait]
pub trait IndexOps: Send + Sync {
    async fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()>;
    async fn remove(&self, path: &str) -> Result<()>;
    async fn get(&self, path: &str) -> Result<Option<IndexEntry>>;
    async fn list(&self) -> Result<Vec<IndexEntry>>;
    async fn clear(&self) -> Result<()>;
    async fn status(&self, worktree: &dyn WorktreeScanner) -> Result<StatusResult>;
    
    /// List all index entries as chita-core IndexEntry (for commit tree building).
    async fn list_entries(&self) -> Result<Vec<chita_core::traits::IndexEntry>> {
        let entries = self.list().await?;
        Ok(entries.into_iter().map(|e| chita_core::traits::IndexEntry {
            path: e.path,
            object_id: e.object_id,
            mode: e.mode.as_octal(),
        }).collect())
    }
}

/// SQLite-backed index implementation.
pub struct SqliteIndex {
    pool: Arc<SqlitePool>,
}

impl SqliteIndex {
    /// Create a new SqliteIndex.
    pub fn new(pool: Arc<SqlitePool>) -> Self {
        Self { pool }
    }

    /// Add or update an entry in the index.
    pub async fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()> {
        let mode_int = mode.as_octal() as i64;
        let object_id_bytes = object_id.as_bytes().to_vec();
        
        sqlx::query(
            r#"
            INSERT INTO index_entries (path, object_id, mode, stage, updated_at)
            VALUES (?, ?, ?, 0, strftime('%s', 'now') * 1000)
            ON CONFLICT(path) DO UPDATE SET
                object_id = excluded.object_id,
                mode = excluded.mode,
                stage = excluded.stage,
                updated_at = excluded.updated_at
            "#
        )
        .bind(path)
        .bind(object_id_bytes)
        .bind(mode_int)
        .execute(self.pool.pool())
        .await
        .map_err(StorageError::from)?;
        
        Ok(())
    }

    /// Remove an entry from the index.
    pub async fn remove(&self, path: &str) -> Result<()> {
        sqlx::query("DELETE FROM index_entries WHERE path = ?")
            .bind(path)
            .execute(self.pool.pool())
            .await
            .map_err(StorageError::from)?;
        
        Ok(())
    }

    /// Get an entry by path.
    pub async fn get(&self, path: &str) -> Result<Option<IndexEntry>> {
        let row = sqlx::query(
            "SELECT path, object_id, mode, stage FROM index_entries WHERE path = ?"
        )
        .bind(path)
        .fetch_optional(self.pool.pool())
        .await
        .map_err(StorageError::from)?;

        if let Some(row) = row {
            let path: String = row.get("path");
            let object_id_bytes: Vec<u8> = row.get("object_id");
            let mode_int: i64 = row.get("mode");
            let stage: i64 = row.get("stage");

            let mut object_id_array = [0u8; 32];
            object_id_array.copy_from_slice(&object_id_bytes);
            let object_id = ObjectId::from_bytes(object_id_array);
            let mode = FileMode::from(mode_int as u32);

            Ok(Some(IndexEntry {
                path,
                object_id,
                mode,
                stage: stage as u8,
            }))
        } else {
            Ok(None)
        }
    }

    /// List all index entries.
    pub async fn list(&self) -> Result<Vec<IndexEntry>> {
        let rows = sqlx::query(
            "SELECT path, object_id, mode, stage FROM index_entries ORDER BY path"
        )
        .fetch_all(self.pool.pool())
        .await
        .map_err(StorageError::from)?;

        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let path: String = row.get("path");
            let object_id_bytes: Vec<u8> = row.get("object_id");
            let mode_int: i64 = row.get("mode");
            let stage: i64 = row.get("stage");

            let mut object_id_array = [0u8; 32];
            object_id_array.copy_from_slice(&object_id_bytes);
            let object_id = ObjectId::from_bytes(object_id_array);
            let mode = FileMode::from(mode_int as u32);

            entries.push(IndexEntry {
                path,
                object_id,
                mode,
                stage: stage as u8,
            });
        }

        Ok(entries)
    }

    /// Clear all index entries.
    pub async fn clear(&self) -> Result<()> {
        sqlx::query("DELETE FROM index_entries")
            .execute(self.pool.pool())
            .await
            .map_err(StorageError::from)?;
        
        Ok(())
    }

    /// Compute status by comparing index with working tree.
    pub async fn status(&self, worktree: &dyn WorktreeScanner) -> Result<StatusResult> {
        let index_entries = self.list().await?;
        let worktree_files = worktree.list_files();
        
        let mut status = StatusResult::default();
        let mut index_paths: std::collections::HashSet<&str> = index_entries.iter().map(|e| e.path.as_str()).collect();
        
        // Check each index entry against working tree
        for entry in &index_entries {
            if worktree_files.contains(&entry.path) {
                // File exists in working tree - check if modified
                if let Some(worktree_mode) = worktree.file_mode(&entry.path) {
                    if let Some(worktree_oid) = worktree.compute_object_id(&entry.path) {
                        if worktree_oid != entry.object_id {
                            status.unstaged.push(WorktreeChange::Modified {
                                path: entry.path.clone(),
                                old_oid: entry.object_id,
                                new_oid: worktree_oid,
                            });
                        }
                        if worktree_mode != entry.mode {
                            status.unstaged.push(WorktreeChange::TypeChange {
                                path: entry.path.clone(),
                                old_mode: entry.mode,
                                new_mode: worktree_mode,
                            });
                        }
                    }
                }
            } else {
                // File in index but not in working tree - deleted
                status.unstaged.push(WorktreeChange::Deleted {
                    path: entry.path.clone(),
                    old_oid: entry.object_id,
                });
            }
            index_paths.remove(entry.path.as_str());
        }
        
        // Remaining index paths are staged (added but not in worktree)
        for path in index_paths {
            if let Some(entry) = index_entries.iter().find(|e| e.path == path) {
                if entry.stage == 1 { // added stage
                    status.staged.push(entry.clone());
                }
            }
        }
        
        // Untracked files: in worktree but not in index
        let index_path_set: std::collections::HashSet<&str> = index_entries.iter().map(|e| e.path.as_str()).collect();
        for file in worktree_files {
            if !index_path_set.contains(file.as_str()) {
                status.untracked.push(file);
            }
        }
        
        Ok(status)
    }
}

#[async_trait::async_trait]
impl IndexOps for SqliteIndex {
    async fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()> {
        self.add(path, object_id, mode).await
    }
    
    async fn remove(&self, path: &str) -> Result<()> {
        self.remove(path).await
    }
    
    async fn get(&self, path: &str) -> Result<Option<IndexEntry>> {
        self.get(path).await
    }
    
    async fn list(&self) -> Result<Vec<IndexEntry>> {
        self.list().await
    }
    
    async fn clear(&self) -> Result<()> {
        self.clear().await
    }
    
    async fn status(&self, worktree: &dyn WorktreeScanner) -> Result<StatusResult> {
        self.status(worktree).await
    }
}

#[async_trait::async_trait]
impl crate::traits::Index for SqliteIndex {
    async fn add(&self, path: &str, object_id: ObjectId, mode: FileMode) -> Result<()> {
        SqliteIndex::add(self, path, object_id, mode).await
    }

    async fn remove(&self, path: &str) -> Result<()> {
        SqliteIndex::remove(self, path).await
    }

    async fn get(&self, path: &str) -> Result<Option<IndexEntry>> {
        SqliteIndex::get(self, path).await
    }

    async fn list(&self) -> Result<Vec<IndexEntry>> {
        SqliteIndex::list(self).await
    }

    async fn clear(&self) -> Result<()> {
        SqliteIndex::clear(self).await
    }

    async fn status(&self, worktree: &dyn WorktreeScanner) -> Result<StatusResult> {
        SqliteIndex::status(self, worktree).await
    }
}

#[async_trait::async_trait]
impl chita_core::traits::Index for SqliteIndex {
    async fn get_ref(
        &self,
        name: &str,
    ) -> chita_core::error::Result<Option<chita_core::traits::RefEntry>> {
        let row = sqlx::query(
            "SELECT ref_name, object_id, symbolic, symbolic_target FROM refs WHERE ref_name = ?",
        )
        .bind(name)
        .fetch_optional(self.pool.pool())
        .await
        .map_err(|error| ChitaError::storage_error(error.to_string()))?;

        row.map(|row| {
            let symbolic: i64 = row.get("symbolic");
            let object_id: Option<Vec<u8>> = row.get("object_id");
            let target = object_id
                .map(|bytes| object_id_from_vec(bytes))
                .unwrap_or_else(|| ObjectId::from_bytes([0; 32]));

            Ok(chita_core::traits::RefEntry {
                name: row.get("ref_name"),
                target,
                symbolic: symbolic != 0,
                symbolic_target: row.get("symbolic_target"),
            })
        })
        .transpose()
    }

    async fn set_ref(&self, name: &str, target: ObjectId) -> chita_core::error::Result<()> {
        sqlx::query(
            "INSERT INTO refs (ref_name, object_id, symbolic, symbolic_target) VALUES (?, ?, 0, NULL) ON CONFLICT(ref_name) DO UPDATE SET object_id = excluded.object_id, symbolic = 0, symbolic_target = NULL, updated_at = strftime('%s', 'now') * 1000",
        )
        .bind(name)
        .bind(target.as_bytes().to_vec())
        .execute(self.pool.pool())
        .await
        .map_err(|error| ChitaError::storage_error(error.to_string()))?;
        Ok(())
    }

    async fn delete_ref(&self, name: &str) -> chita_core::error::Result<()> {
        sqlx::query("DELETE FROM refs WHERE ref_name = ?")
            .bind(name)
            .execute(self.pool.pool())
            .await
            .map_err(|error| ChitaError::storage_error(error.to_string()))?;
        Ok(())
    }

    async fn list_refs(
        &self,
        prefix: &str,
    ) -> chita_core::error::Result<Vec<chita_core::traits::RefEntry>> {
        let rows = sqlx::query(
            "SELECT ref_name, object_id, symbolic, symbolic_target FROM refs WHERE substr(ref_name, 1, length(?)) = ? ORDER BY ref_name",
        )
        .bind(prefix)
        .bind(prefix)
        .fetch_all(self.pool.pool())
        .await
        .map_err(|error| ChitaError::storage_error(error.to_string()))?;

        rows.into_iter()
            .map(|row| {
                let symbolic: i64 = row.get("symbolic");
                let object_id: Option<Vec<u8>> = row.get("object_id");
                Ok(chita_core::traits::RefEntry {
                    name: row.get("ref_name"),
                    target: object_id
                        .map(object_id_from_vec)
                        .unwrap_or_else(|| ObjectId::from_bytes([0; 32])),
                    symbolic: symbolic != 0,
                    symbolic_target: row.get("symbolic_target"),
                })
            })
            .collect()
    }

    async fn set_symbolic_ref(
        &self,
        name: &str,
        target: &str,
    ) -> chita_core::error::Result<()> {
        sqlx::query(
            "INSERT INTO refs (ref_name, object_id, symbolic, symbolic_target) VALUES (?, NULL, 1, ?) ON CONFLICT(ref_name) DO UPDATE SET object_id = NULL, symbolic = 1, symbolic_target = excluded.symbolic_target, updated_at = strftime('%s', 'now') * 1000",
        )
        .bind(name)
        .bind(target)
        .execute(self.pool.pool())
        .await
        .map_err(|error| ChitaError::storage_error(error.to_string()))?;
        Ok(())
    }

    async fn resolve_ref(&self, name: &str) -> chita_core::error::Result<Option<ObjectId>> {
        let mut current = name.to_string();
        let mut visited = std::collections::HashSet::new();

        loop {
            if !visited.insert(current.clone()) {
                return Err(ChitaError::invalid_ref(format!(
                    "symbolic reference cycle at {current}"
                )));
            }

            let row = sqlx::query(
                "SELECT object_id, symbolic, symbolic_target FROM refs WHERE ref_name = ?",
            )
            .bind(&current)
            .fetch_optional(self.pool.pool())
            .await
            .map_err(|error| ChitaError::storage_error(error.to_string()))?;
            let Some(row) = row else {
                return Ok(None);
            };

            let symbolic: i64 = row.get("symbolic");
            if symbolic != 0 {
                let target: Option<String> = row.get("symbolic_target");
                let Some(target) = target else {
                    return Err(ChitaError::invalid_ref(format!(
                        "symbolic reference {current} has no target"
                    )));
                };
                current = target;
            } else {
                let object_id: Option<Vec<u8>> = row.get("object_id");
                return object_id
                    .map(object_id_from_vec)
                    .map(Some)
                    .ok_or_else(|| ChitaError::invalid_ref(format!(
                        "reference {current} has no object"
                    )));
            }
        }
    }

    async fn list_entries(
        &self,
    ) -> chita_core::error::Result<Vec<chita_core::traits::IndexEntry>> {
        SqliteIndex::list(self)
            .await
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| chita_core::traits::IndexEntry {
                        path: entry.path,
                        object_id: entry.object_id,
                        mode: entry.mode.as_octal(),
                    })
                    .collect()
            })
            .map_err(|error| ChitaError::storage_error(error.to_string()))
    }
}

fn object_id_from_vec(bytes: Vec<u8>) -> ObjectId {
    let mut object_id = [0; 32];
    object_id.copy_from_slice(&bytes);
    ObjectId::from_bytes(object_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::SqlitePool;
    use chita_core::ids::ObjectId;
    use chita_protocol::objects::FileMode;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tempfile::tempdir;

    struct MockWorktreeScanner {
        files: HashMap<String, (FileMode, ObjectId)>,
    }

    impl MockWorktreeScanner {
        fn new() -> Self {
            Self { files: HashMap::new() }
        }
        
        fn add_file(&mut self, path: &str, mode: FileMode, oid: ObjectId) {
            self.files.insert(path.to_string(), (mode, oid));
        }
    }

    impl WorktreeScanner for MockWorktreeScanner {
        fn list_files(&self) -> Vec<String> {
            self.files.keys().cloned().collect()
        }
        
        fn file_mode(&self, path: &str) -> Option<FileMode> {
            self.files.get(path).map(|(mode, _)| *mode)
        }
        
        fn compute_object_id(&self, path: &str) -> Option<ObjectId> {
            self.files.get(path).map(|(_, oid)| *oid)
        }
    }

    async fn setup_index() -> SqliteIndex {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let pool = SqlitePool::new(&db_path).await.unwrap();
        crate::migrations::run_migrations(pool.pool()).await.unwrap();
        SqliteIndex::new(Arc::new(pool))
    }

    #[tokio::test]
    async fn test_index_add_get() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        let entry = index.get("file.txt").await.unwrap().unwrap();
        assert_eq!(entry.path, "file.txt");
        assert_eq!(entry.object_id, oid);
        assert_eq!(entry.mode, FileMode::Regular);
        assert_eq!(entry.stage, 0);
    }

    #[tokio::test]
    async fn test_index_add_updates_existing() {
        let index = setup_index().await;
        let oid1 = ObjectId::from_bytes([0x42; 32]);
        let oid2 = ObjectId::from_bytes([0x43; 32]);
        
        index.add("file.txt", oid1, FileMode::Regular).await.unwrap();
        index.add("file.txt", oid2, FileMode::Executable).await.unwrap();
        
        let entry = index.get("file.txt").await.unwrap().unwrap();
        assert_eq!(entry.object_id, oid2);
        assert_eq!(entry.mode, FileMode::Executable);
    }

    #[tokio::test]
    async fn test_index_remove() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        assert!(index.get("file.txt").await.unwrap().is_some());
        
        index.remove("file.txt").await.unwrap();
        assert!(index.get("file.txt").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_index_list() {
        let index = setup_index().await;
        let oid1 = ObjectId::from_bytes([0x42; 32]);
        let oid2 = ObjectId::from_bytes([0x43; 32]);
        
        index.add("a.txt", oid1, FileMode::Regular).await.unwrap();
        index.add("b.txt", oid2, FileMode::Executable).await.unwrap();
        
        let entries = index.list().await.unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, "a.txt");
        assert_eq!(entries[1].path, "b.txt");
    }

    #[tokio::test]
    async fn test_index_clear() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("file1.txt", oid, FileMode::Regular).await.unwrap();
        index.add("file2.txt", oid, FileMode::Regular).await.unwrap();
        
        index.clear().await.unwrap();
        
        let entries = index.list().await.unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[tokio::test]
    async fn test_index_status_modified() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        let new_oid = ObjectId::from_bytes([0x43; 32]);
        
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        let mut scanner = MockWorktreeScanner::new();
        scanner.add_file("file.txt", FileMode::Regular, new_oid);
        
        let status = index.status(&scanner).await.unwrap();
        assert_eq!(status.unstaged.len(), 1);
        match &status.unstaged[0] {
            WorktreeChange::Modified { path, old_oid: o, new_oid: n } => {
                assert_eq!(path, "file.txt");
                assert_eq!(*o, oid);
                assert_eq!(*n, new_oid);
            }
            _ => panic!("Expected Modified"),
        }
    }

    #[tokio::test]
    async fn test_index_status_deleted() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        let scanner = MockWorktreeScanner::new(); // empty worktree
        
        let status = index.status(&scanner).await.unwrap();
        assert_eq!(status.unstaged.len(), 1);
        match &status.unstaged[0] {
            WorktreeChange::Deleted { path, old_oid } => {
                assert_eq!(path, "file.txt");
                assert_eq!(*old_oid, oid);
            }
            _ => panic!("Expected Deleted"),
        }
    }

    #[tokio::test]
    async fn test_index_status_untracked() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("tracked.txt", oid, FileMode::Regular).await.unwrap();
        
        let mut scanner = MockWorktreeScanner::new();
        scanner.add_file("tracked.txt", FileMode::Regular, oid);
        scanner.add_file("untracked.txt", FileMode::Regular, ObjectId::from_bytes([0x43; 32]));
        
        let status = index.status(&scanner).await.unwrap();
        assert_eq!(status.untracked.len(), 1);
        assert_eq!(status.untracked[0], "untracked.txt");
    }

    #[tokio::test]
    async fn test_index_status_type_change() {
        let index = setup_index().await;
        let oid = ObjectId::from_bytes([0x42; 32]);
        
        index.add("file.txt", oid, FileMode::Regular).await.unwrap();
        
        let mut scanner = MockWorktreeScanner::new();
        scanner.add_file("file.txt", FileMode::Executable, oid);
        
        let status = index.status(&scanner).await.unwrap();
        assert_eq!(status.unstaged.len(), 1);
        match &status.unstaged[0] {
            WorktreeChange::TypeChange { path, old_mode, new_mode } => {
                assert_eq!(path, "file.txt");
                assert_eq!(*old_mode, FileMode::Regular);
                assert_eq!(*new_mode, FileMode::Executable);
            }
            _ => panic!("Expected TypeChange"),
        }
    }
}