//! Private NetBird-overlay networking for CHITA.

mod config;
mod mesh;
pub mod sync;

pub use config::{MeshError, PrivateMeshConfig};
pub use mesh::{MeshBehaviour, MeshBehaviourEvent, PrivateMesh, PrivateMeshSwarm};
pub use sync::{SyncRequest, SyncResponse, WireObject, WirePullRequest, WireRef, SYNC_PROTOCOL};
