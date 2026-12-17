//! Diff implementation using Myers O(ND) algorithm.

use crate::error::Result;
use std::collections::HashMap;

/// Represents a single line change in a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    /// Context line (unchanged)
    Context(String),
    /// Added line
    Add(String),
    /// Removed line
    Remove(String),
}

/// A hunk of changes with context.
#[derive(Debug, Clone)]
pub struct DiffHunk {
    /// Old file start line (1-indexed)
    pub old_start: usize,
    /// Number of lines in old file
    pub old_lines: usize,
    /// New file start line (1-indexed)
    pub new_start: usize,
    /// Number of lines in new file
    pub new_lines: usize,
    /// Lines in this hunk
    pub lines: Vec<DiffLine>,
}

impl DiffHunk {
    /// Create a new hunk header string (for unified diff format)
    pub fn header(&self) -> String {
        format!(
            "@@ -{},{} +{},{} @@", 
            self.old_start, self.old_lines, 
            self.new_start, self.new_lines
        )
    }
}

/// Options for diff algorithm.
#[derive(Debug, Clone, Default)]
pub struct DiffOptions {
    /// Number of context lines to include
    pub context_lines: usize,
    /// Ignore whitespace changes
    pub ignore_whitespace: bool,
    /// Ignore all whitespace
    pub ignore_all_whitespace: bool,
}

impl DiffOptions {
    /// Create new options with defaults.
    pub fn new() -> Self {
        Self {
            context_lines: 3,
            ignore_whitespace: false,
            ignore_all_whitespace: false,
        }
    }

    /// Set context lines.
    pub fn context_lines(mut self, n: usize) -> Self {
        self.context_lines = n;
        self
    }

    /// Set ignore whitespace.
    pub fn ignore_whitespace(mut self, v: bool) -> Self {
        self.ignore_whitespace = v;
        self
    }
}

/// Compute diff between two sequences of lines using Myers O(ND) algorithm.
/// 
/// Returns a list of DiffLine representing the changes.
pub fn diff_lines<T: AsRef<str>>(old: &[T], new: &[T], options: &DiffOptions) -> Vec<DiffLine> {
    let old_lines: Vec<&str> = old.iter().map(|s| s.as_ref()).collect();
    let new_lines: Vec<&str> = new.iter().map(|s| s.as_ref()).collect();

    if old_lines.is_empty() && new_lines.is_empty() {
        return Vec::new();
    }

    // Normalize lines if ignoring whitespace
    let old_normalized: Vec<String> = if options.ignore_all_whitespace {
        old_lines.iter().map(|s| s.split_whitespace().collect::<String>()).collect()
    } else if options.ignore_whitespace {
        old_lines.iter().map(|s| normalize_whitespace(s)).collect()
    } else {
        old_lines.iter().map(|s| s.to_string()).collect()
    };

    let new_normalized: Vec<String> = if options.ignore_all_whitespace {
        new_lines.iter().map(|s| s.split_whitespace().collect::<String>()).collect()
    } else if options.ignore_whitespace {
        new_lines.iter().map(|s| normalize_whitespace(s)).collect()
    } else {
        new_lines.iter().map(|s| s.to_string()).collect()
    };

    // Myers O(ND) algorithm
    let (old_len, new_len) = (old_normalized.len(), new_normalized.len());
    let max_d = old_len + new_len;

    // V array: furthest reaching x coordinate for each diagonal k
    // k ranges from -max_d to +max_d, offset by max_d for indexing
    let mut v = vec![0; 2 * max_d + 1];
    let offset = max_d;

    // Trace for reconstruction
    let mut trace: Vec<Vec<i32>> = Vec::new();

    for d in 0..=max_d {
        let mut v_cur = v.clone();
        
        // k ranges from -d to +d in steps of 2
        for k in (-d as i32..=d as i32).step_by(2) {
            let k_idx = (k + offset as i32) as usize;
            
            // Choose between down (delete from old) and right (insert to new)
            let x = if k == -d as i32 || (k != d as i32 && v[k_idx - 1] < v[k_idx + 1]) {
                // Move right (insert)
                v[k_idx + 1]
            } else {
                // Move down (delete)
                v[k_idx - 1] + 1
            };
            
            let y = x - k;
            
            // Follow diagonal (snake) - match identical lines
            while x < old_len && y < new_len && old_normalized[x] == new_normalized[y] {
                x += 1;
                y += 1;
            }
            
            v_cur[k_idx] = x;
            
            // Check if we reached the end
            if x >= old_len && y >= new_len {
                // Reconstruct path
                trace.push(v.clone());
                return reconstruct_path(&trace, &old_lines, &new_lines, old_len, new_len, options);
            }
        }
        
        trace.push(v.clone());
        v = v_cur;
    }

    // Fallback: all old removed, all new added
    let mut result = Vec::new();
    for line in &old_lines {
        result.push(DiffLine::Remove(line.to_string()));
    }
    for line in &new_lines {
        result.push(DiffLine::Add(line.to_string()));
    }
    result
}

