//! Configuration types for Chita.
//!
//! This module provides the ChitaConfig struct and related configuration types
//! with TOML serialization support.

use crate::crypto::AuthorInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Main configuration structure for Chita.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChitaConfig {
    /// User identity information
    pub user: AuthorInfo,
    /// Core repository settings
    pub core: CoreConfig,
    /// Storage backend configuration
    pub storage: StorageConfig,
    /// Identity management configuration
    pub identity: IdentityConfig,
    /// Network configuration
    pub network: NetworkConfig,
    /// Merge / branch protection policies
    #[serde(default)]
    pub policies: PolicyConfig,
}

impl Default for ChitaConfig {
    fn default() -> Self {
        Self {
            user: AuthorInfo::default(),
            core: CoreConfig::default(),
            storage: StorageConfig::default(),
            identity: IdentityConfig::default(),
            network: NetworkConfig::default(),
            policies: PolicyConfig::default(),
        }
    }
}

/// Core repository format versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreConfig {
    /// Repository format version
    pub repository_format_version: u32,
    /// Object format version
    pub object_format_version: u32,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            repository_format_version: 1,
            object_format_version: 1,
        }
    }
}

/// Storage backend types.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageBackend {
    /// Filesystem-based storage
    Filesystem,
    /// RocksDB-based storage
    RocksDb,
}

impl Default for StorageBackend {
    fn default() -> Self {
        Self::Filesystem
    }
}

/// Storage configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageConfig {
    /// Storage backend type
    pub backend: StorageBackend,
    /// Path to storage directory
    pub path: PathBuf,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::default(),
            path: PathBuf::from(".chita"),
        }
    }
}

/// Identity configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityConfig {
    /// Default identity name
    pub default_identity: Option<String>,
}

impl Default for IdentityConfig {
    fn default() -> Self {
        Self {
            default_identity: None,
        }
    }
}

/// One-time invite token record (pre-authorization).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteTokenRecord {
    pub token: String,
    pub created_at: String,
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub revoked_at: Option<String>,
    #[serde(default)]
    pub consumed_at: Option<String>,
    #[serde(default)]
    pub consumed_by: Option<String>,
}

/// Network configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkConfig {
    /// Listen address for P2P connections
    pub listen_addr: Option<String>,
    /// Bootstrap peer addresses
    pub bootstrap_peers: Vec<String>,
    /// Allowed libp2p peer IDs for sync (empty = no restriction, backward-compatible)
    #[serde(default)]
    pub allowed_peers: Vec<String>,
    /// Pending one-time invite tokens for peer pre-authorization (legacy plain tokens)
    #[serde(default)]
    pub invite_tokens: Vec<String>,
    /// Invite token records with metadata
    #[serde(default)]
    pub invite_token_records: Vec<InviteTokenRecord>,
    /// Human-friendly aliases for peers (peer_id -> alias)
    #[serde(default)]
    pub peer_aliases: BTreeMap<String, String>,
    /// Node role in the organization (member|coordinator). Coordinator can act as aggregator.
    #[serde(default = "default_node_role")]
    pub role: String,
}

fn default_node_role() -> String { "member".to_string() }

/// Merge and branch protection policies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyConfig {
    /// Branches protected from direct/unreviewed merges
    #[serde(default)]
    pub protected_branches: Vec<String>,
    /// Require at least one approval before merging into protected branches
    #[serde(default = "default_true")]
    pub require_approval: bool,
    /// Minimum approvals required for protected branches
    #[serde(default = "default_min_approvals")]
    pub min_approvals: u32,
}

fn default_true() -> bool { true }
fn default_min_approvals() -> u32 { 1 }

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            protected_branches: vec!["main".to_string()],
            require_approval: true,
            min_approvals: 1,
        }
    }
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            listen_addr: None,
            bootstrap_peers: Vec::new(),
            allowed_peers: Vec::new(),
            invite_tokens: Vec::new(),
            invite_token_records: Vec::new(),
            peer_aliases: BTreeMap::new(),
            role: default_node_role(),
        }
    }
}

impl ChitaConfig {
    /// Serialize to TOML string.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Deserialize from TOML string.
    pub fn from_toml(toml_str: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(toml_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chita_config_default() {
        let config = ChitaConfig::default();
        assert_eq!(config.core.repository_format_version, 1);
        assert_eq!(config.core.object_format_version, 1);
        assert_eq!(config.storage.backend, StorageBackend::Filesystem);
    }

    #[test]
    fn test_chita_config_toml_roundtrip() {
        let config = ChitaConfig::default();
        let toml = config.to_toml().unwrap();
        let parsed = ChitaConfig::from_toml(&toml).unwrap();
        assert_eq!(config, parsed);
    }
}