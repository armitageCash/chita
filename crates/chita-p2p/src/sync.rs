use serde::{Deserialize, Serialize};

pub const SYNC_PROTOCOL: &str = "/chita/sync/1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireRef {
    pub name: String,
    pub target_hex: String,
    pub symbolic: bool,
    pub symbolic_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireObject {
    pub id_hex: String,
    pub kind: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WirePullRequest {
    pub id: String,
    pub json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireIssue {
    pub id: String,
    pub json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SyncRequest {
    Hello { token: Option<String> },
    ListRefs,
    GetObject { id_hex: String },
    ListPullRequests,
    GetPullRequest { id: String },
    ListIssues,
    GetIssue { id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SyncResponse {
    HelloOk { peer_id: Option<String> },
    HelloDenied(String),
    Refs(Vec<WireRef>),
    Object(Option<WireObject>),
    PullRequests(Vec<String>),
    PullRequest(Option<WirePullRequest>),
    Issues(Vec<String>),
    Issue(Option<WireIssue>),
    Error(String),
}
