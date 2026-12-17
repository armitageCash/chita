//! Keystore trait and filesystem implementation.

pub mod fs;

use crate::error::{IdentityError, IdentityResult};
use crate::keypair::PrivateKey;
use async_trait::async_trait;

pub use self::fs::FsKeystore;

#[async_trait]
pub trait Keystore: Send + Sync {
    async fn store(&self, name: &str, private_key: &PrivateKey, passphrase: &str) -> IdentityResult<()>;
    async fn load(&self, name: &str, passphrase: &str) -> IdentityResult<PrivateKey>;
    async fn delete(&self, name: &str) -> IdentityResult<()>;
    async fn list(&self) -> IdentityResult<Vec<String>>;
    fn exists(&self, name: &str) -> bool;
}

pub fn default_keystore_path() -> IdentityResult<std::path::PathBuf> {
    let home = dirs::home_dir()
        .ok_or_else(|| IdentityError::other("Could not determine home directory"))?;
    Ok(home.join(".chita").join("identities"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_default_keystore_path() {
        let path = default_keystore_path().expect("Failed to get default path");
        assert!(path.ends_with(Path::new(".chita").join("identities")));
    }
}