//! File mode enum for tree entries.

use serde::{Deserialize, Serialize};
use std::fmt;

/// File mode as used in Git tree entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum FileMode {
    /// Regular file (0o100644)
    Regular = 0o100644,
    /// Executable file (0o100755)
    Executable = 0o100755,
    /// Symbolic link (0o120000)
    Symlink = 0o120000,
    /// Directory (0o040000)
    Directory = 0o040000,
    /// Git submodule (0o160000)
    Submodule = 0o160000,
}

impl FileMode {
    /// Get the raw octal value.
    pub fn as_octal(&self) -> u32 {
        *self as u32
    }
}

impl From<u32> for FileMode {
    fn from(value: u32) -> Self {
        match value {
            0o100644 => FileMode::Regular,
            0o100755 => FileMode::Executable,
            0o120000 => FileMode::Symlink,
            0o040000 => FileMode::Directory,
            0o160000 => FileMode::Submodule,
            _ => FileMode::Regular, // Default fallback
        }
    }
}

impl fmt::Display for FileMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:06o}", self.as_octal())
    }
}