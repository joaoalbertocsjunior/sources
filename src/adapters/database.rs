//! DatabaseAdapter — SELECT-only SQL stub (sqlx not compiled).
//!
//! INVARIANT: any query containing INSERT/UPDATE/DELETE/DROP/ALTER/CREATE
//! (case-insensitive) is rejected before it reaches the database engine.
//! This is a safety guard, not an optimisation — never remove it.
//!
//! NOTE: sqlx is not in Cargo.toml. sync() returns an empty vec with a
//! "sqlx not compiled" note in the payload. Add sqlx as a feature-gated
//! dependency to enable real query execution.

use crate::adapter::{AdapterError, SourceAdapter, SourceEvent};
use async_trait::async_trait;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

/// Forbidden keywords that indicate a write operation.
const WRITE_KEYWORDS: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE", "TRUNCATE",
];

pub struct DatabaseAdapter {
    id: String,
    dsn: String,
    query: String,
}

impl DatabaseAdapter {
    pub fn new(
        id: impl Into<String>,
        dsn: impl Into<String>,
        query: impl Into<String>,
    ) -> Result<Self, AdapterError> {
        let dsn = dsn.into();
        let query = query.into();
        Self::guard_query(&query)?;
        Ok(DatabaseAdapter {
            id: id.into(),
            dsn,
            query,
        })
    }

    fn unix_now() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }

    /// Write-protection guard: reject any query that contains a forbidden keyword.
    /// Check is performed on the normalised (uppercased) query.
    pub fn guard_query(query: &str) -> Result<(), AdapterError> {
        let upper = query.to_uppercase();
        for kw in WRITE_KEYWORDS {
            let mut pos = 0;
            while let Some(idx) = upper[pos..].find(kw) {
                let abs = pos + idx;
                let before_ok = abs == 0
                    || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
                let after_ok = abs + kw.len() >= upper.len()
                    || !upper.as_bytes()[abs + kw.len()].is_ascii_alphanumeric();
                if before_ok && after_ok {
                    return Err(AdapterError::Other(format!(
                        "write-protection: query contains forbidden keyword '{kw}'"
                    )));
                }
                pos = abs + 1;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl SourceAdapter for DatabaseAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> &str {
        "database"
    }

    /// Returns an empty vec with a stub payload noting sqlx is not compiled.
    /// Wire up sqlx behind a Cargo feature to enable real query execution.
    async fn sync(&mut self) -> Result<Vec<SourceEvent>, AdapterError> {
        let now = Self::unix_now();
        let event = SourceEvent {
            source_id: self.id().to_owned(),
            kind: "database.snapshot".into(),
            payload: json!({
                "note": "sqlx not compiled — add sqlx as a feature-gated dependency to execute queries",
                "dsn_scheme": self.dsn.split("://").next().unwrap_or("unknown"),
                "query_preview": &self.query[..self.query.len().min(80)],
            }),
            at_unix: now,
        };
        Ok(vec![event])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_allows_select() {
        assert!(DatabaseAdapter::guard_query("SELECT * FROM users").is_ok());
        assert!(DatabaseAdapter::guard_query("select id, name from foo where id = 1").is_ok());
    }

    #[test]
    fn guard_rejects_insert() {
        let err = DatabaseAdapter::guard_query("INSERT INTO foo VALUES (1)");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_delete() {
        let err = DatabaseAdapter::guard_query("DELETE FROM bar WHERE id = 1");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_drop() {
        let err = DatabaseAdapter::guard_query("DROP TABLE users");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_update() {
        let err = DatabaseAdapter::guard_query("UPDATE users SET name='x'");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_alter() {
        let err = DatabaseAdapter::guard_query("ALTER TABLE users ADD COLUMN x INT");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_create() {
        let err = DatabaseAdapter::guard_query("CREATE TABLE new_table (id INT)");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[test]
    fn guard_rejects_case_insensitive() {
        assert!(DatabaseAdapter::guard_query("insert into x values (1)").is_err());
        assert!(DatabaseAdapter::guard_query("Insert Into x values (1)").is_err());
    }

    #[test]
    fn new_rejects_write_query() {
        let err = DatabaseAdapter::new("test", "sqlite:///test.db", "INSERT INTO foo VALUES (1)");
        assert!(matches!(err, Err(AdapterError::Other(_))), "got: {err:?}");
    }

    #[tokio::test]
    async fn sync_returns_stub_event() {
        let mut adapter = DatabaseAdapter::new(
            "db-test",
            "postgresql://user:pass@localhost/mydb",
            "SELECT * FROM users",
        )
        .unwrap();
        let events = adapter.sync().await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "database.snapshot");
        assert!(events[0].payload["note"].as_str().unwrap().contains("sqlx not compiled"));
    }
}
