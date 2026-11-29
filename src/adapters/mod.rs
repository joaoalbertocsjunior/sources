pub mod directory;
pub mod file;
pub mod git;
pub mod github;
pub mod http_poll;
pub mod local_data;
pub mod mcp_server;
pub mod shell;
pub mod webhook;

pub mod a2a;
pub mod codebase;
pub mod database;
pub mod environment;
pub mod folder;
pub mod metric;

pub use mcp_server::McpServerAdapter;
pub use a2a::A2ASourceAdapter;
pub use codebase::CodebaseAdapter;
pub use database::DatabaseAdapter;
pub use environment::EnvAdapter;
pub use folder::FolderAdapter;
pub use metric::MetricAdapter;
