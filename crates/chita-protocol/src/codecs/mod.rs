//! Codecs module - serialization formats (CBOR, MessagePack, JSON).

pub mod cbor;
pub mod json;
pub mod msgpack;

pub use cbor::{from_cbor, from_cbor_deterministic, to_cbor, to_cbor_deterministic};
pub use json::{
    deserialize_object_id_hex, deserialize_object_id_vec_hex, from_json, from_json_str,
    serialize_object_id_hex, serialize_object_id_vec_hex, to_json, to_json_pretty,
};
pub use msgpack::{from_msgpack, to_msgpack};

/// Protocol version constant.
pub const PROTOCOL_VERSION: u32 = 1;