//! MetricAdapter — collects numeric metrics as SourceEvent rows.
//!
//! Rust port of `source_adapters/metric_adapter.py`.
//! The metric value is supplied externally via config at construction time.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct MetricAdapter {
    id: String,
    metric_name: String,
    direction: String,
    /// Single scalar value (optional).
    value: Option<f64>,
    /// Time-series values (optional — takes precedence over `value`).
    values: Option<Vec<Value>>,
}

impl MetricAdapter {
    pub fn new_scalar(
        id: impl Into<String>,
        metric_name: impl Into<String>,
        direction: impl Into<String>,
        value: Option<f64>,
    ) -> Self {
        MetricAdapter {
            id: id.into(),
            metric_name: metric_name.into(),
            direction: direction.into(),
            value,
            values: None,
        }
    }

    pub fn new_series(
        id: impl Into<String>,
        metric_name: impl Into<String>,
        direction: impl Into<String>,
        values: Vec<Value>,
    ) -> Self {
        MetricAdapter {
            id: id.into(),
            metric_name: metric_name.into(),
            direction: direction.into(),
            value: None,
            values: Some(values),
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
impl SourceAdapter for MetricAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "metric"
    }

    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let now = Self::unix_now();
        let source_id = self.id().to_owned();

        // If values array is set, emit one event per entry.
        if let Some(vals) = &self.values {
            let events = vals
                .iter()
                .map(|v| SourceEvent {
                    source_id: source_id.clone(),
                    kind: "metric.observation".into(),
                    payload: json!({
                        "metric_name": self.metric_name,
                        "direction": self.direction,
                        "value": v,
                    }),
                    at_unix: now,
                })
                .collect();
            return Ok(events);
        }

        // Otherwise emit a single event with the optional scalar value.
        let event = SourceEvent {
            source_id,
            kind: "metric.observation".into(),
            payload: json!({
                "metric_name": self.metric_name,
                "direction": self.direction,
                "value": self.value.map(|v| json!(v)).unwrap_or(Value::Null),
            }),
            at_unix: now,
        };
        Ok(vec![event])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sync_scalar_value() {
        let mut adapter = MetricAdapter::new_scalar("m-test", "coverage", "nondecreasing", Some(87.5));
        let events = adapter.sync().await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["metric_name"], json!("coverage"));
        assert_eq!(events[0].payload["value"], json!(87.5));
    }

    #[tokio::test]
    async fn sync_null_when_no_value() {
        let mut adapter = MetricAdapter::new_scalar("m-test", "coverage", "nondecreasing", None);
        let events = adapter.sync().await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["value"], Value::Null);
    }

    #[tokio::test]
    async fn sync_array_values() {
        let mut adapter = MetricAdapter::new_series(
            "m-test",
            "latency_ms",
            "nondecreasing",
            vec![json!(10), json!(20), json!(30)],
        );
        let events = adapter.sync().await.unwrap();
        assert_eq!(events.len(), 3);
    }
}