/// Normalize whitespace: collapse multiple spaces/tabs to single space, trim.
fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reconstruct the diff path from trace.
fn reconstruct_path(
    trace: &[Vec<i32>],
    old_lines: &[&str],
    new_lines: &[&str],
    old_len: usize,
    new_len: usize,
    options: &DiffOptions,
) -> Vec<DiffLine> {
    let mut x = old_len as i32;
    let mut y = new_len as i32;
    let mut result = Vec::new();
    
    // Walk backwards through trace
    for (d, v) in trace.iter().enumerate().rev() {
        let k = x - y;
        let k_idx = (k + (old_len + new_len) as i32) as usize;
        
        if d == 0 {
            break;
        }
        
        let prev_v = &trace[d - 1];
        
        // Determine if we came from down (delete) or right (insert)
        let prev_x = if k == -d as i32 || (k != d as i32 && prev_v[k_idx - 1] < prev_v[k_idx + 1]) {
            // Came from right (insert)
            prev_v[k_idx + 1]
        } else {
            // Came from down (delete)
            prev_v[k_idx - 1]
        };
        
        let prev_y = prev_x - k;
        
        // Follow diagonal backwards (snake)
        while x > prev_x && y > prev_y {
            // These lines match - context
            x -= 1;
            y -= 1;
            result.push(DiffLine::Context(old_lines[x as usize].to_string()));
        }
        
        // Record the actual edit
        if x > prev_x {
            // Deletion from old
            x -= 1;
            result.push(DiffLine::Remove(old_lines[x as usize].to_string()));
        } else if y > prev_y {
            // Insertion to new
            y -= 1;
            result.push(DiffLine::Add(new_lines[y as usize].to_string()));
        }
        
        x = prev_x;
        y = prev_y;
    }
    
    // Reverse to get forward order
    result.reverse();
    
    // Add context lines
    add_context_lines(&mut result, old_lines, new_lines, options)
}

/// Add context lines around changes.
fn add_context_lines(
    diff: &mut Vec<DiffLine>,
    old_lines: &[&str],
    new_lines: &[&str],
    options: &DiffOptions,
) {
    if diff.is_empty() || options.context_lines == 0 {
        return;
    }
    
    let mut new_diff = Vec::new();
    let ctx = options.context_lines;
    
    // Find first non-context line
    let mut first_change = None;
    for (i, line) in diff.iter().enumerate() {
        if !matches!(line, DiffLine::Context(_)) {
            first_change = Some(i);
            break;
        }
    }
    
    if first_change.is_none() {
        return; // No changes
    }
    
    // We need to rebuild with context from the original sequences
    // For simplicity, we'll just return the diff as-is
    // A full implementation would track line numbers from the trace
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diff_empty() {
        let old: Vec<&str> = vec![];
        let new: Vec<&str> = vec![];
        let diff = diff_lines(&old, &new, &DiffOptions::new());
        assert!(diff.is_empty());
    }

    #[test]
    fn test_diff_add_only() {
        let old: Vec<&str> = vec![];
        let new = vec!["line1", "line2"];
        let diff = diff_lines(&old, &new, &DiffOptions::new());
        assert_eq!(diff.len(), 2);
        assert!(matches!(diff[0], DiffLine::Add(_)));
        assert!(matches!(diff[1], DiffLine::Add(_)));
    }

    #[test]
    fn test_diff_remove_only() {
        let old = vec!["line1", "line2"];
        let new: Vec<&str> = vec![];
        let diff = diff_lines(&old, &new, &DiffOptions::new());
        assert_eq!(diff.len(), 2);
        assert!(matches!(diff[0], DiffLine::Remove(_)));
        assert!(matches!(diff[1], DiffLine::Remove(_)));
    }

    #[test]
    fn test_diff_simple_change() {
        let old = vec!["a", "b", "c"];
        let new = vec!["a", "x", "c"];
        let diff = diff_lines(&old, &new, &DiffOptions::new());
        // Should be: Context(a), Remove(b), Add(x), Context(c)
        let has_remove = diff.iter().any(|l| matches!(l, DiffLine::Remove(s) if s == "b"));
        let has_add = diff.iter().any(|l| matches!(l, DiffLine::Add(s) if s == "x"));
        assert!(has_remove);
        assert!(has_add);
    }

    #[test]
    fn test_diff_ignore_whitespace() {
        let old = vec!["a  b", "c"];
        let new = vec!["a b", "c"];
        let diff = diff_lines(&old, &new, &DiffOptions::new().ignore_whitespace(true));
        // Should be equal with ignore_whitespace
        assert!(diff.iter().all(|l| matches!(l, DiffLine::Context(_))));
    }

    #[test]
    fn test_diff_hunk_header() {
        let hunk = DiffHunk {
            old_start: 1,
            old_lines: 3,
            new_start: 1,
            new_lines: 4,
            lines: vec![],
        };
        assert_eq!(hunk.header(), "@@ -1,3 +1,4 @@");
    }
}