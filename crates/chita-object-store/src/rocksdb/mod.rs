//! RocksDB-backed object store implementation.
//! 
//! Feature-gated behind the "rocksdb" feature flag.
//! Uses 4 column families: objects, indexes, refs, config.

#[cfg(feature = "rocksdb")]
use crate::{ObjectId, ObjectKind, ObjectStore, Result};
#[cfg(feature = "rocksdb")]
use chita_core::error::ChitaError;
#[cfg(feature = "rocksdb")]
use rocksdb::{Options, DB, ColumnFamilyDescriptor, WriteBatch, IteratorMode, DBCompressionType};
#[cfg(feature = "rocksdb")]
use std::path::Path;
#[cfg(feature = "rocksdb")]
use std::sync::Arc;
#[cfg(feature = "rocksdb")]
use async_trait::async_trait;

/// Column family names
const CF_OBJECTS: &str = "objects";
const CF_INDEXES: &str = "indexes";
const CF_REFS: &str = "refs";
const CF_CONFIG: &str = "config";

/// All column families
const ALL_CFS: &[&str] = &[CF_OBJECTS, CF_INDEXES, CF_REFS, CF_CONFIG];

/// RocksDB-backed object store.
#[cfg(feature = "rocksdb")]
pub struct RocksDbObjectStore {
    db: Arc<DB>,
}

#[cfg(feature = "rocksdb")]
impl RocksDbObjectStore {
    /// Open or create a RocksDB object store at the given path.
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        
        // Configure column families
        let cfs = ALL_CFS.iter().map(|name| {
            ColumnFamilyDescriptor::new(*name, Options::default())
        }).collect::<Vec<_>>();
        
        // Open database with column families
        let mut opts = Options::default();
        opts.create_if_missing(true);
        opts.create_missing_column_families(true);
        
        // Set compression
        opts.set_compression_type(DBCompressionType::Zstd);
        
        let db = DB::open_cf_descriptors(&opts, path, cfs)
            .map_err(|e| ChitaError::StorageError(format!("Failed to open RocksDB: {}", e)))?;
        
        Ok(Self { db: Arc::new(db) })
    }
    
    /// Get a reference to the underlying database (for advanced operations).
    pub fn db(&self) -> &DB {
        &self.db
    }
    
    /// Get the column family handle for objects.
    fn objects_cf(&self) -> Result<rocksdb::BoundColumnFamily<'_>> {
        self.db.cf_handle(CF_OBJECTS)
            .ok_or_else(|| ChitaError::StorageError("objects column family not found".into()))
    }
    
    /// Get the column family handle for indexes.
    fn indexes_cf(&self) -> Result<rocksdb::BoundColumnFamily<'_>> {
        self.db.cf_handle(CF_INDEXES)
            .ok_or_else(|| ChitaError::StorageError("indexes column family not found".into()))
    }
    
    /// Get the column family handle for refs.
    fn refs_cf(&self) -> Result<rocksdb::BoundColumnFamily<'_>> {
        self.db.cf_handle(CF_REFS)
            .ok_or_else(|| ChitaError::StorageError("refs column family not found".into()))
    }
    
    /// Get the column family handle for config.
    fn config_cf(&self) -> Result<rocksdb::BoundColumnFamily<'_>> {
        self.db.cf_handle(CF_CONFIG)
            .ok_or_else(|| ChitaError::StorageError("config column family not found".into()))
    }
    
    /// Encode ObjectId as bytes for storage.
    fn encode_id(id: &ObjectId) -> Vec<u8> {
        id.as_bytes().to_vec()
    }
    
    /// Decode ObjectId from bytes.
    fn decode_id(bytes: &[u8]) -> Result<ObjectId> {
        if bytes.len() != 32 {
            return Err(ChitaError::InvalidObject("Invalid ObjectId length".into()));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(bytes);
        Ok(ObjectId(arr))
    }
}

#[cfg(feature = "rocksdb")]
#[async_trait]
impl ObjectStore for RocksDbObjectStore {
    async fn put(&self, kind: ObjectKind, data: &[u8]) -> Result<ObjectId> {
        let id = crate::compute_object_id(kind, data);
        let key = Self::encode_id(&id);
        
        // Store with kind prefix for organization
        let mut value = Vec::with_capacity(1 + data.len());
        value.push(kind as u8);
        value.extend_from_slice(data);
        
        self.db.put_cf(self.objects_cf()?, &key, &value)
            .map_err(|e| ChitaError::StorageError(format!("RocksDB put failed: {}", e)))?;
        
        Ok(id)
    }
    
