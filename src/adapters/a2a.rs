//! A2ASourceAdapter — port of `sources_lib/adapters/a2a.py`.
//!
//! Connects to an A2A (Agent-to-Agent) endpoint and lists tasks via
//! POST `{url}/tasks` with `{"query": "list"}`.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct A2ASourceAdapter {
    id: String,
    url: String,
    client: Client,
}

impl A2ASourceAdapter {
    pub fn new(id: impl Into<String>, url: impl Into<String>) -> Result<Self, AdapterError> {
        let client = Client::builder()
            .user_agent("sources-lib/0.1")
            .build()
            .map_err(|e| AdapterError::Http(e.to_string()))?;
        Ok(A2ASourceAdapter {
            id: id.into(),
            url: url.into(),
            client,
        })
    }

    fn unix_now() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
}

#[async_trait]
impl SourceAdapter for A2ASourceAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "a2a"
    }

    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let endpoint = format!("{}/tasks", self.url.trim_end_matches('/'));

        let resp = self
            .client
            .post(&endpoint)
            .json(&json!({"query": "list"}))
            .send()
            .await
            .map_err(|e| AdapterError::Http(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(AdapterError::Http(format!("HTTP {}", resp.status())));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|e| AdapterError::Http(e.to_string()))?;

        let tasks: Vec<Value> = match body {
            Value::Array(arr) => arr,
            Value::Object(ref obj) => obj
                .get("tasks")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            _ => vec![],
        };

        let now = Self::unix_now();
        let source_id = self.id().to_owned();

        let events = tasks
            .into_iter()
            .map(|task| SourceEvent {
                source_id: source_id.clone(),
                kind: "a2a.task".into(),
                payload: task,
                at_unix: now,
            })
            .collect();

        Ok(events)
    }
}
