//! chita-core - Chita distributed VCS crate
//!
//! Core types, traits, and utilities for the Chita distributed version control system.

pub mod config;
pub mod crypto;
pub mod error;
pub mod ids;
pub mod refs;
pub mod traits;

pub use error::{ChitaError, Result};
pub use ids::{BlobId, CommitId, ObjectId, TagId, TreeId};
pub use traits::ObjectKind;