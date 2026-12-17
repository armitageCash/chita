//! Sharded directory layout for filesystem object store.

use std::path::PathBuf;
use chita_core::ids::ObjectId;
use chita_core::traits::ObjectKind;

/// Get the sharded path for an object: root/kind/ab/cdef...
/// where ab is the first 2 hex chars and cdef... is the remaining 30 chars.
pub fn object_path(root: &PathBuf, kind: ObjectKind, id: &ObjectId) -> PathBuf {
    let id_hex = id.to_hex();
    let shard = &id_hex[..2];
    let rest = &id_hex[2..];
    root.join(kind.as_str()).join(shard).join(rest)
}

/// Get the directory for a specific kind and shard prefix.
pub fn shard_dir(root: &PathBuf, kind: ObjectKind, shard: &str) -> PathBuf {
    root.join(kind.as_str()).join(shard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chita_core::traits::ObjectKind;

    #[test]
    fn test_object_path_sharding() {
        let root = PathBuf::from("/test/root");
        let id = ObjectId::from_bytes([0xab; 32]);
        
        let path = object_path(&root, ObjectKind::Blob, &id);
        let id_hex = id.to_hex();
        
        assert_eq!(path, PathBuf::from("/test/root/blob").join(&id_hex[..2]).join(&id_hex[2..]));
    }

    #[test]
    fn test_shard_dir() {
        let root = PathBuf::from("/test/root");
        let dir = shard_dir(&root, ObjectKind::Commit, "ab");
        
        assert_eq!(dir, PathBuf::from("/test/root/commit/ab"));
    }
}