    async fn get(&self, id: &ObjectId) -> Result<Option<Vec<u8>>> {
        let key = Self::encode_id(id);
        
        let value = self.db.get_cf(self.objects_cf()?, &key)
            .map_err(|e| ChitaError::StorageError(format!("RocksDB get failed: {}", e)))?;
        
        match value {
            Some(data) => {
                // Skip the kind byte
                if data.len() > 1 {
                    Ok(Some(data[1..].to_vec()))
                } else {
                    Ok(Some(Vec::new()))
                }
            }
            None => Ok(None),
        }
    }
    
    async fn has(&self, id: &ObjectId) -> Result<bool> {
        let key = Self::encode_id(id);
        let exists = self.db.get_cf(self.objects_cf()?, &key)
            .map_err(|e| ChitaError::StorageError(format!("RocksDB has failed: {}", e)))?
            .is_some();
        Ok(exists)
    }
    
    async fn delete(&self, id: &ObjectId) -> Result<()> {
        let key = Self::encode_id(id);
        self.db.delete_cf(self.objects_cf()?, &key)
            .map_err(|e| ChitaError::StorageError(format!("RocksDB delete failed: {}", e)))?;
        Ok(())
    }
    
    async fn list(&self, prefix: &[u8]) -> Result<Vec<ObjectId>> {
        let mut results = Vec::new();
        let iter = self.db.iterator_cf(self.objects_cf()?, IteratorMode::Start);
        
        for item in iter {
            let (key, _) = item.map_err(|e| ChitaError::StorageError(format!("RocksDB iteration failed: {}", e)))?;
            if key.starts_with(prefix) {
                if let Ok(id) = Self::decode_id(&key) {
                    results.push(id);
                }
            }
        }
        
        Ok(results)
    }
}

#[cfg(feature = "rocksdb")]
impl RocksDbObjectStore {
    /// Store a reference (branch/tag) name to commit mapping.
    pub async fn set_ref(&self, name: &str, commit_id: ObjectId) -> Result<()> {
        let cf = self.refs_cf()?;
        self.db.put_cf(cf, name.as_bytes(), &Self::encode_id(&commit_id))
            .map_err(|e| ChitaError::StorageError(format!("RocksDB set_ref failed: {}", e)))?;
        Ok(())
    }
    
    /// Get a reference target.
    pub async fn get_ref(&self, name: &str) -> Result<Option<ObjectId>> {
        let cf = self.refs_cf()?;
        let value = self.db.get_cf(cf, name.as_bytes())
            .map_err(|e| ChitaError::StorageError(format!("RocksDB get_ref failed: {}", e)))?;
        
        value.map(|v| Self::decode_id(&v)).transpose()
    }
    
    /// Delete a reference.
    pub async fn delete_ref(&self, name: &str) -> Result<()> {
        let cf = self.refs_cf()?;
        self.db.delete_cf(cf, name.as_bytes())
            .map_err(|e| ChitaError::StorageError(format!("RocksDB delete_ref failed: {}", e)))?;
        Ok(())
    }
    
    /// List all references with given prefix.
    pub async fn list_refs(&self, prefix: &str) -> Result<Vec<(String, ObjectId)>> {
        let cf = self.refs_cf()?;
        let mut results = Vec::new();
        
        let iter = self.db.iterator_cf(cf, IteratorMode::Start);
        for item in iter {
            let (key, value) = item.map_err(|e| ChitaError::StorageError(format!("RocksDB ref iteration failed: {}", e)))?;
            let name = String::from_utf8(key.to_vec())
                .map_err(|e| ChitaError::StorageError(format!("Invalid UTF-8 in ref name: {}", e)))?;
            
            if name.starts_with(prefix) {
                let id = Self::decode_id(&value)?;
                results.push((name, id));
            }
        }
        
        Ok(results)
    }
    
    /// Store a config key-value pair.
    pub async fn set_config(&self, key: &str, value: &str) -> Result<()> {
        let cf = self.config_cf()?;
        self.db.put_cf(cf, key.as_bytes(), value.as_bytes())
            .map_err(|e| ChitaError::StorageError(format!("RocksDB set_config failed: {}", e)))?;
        Ok(())
    }
    
