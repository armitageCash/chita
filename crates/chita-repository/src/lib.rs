//! chita-repository - High-level Git-like repository operations for Chita.
//!
//! This crate provides:
//! - Repository lifecycle: init, open
//! - Working tree management: status, add, remove
//! - Commit creation with cryptographic signatures
//! - Branch and reference management
//! - History traversal with filtering
//! - Diff computation

pub mod add_remove;
pub mod checkout;
pub mod chitaignore;
pub mod commit_builder;
pub mod error;
pub mod hooks;
pub mod log;
pub mod refs;
pub mod repository;
pub mod status;
pub mod tree_builder;

pub use crate::error::{RepositoryError, Result};
pub use crate::repository::{Repository, ResetMode, ResetResult};
pub use crate::commit_builder::CommitBuilder;
pub use crate::status::{StatusEntry, StatusResult, StatusType};
pub use chita_storage::index::{WorktreeChange, WorktreeScanner};
pub use crate::add_remove::{AddOptions, RemoveOptions};
pub use crate::log::{LogOptions, LogWalker};
pub use crate::tree_builder::TreeBuilder;
pub use crate::refs::{BranchInfo, RefManager};
pub use crate::checkout::{checkout, CheckoutOptions, CheckoutResult};
pub use crate::chitaignore::ChitaIgnore;
