//! ProtocolMessage - the main wire protocol message enum.

use crate::error::Result;
use crate::wire::{Have, Hello, Objects, RequestPayload, ResponsePayload, Want};
use chita_core::ids::ObjectId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Main protocol message enum for P2P communication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ProtocolMessage {
    /// Protocol handshake
    Hello(Hello),
    /// Request objects
    Want(Want),
    /// Advertise available objects
    Have(Have),
    /// Transfer objects
    Objects(Objects),
    /// Request with payload
    Request {
        /// Unique request ID for matching responses
        request_id: u64,
        /// Request payload
        payload: RequestPayload,
    },
    /// Response to a request
    Response {
        /// Request ID this responds to
        request_id: u64,
        /// Response payload
        payload: ResponsePayload,
    },
}

impl ProtocolMessage {
    /// Create a Hello message.
    pub fn hello(version: u32, peer_id: chita_core::crypto::PeerId, capabilities: Vec<String>) -> Self {
        ProtocolMessage::Hello(Hello::new(version, peer_id, capabilities))
    }

    /// Create a Want message.
    pub fn want(object_ids: Vec<ObjectId>) -> Self {
        ProtocolMessage::Want(Want::new(object_ids))
    }

    /// Create a Have message.
    pub fn have(object_ids: Vec<ObjectId>) -> Self {
        ProtocolMessage::Have(Have::new(object_ids))
    }

    /// Create an Objects message.
    pub fn objects(objects: Vec<crate::objects::Object>) -> Self {
        ProtocolMessage::Objects(Objects::new(objects))
    }

    /// Create a Request message.
    pub fn request(request_id: u64, payload: RequestPayload) -> Self {
        ProtocolMessage::Request { request_id, payload }
    }

    /// Create a Response message.
    pub fn response(request_id: u64, payload: ResponsePayload) -> Self {
        ProtocolMessage::Response { request_id, payload }
    }

    /// Validate the protocol message.
    pub fn validate(&self) -> Result<()> {
        match self {
            ProtocolMessage::Hello(h) => h.validate(),
            ProtocolMessage::Want(w) => w.validate(),
            ProtocolMessage::Have(h) => h.validate(),
            ProtocolMessage::Objects(o) => o.validate(),
            ProtocolMessage::Request { request_id: _, payload } => payload.validate(),
            ProtocolMessage::Response { request_id: _, payload } => payload.validate(),
        }
    }

    /// Get the message type as a string.
    pub fn message_type(&self) -> &'static str {
        match self {
            ProtocolMessage::Hello(_) => "Hello",
            ProtocolMessage::Want(_) => "Want",
            ProtocolMessage::Have(_) => "Have",
            ProtocolMessage::Objects(_) => "Objects",
            ProtocolMessage::Request { .. } => "Request",
            ProtocolMessage::Response { .. } => "Response",
        }
    }
}

impl fmt::Display for ProtocolMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolMessage::Hello(h) => write!(f, "{}", h),
            ProtocolMessage::Want(w) => write!(f, "{}", w),
            ProtocolMessage::Have(h) => write!(f, "{}", h),
            ProtocolMessage::Objects(o) => write!(f, "{}", o),
            ProtocolMessage::Request { request_id, payload } => {
                write!(f, "Request(id={}, {})", request_id, payload)
            }
            ProtocolMessage::Response { request_id, payload } => {
                write!(f, "Response(id={}, {})", request_id, payload)
            }
        }
    }
}