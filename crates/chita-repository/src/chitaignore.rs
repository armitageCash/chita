//! `.chitaignore` support.
//!
//! Provides gitignore-style pattern matching for Chita repositories.
//! Patterns are loaded from a `.chitaignore` file at the repository root.

use std::path::Path;

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::error::{RepositoryError, Result};

/// Matcher for `.chitaignore` rules.
///
/// Uses gitignore semantics (same pattern rules as traditional `.gitignore`):
/// - blank lines are ignored
/// - `#` starts a comment
/// - `!` negates a pattern
/// - trailing `/` matches directories only
/// - `*`, `?`, and `**` globs are supported
/// - patterns containing `/` (except a trailing one) are anchored to the ignore file location
#[derive(Clone, Debug)]
pub struct ChitaIgnore {
    matcher: Gitignore,
}

impl ChitaIgnore {
    /// Name of the ignore file.
    pub const FILE_NAME: &'static str = ".chitaignore";

    /// Load ignore rules from the repository root.
    ///
    /// If no `.chitaignore` file exists, returns a matcher that ignores nothing.
    pub fn load(repo_root: &Path) -> Result<Self> {
        let mut builder = GitignoreBuilder::new(repo_root);
        let ignore_path = repo_root.join(Self::FILE_NAME);

        if ignore_path.is_file() {
            if let Some(err) = builder.add(&ignore_path) {
                return Err(RepositoryError::InvalidObject {
                    details: format!("failed to parse {}: {err}", ignore_path.display()),
                });
            }
        }

        let matcher = builder.build().map_err(|err| RepositoryError::InvalidObject {
            details: format!("failed to build ignore matcher: {err}"),
        })?;

        Ok(Self { matcher })
    }

    /// Build a matcher from in-memory pattern lines.
    ///
    /// Intended for tests and internal use.
    pub fn from_lines(repo_root: &Path, lines: &[&str]) -> Result<Self> {
        let mut builder = GitignoreBuilder::new(repo_root);
        for line in lines {
            builder
                .add_line(None, line)
                .map_err(|err| RepositoryError::InvalidObject {
                    details: format!("invalid ignore pattern '{line}': {err}"),
                })?;
        }
        let matcher = builder.build().map_err(|err| RepositoryError::InvalidObject {
            details: format!("failed to build ignore matcher: {err}"),
        })?;
        Ok(Self { matcher })
    }

    /// Returns `true` when `path` is ignored by `.chitaignore` rules.
    ///
    /// `path` must be relative to the repository root.
    pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
        self.matcher
            .matched_path_or_any_parents(path, is_dir)
            .is_ignore()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_no_ignore_file_means_nothing_ignored() {
        let dir = tempdir().unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(!ignore.is_ignored(Path::new("file.txt"), false));
        assert!(!ignore.is_ignored(Path::new("node_modules/pkg/index.js"), false));
    }

    #[test]
    fn test_simple_file_pattern() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "*.log\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("debug.log"), false));
        assert!(ignore.is_ignored(Path::new("nested/error.log"), false));
        assert!(!ignore.is_ignored(Path::new("debug.txt"), false));
    }

    #[test]
    fn test_directory_pattern() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "node_modules/\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("node_modules"), true));
        assert!(ignore.is_ignored(Path::new("node_modules/pkg/index.js"), false));
        assert!(!ignore.is_ignored(Path::new("src/node_modules.txt"), false));
    }

    #[test]
    fn test_negation() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "*.log\n!important.log\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("debug.log"), false));
        assert!(!ignore.is_ignored(Path::new("important.log"), false));
    }

    #[test]
    fn test_rooted_pattern() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "/build\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("build"), true));
        assert!(ignore.is_ignored(Path::new("build/output.js"), false));
        assert!(!ignore.is_ignored(Path::new("src/build"), true));
    }

    #[test]
    fn test_double_star_pattern() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "**/temp/\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("temp"), true));
        assert!(ignore.is_ignored(Path::new("a/b/temp"), true));
        assert!(ignore.is_ignored(Path::new("a/b/temp/file.txt"), false));
    }

    #[test]
    fn test_comments_and_blank_lines() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".chitaignore"), "# comment\n\n*.tmp\n").unwrap();
        let ignore = ChitaIgnore::load(dir.path()).unwrap();
        assert!(ignore.is_ignored(Path::new("file.tmp"), false));
        assert!(!ignore.is_ignored(Path::new("file.txt"), false));
    }

    #[test]
    fn test_from_lines() {
        let dir = tempdir().unwrap();
        let ignore = ChitaIgnore::from_lines(dir.path(), &["target/", "*.swp"]).unwrap();
        assert!(ignore.is_ignored(Path::new("target"), true));
        assert!(ignore.is_ignored(Path::new("main.swp"), false));
        assert!(!ignore.is_ignored(Path::new("main.rs"), false));
    }
}
