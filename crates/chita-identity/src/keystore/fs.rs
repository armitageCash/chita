//! Filesystem keystore implementation using age encryption.

use crate::age_crypto::{decrypt_with_passphrase, encrypt_with_passphrase};
use crate::error::{IdentityError, IdentityResult};
use crate::keypair::PrivateKey;
use crate::keystore::{default_keystore_path, Keystore};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use tokio::fs as tokio_fs;

/// Filesystem-based keystore storing identities at ~/.chita/identities/<name>.key
pub struct FsKeystore {
    path: PathBuf,
}

impl FsKeystore {
    /// Create a new FsKeystore at the given path.
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    /// Create a new FsKeystore at the default location (~/.chita/identities/).
    pub fn default() -> IdentityResult<Self> {
        let path = default_keystore_path()?;
        Ok(Self::new(path))
    }

    /// Get the keystore path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Get the file path for an identity.
    fn identity_path(&self, name: &str) -> PathBuf {
        self.path.join(format!("{}.key", name))
    }

    /// Ensure the keystore directory exists with correct permissions.
    async fn ensure_dir(&self) -> IdentityResult<()> {
        if !self.path.exists() {
            tokio_fs::create_dir_all(&self.path).await
                .map_err(|e| IdentityError::io(&self.path, e))?;
            
            // Set directory permissions to 0o700 on Unix
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = tokio_fs::metadata(&self.path).await
                    .map_err(|e| IdentityError::io(&self.path, e))?
                    .permissions();
                perms.set_mode(0o700);
                tokio_fs::set_permissions(&self.path, perms).await
                    .map_err(|e| IdentityError::io(&self.path, e))?;
            }
        }
        Ok(())
    }

    /// Write file with 0o600 permissions on Unix.
    async fn write_key_file(&self, path: &Path, data: &[u8]) -> IdentityResult<()> {
        // Write to a temporary file first, then rename for atomicity
        let temp_path = path.with_extension("key.tmp");
        
        tokio_fs::write(&temp_path, data).await
            .map_err(|e| IdentityError::io(&temp_path, e))?;
        
        // Set file permissions to 0o600 on Unix
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = tokio_fs::metadata(&temp_path).await
                .map_err(|e| IdentityError::io(&temp_path, e))?
                .permissions();
            perms.set_mode(0o600);
            tokio_fs::set_permissions(&temp_path, perms).await
                .map_err(|e| IdentityError::io(&temp_path, e))?;
        }
        
        // Atomic rename
        tokio_fs::rename(&temp_path, path).await
            .map_err(|e| IdentityError::io(path, e))?;
        
        Ok(())
    }
}

#[async_trait]
impl Keystore for FsKeystore {
    async fn store(&self, name: &str, private_key: &PrivateKey, passphrase: &str) -> IdentityResult<()> {
        self.ensure_dir().await?;
        
        let path = self.identity_path(name);
        
        // Check if already exists
        if path.exists() {
            return Err(IdentityError::already_exists(name));
        }
        
        let private_key_pem = private_key.to_pem()?;
        
        // Encrypt with age + Argon2id
        let encrypted = encrypt_with_passphrase(private_key_pem.as_bytes(), passphrase)?;
        
        // Write to file with 0o600 permissions
        self.write_key_file(&path, &encrypted).await?;
        
        Ok(())
    }

    async fn load(&self, name: &str, passphrase: &str) -> IdentityResult<PrivateKey> {
        let path = self.identity_path(name);
        
        if !path.exists() {
            return Err(IdentityError::not_found(name));
        }
        
        // Read encrypted file
        let encrypted = tokio_fs::read(&path).await
            .map_err(|e| IdentityError::io(&path, e))?;
        
        // Decrypt with age + Argon2id
        let private_key_pem = decrypt_with_passphrase(&encrypted, passphrase)?;
        
        let private_key = PrivateKey::from_pem(&String::from_utf8(private_key_pem)
            .map_err(|_| IdentityError::other("Invalid UTF-8 in decrypted key"))?)?;
        
        Ok(private_key)
    }

