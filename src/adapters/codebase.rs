//! CodebaseAdapter — scans a git repository and reports file/commit stats.
//!
//! Rust port of `source_adapters/codebase.py`.
//! Uses `git2` (already a workspace dep) to open the repo and walk commits.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const CODE_EXTENSIONS: &[&str] = &[
    ".py", ".js", ".ts", ".java", ".go", ".rb", ".rs", ".c", ".cpp", ".h",
    ".cs", ".swift", ".kt", ".scala", ".sh", ".bash", ".php",
];

pub struct CodebaseAdapter {
    id: String,
    path: String,
}

impl CodebaseAdapter {
    pub fn new(id: impl Into<String>, path: impl Into<String>) -> Self {
        CodebaseAdapter {
            id: id.into(),
            path: path.into(),
        }
    }

    fn unix_now() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
}

#[async_trait]
impl SourceAdapter for CodebaseAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "codebase"
    }

    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let path_str = &self.path;
        let now = Self::unix_now();

        let repo = git2::Repository::open(path_str)
            .map_err(|e| AdapterError::Other(format!("git open: {e}")))?;

        // HEAD commit info.
        let head = repo
            .head()
            .map_err(|e| AdapterError::Other(format!("git head: {e}")))?;
        let head_commit = head
            .peel_to_commit()
            .map_err(|e| AdapterError::Other(format!("peel to commit: {e}")))?;
        let head_sha = head_commit.id().to_string();
        let head_message = head_commit
            .message()
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .to_owned();

        // Count commits on HEAD.
        let mut revwalk = repo
            .revwalk()
            .map_err(|e| AdapterError::Other(format!("revwalk: {e}")))?;
        revwalk
            .push_head()
            .map_err(|e| AdapterError::Other(format!("push head: {e}")))?;
        let commit_count = revwalk.count();

        // Walk work-tree files and count by extension.
        let workdir = repo
            .workdir()
            .ok_or_else(|| AdapterError::Other("bare repo not supported".into()))?;
        let mut file_count: usize = 0;
        let mut lang_counts: HashMap<String, usize> = HashMap::new();
        count_files(workdir, &mut file_count, &mut lang_counts);

        let mut lang_pairs: Vec<(&String, &usize)> = lang_counts.iter().collect();
        lang_pairs.sort_by(|a, b| b.1.cmp(a.1));
        let languages: Vec<String> = lang_pairs.into_iter().map(|(k, _)| k.clone()).collect();

        let event = SourceEvent {
            source_id: self.id().to_owned(),
            kind: "codebase.snapshot".into(),
            payload: json!({
                "path": path_str,
                "head_sha": head_sha,
                "head_message": head_message,
                "commit_count": commit_count,
                "file_count": file_count,
                "languages": languages,
            }),
            at_unix: now,
        };

        Ok(vec![event])
    }
}

/// Recursively count code files under `dir`.
fn count_files(dir: &Path, file_count: &mut usize, lang_counts: &mut HashMap<String, usize>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        // Skip hidden dirs (e.g. .git).
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            count_files(&path, file_count, lang_counts);
        } else if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                let ext_dot = format!(".{ext}");
                if CODE_EXTENSIONS.contains(&ext_dot.as_str()) {
                    *file_count += 1;
                    *lang_counts.entry(ext_dot).or_default() += 1;
                }
            }
        }
    }
}
