//! Builds nested protocol trees from staged index entries.

use chita_core::ids::{ObjectId, TreeId};
use chita_core::traits::{ObjectKind, Storage};
use chita_protocol::objects::{FileMode, Tree, TreeEntry};
use std::collections::BTreeMap;

use crate::error::{RepositoryError, Result};

#[derive(Default)]
pub struct TreeBuilder {
    entries: Vec<(String, ObjectId, u32)>,
}

#[derive(Default)]
struct Directory {
    entries: BTreeMap<String, Entry>,
}

enum Entry {
    File(ObjectId, FileMode),
    Directory(Directory),
}

impl TreeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_entry(&mut self, path: String, object_id: ObjectId, mode: u32) {
        self.entries.push((path, object_id, mode));
    }

    pub async fn build(self, storage: &dyn Storage) -> Result<TreeId> {
        let mut root = Directory::default();
        for (path, object_id, mode) in self.entries {
            let parts: Vec<_> = path.split('/').collect();
            if parts.iter().any(|part| part.is_empty()) {
                return Err(RepositoryError::InvalidObject {
                    details: format!("invalid tree path: {path}"),
                });
            }
            insert_entry(&mut root, &parts, object_id, FileMode::from(mode))?;
        }
        store_directory(root, storage).await
    }
}

fn insert_entry(
    directory: &mut Directory,
    parts: &[&str],
    object_id: ObjectId,
    mode: FileMode,
) -> Result<()> {
    let (name, rest) = parts.split_first().ok_or_else(|| RepositoryError::InvalidObject {
        details: "tree entry path cannot be empty".to_string(),
    })?;

    if rest.is_empty() {
        if directory.entries.contains_key(*name) {
            return Err(RepositoryError::InvalidObject {
                details: format!("duplicate or conflicting tree path: {name}"),
            });
        }
        directory
            .entries
            .insert((*name).to_string(), Entry::File(object_id, mode));
        return Ok(());
    }

    let child = directory
        .entries
        .entry((*name).to_string())
        .or_insert_with(|| Entry::Directory(Directory::default()));
    match child {
        Entry::Directory(child) => insert_entry(child, rest, object_id, mode),
        Entry::File(_, _) => Err(RepositoryError::InvalidObject {
            details: format!("tree path conflicts with file: {name}"),
        }),
    }
}

fn store_directory<'a>(
    directory: Directory,
    storage: &'a dyn Storage,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<TreeId>> + Send + 'a>> {
    Box::pin(async move {
        let mut tree_entries = Vec::with_capacity(directory.entries.len());
        for (name, entry) in directory.entries {
            let (object_id, mode) = match entry {
                Entry::File(object_id, mode) => (object_id, mode),
                Entry::Directory(child) => {
                    (store_directory(child, storage).await?.into(), FileMode::Directory)
                }
            };
            let tree_entry = TreeEntry::new(mode, name.clone(), object_id).map_err(|error| {
                RepositoryError::InvalidObject {
                    details: error.to_string(),
                }
            })?;
            tree_entries.push(tree_entry);
        }

        let tree = Tree::new(tree_entries);
        let data = chita_protocol::to_cbor(&tree).map_err(|error| RepositoryError::InvalidObject {
            details: error.to_string(),
        })?;
        let object_id = storage.object_store().put(ObjectKind::Tree, &data).await?;
        Ok(TreeId::from(object_id))
    })
}