    async fn delete(&self, name: &str) -> IdentityResult<()> {
        let path = self.identity_path(name);
        
        if !path.exists() {
            return Err(IdentityError::not_found(name));
        }
        
        tokio_fs::remove_file(&path).await
            .map_err(|e| IdentityError::io(&path, e))?;
        
        Ok(())
    }

    async fn list(&self) -> IdentityResult<Vec<String>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        
        let mut entries = tokio_fs::read_dir(&self.path).await
            .map_err(|e| IdentityError::io(&self.path, e))?;
        
        let mut names = Vec::new();
        while let Some(entry) = entries.next_entry().await
            .map_err(|e| IdentityError::io(&self.path, e))? {
            
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("key") {
                if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
        
        names.sort();
        Ok(names)
    }

    fn exists(&self, name: &str) -> bool {
        self.identity_path(name).exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keypair::PrivateKey;
    use pretty_assertions::assert_eq;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_fs_keystore_store_load() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        let passphrase = "test-passphrase";
        
        // Store
        keystore.store("alice", &private_key, passphrase).await
            .expect("Failed to store identity");
        
        // Load
        let loaded = keystore.load("alice", passphrase).await
            .expect("Failed to load identity");
        
        // Verify keys match
        assert_eq!(private_key.to_bytes(), loaded.to_bytes());
        assert_eq!(private_key.public_key().to_bytes(), loaded.public_key().to_bytes());
    }

    #[tokio::test]
    async fn test_fs_keystore_wrong_passphrase() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        keystore.store("bob", &private_key, "correct-pass").await
            .expect("Failed to store identity");
        
        let result = keystore.load("bob", "wrong-pass").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), IdentityError::DecryptionFailed));
    }

    #[tokio::test]
    async fn test_fs_keystore_not_found() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let result = keystore.load("nonexistent", "pass").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), IdentityError::NotFound { .. }));
    }

    #[tokio::test]
    async fn test_fs_keystore_already_exists() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        keystore.store("charlie", &private_key, "pass").await
            .expect("Failed to store identity");
        
        let result = keystore.store("charlie", &private_key, "pass").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), IdentityError::AlreadyExists { .. }));
    }

    #[tokio::test]
    async fn test_fs_keystore_list() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        keystore.store("alice", &private_key, "pass").await.unwrap();
        keystore.store("bob", &private_key, "pass").await.unwrap();
        keystore.store("charlie", &private_key, "pass").await.unwrap();
        
        let list = keystore.list().await.unwrap();
        assert_eq!(list, vec!["alice", "bob", "charlie"]);
    }

    #[tokio::test]
    async fn test_fs_keystore_exists() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        assert!(!keystore.exists("dave"));
        
        keystore.store("dave", &private_key, "pass").await.unwrap();
        
        assert!(keystore.exists("dave"));
    }

    #[tokio::test]
    async fn test_fs_keystore_delete() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        keystore.store("eve", &private_key, "pass").await.unwrap();
        assert!(keystore.exists("eve"));
        
        keystore.delete("eve").await.unwrap();
        assert!(!keystore.exists("eve"));
        
        let result = keystore.delete("eve").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), IdentityError::NotFound { .. }));
    }

    #[tokio::test]
    async fn test_fs_keystore_file_permissions() {
        let dir = tempdir().expect("Failed to create temp dir");
        let keystore = FsKeystore::new(dir.path());
        
        let private_key = PrivateKey::generate();
        
        keystore.store("frank", &private_key, "pass").await.unwrap();
        
        let path = keystore.identity_path("frank");
        let metadata = std::fs::metadata(&path).expect("Failed to read metadata");
        let _permissions = metadata.permissions();
        
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(permissions.mode() & 0o777, 0o600);
        }
    }

    #[tokio::test]
    async fn test_fs_keystore_default_path() {
        let keystore = FsKeystore::default().expect("Failed to create default keystore");
        assert!(keystore.path().ends_with(".chita/identities"));
    }
}