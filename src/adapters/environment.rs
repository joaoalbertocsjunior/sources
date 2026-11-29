//! EnvAdapter — read environment variables filtered by a mandatory prefix.
//!
//! Rust port of `source_adapters/environment_adapter.py`.
//!
//! INVARIANT: `prefix` must be non-empty. An empty prefix would expose the entire
//! environment to callers — this is explicitly rejected with `AdapterError::Other`.
//!
//! Sensitive-looking values (containing "secret", "password", "token", "key",
//! "auth", "credential") are redacted in the returned events.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

const SENSITIVE_PATTERNS: &[&str] = &[
    "secret", "password", "token", "key", "auth", "credential",
];

pub struct EnvAdapter {
    id: String,
    prefix: String,
}

impl EnvAdapter {
    pub fn new(id: impl Into<String>, prefix: impl Into<String>) -> Result<Self, AdapterError> {
        let prefix = prefix.into();
        if prefix.is_empty() {
            return Err(AdapterError::Other(
                "prefix must be non-empty: exposing the full environment is not permitted".into(),
            ));
        }
        Ok(EnvAdapter {
            id: id.into(),
            prefix,
        })
    }

    fn unix_now() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }

    fn is_sensitive(key: &str) -> bool {
        let lower = key.to_lowercase();
        SENSITIVE_PATTERNS.iter().any(|p| lower.contains(p))
    }
}

#[async_trait]
impl SourceAdapter for EnvAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "environment"
    }

    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let now = Self::unix_now();
        let source_id = self.id().to_owned();
        let prefix = &self.prefix;

        let events: Vec<SourceEvent> = std::env::vars()
            .filter(|(k, _)| k.starts_with(prefix.as_str()))
            .map(|(k, v)| {
                let value = if Self::is_sensitive(&k) {
                    "***REDACTED***".to_owned()
                } else {
                    v
                };
                SourceEvent {
                    source_id: source_id.clone(),
                    kind: "environment.var".into(),
                    payload: json!({
                        "name": k,
                        "value": value,
                    }),
                    at_unix: now,
                }
            })
            .collect();

        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_prefix_returns_error() {
        let err = EnvAdapter::new("env-test", "");
        assert!(
            matches!(err, Err(AdapterError::Other(_))),
            "expected Other error, got: {err:?}"
        );
    }

    #[tokio::test]
    async fn sync_with_prefix_returns_matching_vars() {
        std::env::set_var("URACE_TEST_FOO", "bar");
        let mut adapter = EnvAdapter::new("env-test", "URACE_TEST_").unwrap();
        let events = adapter.sync().await.unwrap();
        let found = events.iter().any(|e| {
            e.payload.get("name").and_then(|v| v.as_str()) == Some("URACE_TEST_FOO")
        });
        assert!(found, "expected URACE_TEST_FOO in events: {events:?}");
        std::env::remove_var("URACE_TEST_FOO");
    }

    #[tokio::test]
    async fn sync_redacts_sensitive_vars() {
        std::env::set_var("URACE_TEST_SECRET_KEY", "my-secret");
        let mut adapter = EnvAdapter::new("env-test", "URACE_TEST_").unwrap();
        let events = adapter.sync().await.unwrap();
        for event in &events {
            if event.payload.get("name").and_then(|v| v.as_str()) == Some("URACE_TEST_SECRET_KEY") {
                let val = event.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                assert!(
                    val.contains("REDACTED"),
                    "sensitive var not redacted: {val}"
                );
            }
        }
        std::env::remove_var("URACE_TEST_SECRET_KEY");
    }

    #[tokio::test]
    async fn sync_no_match_returns_empty() {
        let mut adapter = EnvAdapter::new("env-test", "ZZZZZZ_URACE_UNLIKELY_PREFIX_").unwrap();
        let events = adapter.sync().await.unwrap();
        assert!(events.is_empty());
    }
}
