//! chita-protocol - Wire protocol, message types, and serialization for Chita.
//!
//! This crate provides:
//! - Core object types: Commit, Tree, Blob, Tag
//! - Wire protocol messages: Hello, Want, Have, Objects, Request, Response
//! - Serialization codecs: CBOR (deterministic), MessagePack, JSON

pub mod codecs;
pub mod error;
pub mod objects;
pub mod traits;
pub mod wire;

pub use codecs::{from_cbor, from_json, from_msgpack, to_cbor, to_json, to_msgpack, PROTOCOL_VERSION};
pub use error::{Error, Result};
pub use objects::{Blob, Commit, FileMode, Object, ObjectType, Tag, TagType, Tree, TreeEntry};
pub use traits::{DeserializeExt, SerializeExt};
pub use wire::{Have, Hello, Objects, ProtocolMessage, RequestPayload, ResponsePayload, Want};