    /// Get a config value.
    pub async fn get_config(&self, key: &str) -> Result<Option<String>> {
        let cf = self.config_cf()?;
        let value = self.db.get_cf(cf, key.as_bytes())
            .map_err(|e| ChitaError::StorageError(format!("RocksDB get_config failed: {}", e)))?;
        
        value.map(|v| String::from_utf8(v.to_vec())
            .map_err(|e| ChitaError::StorageError(format!("Invalid UTF-8 in config: {}", e))))
            .transpose()
    }
    
    /// Write a batch of operations atomically.
    pub async fn write_batch(&self, batch: WriteBatch) -> Result<()> {
        self.db.write(batch)
            .map_err(|e| ChitaError::StorageError(format!("RocksDB write_batch failed: {}", e)))?;
        Ok(())
    }
    
    /// Get database statistics.
    pub fn stats(&self) -> String {
        let mut stats = String::new();
        for cf_name in ALL_CFS {
            if let Some(cf) = self.db.cf_handle(cf_name) {
                if let Some(s) = self.db.property_value_cf(cf, "rocksdb.estimate-num-keys") {
                    stats.push_str(&format!("{}: {} keys\n", cf_name, s));
                }
            }
        }
        stats
    }
}

#[cfg(feature = "rocksdb")]
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    
    #[tokio::test]
    async fn test_rocksdb_object_store_basic() {
        let temp_dir = tempdir().unwrap();
        let store = RocksDbObjectStore::new(temp_dir.path()).unwrap();
        
        // Put an object
        let data = b"test content";
        let id = store.put(ObjectKind::Blob, data).await.unwrap();
        
        // Get it back
        let retrieved = store.get(&id).await.unwrap().unwrap();
        assert_eq!(retrieved, data);
        
        // Check has
        assert!(store.has(&id).await.unwrap());
        
        // List
        let objects = store.list(&[]).await.unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0], id);
    }
    
    #[tokio::test]
    async fn test_rocksdb_refs() {
        let temp_dir = tempdir().unwrap();
        let store = RocksDbObjectStore::new(temp_dir.path()).unwrap();
        
        let id = ObjectId::from_data(b"commit data");
        
        // Set ref
        store.set_ref("refs/heads/main", id).await.unwrap();
        
        // Get ref
        let retrieved = store.get_ref("refs/heads/main").await.unwrap().unwrap();
        assert_eq!(retrieved, id);
        
        // List refs
        let refs = store.list_refs("refs/heads/").await.unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].0, "refs/heads/main");
        
        // Delete ref
        store.delete_ref("refs/heads/main").await.unwrap();
        let retrieved = store.get_ref("refs/heads/main").await.unwrap();
        assert!(retrieved.is_none());
    }
    
    #[tokio::test]
    async fn test_rocksdb_config() {
        let temp_dir = tempdir().unwrap();
        let store = RocksDbObjectStore::new(temp_dir.path()).unwrap();
        
        store.set_config("user.name", "Alice").await.unwrap();
        store.set_config("user.email", "alice@example.com").await.unwrap();
        
        let name = store.get_config("user.name").await.unwrap().unwrap();
        assert_eq!(name, "Alice");
        
        let email = store.get_config("user.email").await.unwrap().unwrap();
        assert_eq!(email, "alice@example.com");
    }
    
    #[tokio::test]
    async fn test_rocksdb_write_batch() {
        let temp_dir = tempdir().unwrap();
        let store = RocksDbObjectStore::new(temp_dir.path()).unwrap();
        
        let mut batch = WriteBatch::default();
        
        let id1 = ObjectId::from_data(b"data1");
        let id2 = ObjectId::from_data(b"data2");
        
        let key1 = RocksDbObjectStore::encode_id(&id1);
        let key2 = RocksDbObjectStore::encode_id(&id2);
        
        batch.put_cf(store.objects_cf().unwrap(), &key1, b"data1");
        batch.put_cf(store.objects_cf().unwrap(), &key2, b"data2");
        
        store.write_batch(batch).await.unwrap();
        
        assert!(store.has(&id1).await.unwrap());
        assert!(store.has(&id2).await.unwrap());
    }
}