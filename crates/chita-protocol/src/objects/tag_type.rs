//! Tag type enum for annotated vs lightweight tags.

use serde::{Deserialize, Serialize};

/// Type of tag: lightweight (just a reference) or annotated (with tagger, message, signature).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagType {
    /// Lightweight tag - just a reference to an object
    Lightweight,
    /// Annotated tag - includes tagger info, message, and optional signature
    Annotated,
}

impl Default for TagType {
    fn default() -> Self {
        TagType::Lightweight
    }
}

impl fmt::Display for TagType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TagType::Lightweight => write!(f, "lightweight"),
            TagType::Annotated => write!(f, "annotated"),
        }
    }
}

use std::fmt;