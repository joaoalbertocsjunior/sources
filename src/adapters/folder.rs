//! FolderAdapter — recursive scan of a local directory.
//!
//! Rust port of `source_adapters/folder.py`.
//! Unlike DirectoryAdapter (direct children only), FolderAdapter walks the
//! entire subtree and emits one SourceEvent per file found.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use serde_json::json;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct FolderAdapter {
    id: String,
    path: String,
    max_files: usize,
}

impl FolderAdapter {
    pub fn new(id: impl Into<String>, path: impl Into<String>, max_files: usize) -> Self {
        FolderAdapter {
            id: id.into(),
            path: path.into(),
            max_files,
        }
    }

    fn unix_now() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }

    /// Collect all files under `dir` recursively, up to `max`.
    fn walk_dir(
        dir: &Path,
        events: &mut Vec<SourceEvent>,
        max: usize,
        source_id: &str,
        now: f64,
    ) {
        if events.len() >= max {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            if events.len() >= max {
                break;
            }
            let path = entry.path();
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            // Skip symlinks.
            if meta.file_type().is_symlink() {
                continue;
            }
            if path.is_dir() {
                Self::walk_dir(&path, events, max, source_id, now);
            } else if path.is_file() {
                let event = SourceEvent {
                    source_id: source_id.to_owned(),
                    kind: "folder.file".into(),
                    payload: json!({
                        "path": path.display().to_string(),
                        "name": path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        "size_bytes": meta.len(),
                    }),
                    at_unix: now,
                };
                events.push(event);
            }
        }
    }
}

#[async_trait]
impl SourceAdapter for FolderAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "folder"
    }

    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let path = Path::new(&self.path);
        if !path.is_dir() {
            return Err(AdapterError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("not a directory: {}", self.path),
            )));
        }

        let now = Self::unix_now();
        let mut events = Vec::new();
        Self::walk_dir(path, &mut events, self.max_files, self.id(), now);
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn setup_tempdir() -> TempDir {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        std::fs::write(dir.path().join("b.txt"), "world").unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("c.txt"), "nested").unwrap();
        dir
    }

    #[tokio::test]
    async fn sync_walks_recursively() {
        let dir = setup_tempdir();
        let mut adapter = FolderAdapter::new(
            "folder-test",
            dir.path().to_str().unwrap(),
            5000,
        );
        let events = adapter.sync().await.unwrap();
        // Should find a.txt, b.txt, sub/c.txt = 3 files.
        assert_eq!(events.len(), 3, "events: {events:?}");
    }

    #[tokio::test]
    async fn sync_missing_dir_returns_error() {
        let mut adapter = FolderAdapter::new("folder-test", "/nonexistent", 5000);
        let err = adapter.sync().await;
        assert!(matches!(err, Err(AdapterError::Io(_))));
    }

    #[tokio::test]
    async fn sync_respects_max_files() {
        let dir = setup_tempdir();
        let mut adapter = FolderAdapter::new(
            "folder-test",
            dir.path().to_str().unwrap(),
            2,
        );
        let events = adapter.sync().await.unwrap();
        assert!(events.len() <= 2);
    }
}
