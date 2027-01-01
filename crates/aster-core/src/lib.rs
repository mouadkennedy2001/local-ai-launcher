//! Aster Core — offline-first agent engine.
//!
//! Responsibilities:
//! - Strict 4096-token context budget with deterministic pruning and rolling compaction.
//! - SQLite-backed multi-session history.
//! - Workspace-scoped file tools with unified diff previews and one-time user approval.
//! - Streaming clients for OpenAI-compatible cloud endpoints and Ollama/LAN endpoints.

pub mod budget;
pub mod context;
pub mod db;
pub mod diff;
pub mod engine;
pub mod i18n;
pub mod provider;
pub mod sandbox;
pub mod tokenizer;
pub mod tools;

pub use budget::{BudgetConfig, BudgetError, BudgetReport};
pub use context::{ContextManager, PreparedContext};
pub use db::{HistoryStore, Session, StoredMessage, SummaryRecord};
pub use engine::{AgentEngine, ApprovalResult, ChatTurn, EngineConfig, PendingActionView};
pub use i18n::Language;
pub use provider::{EndpointConfig, ProviderKind};
pub use sandbox::Sandbox;
pub use tools::{ToolCall, ToolOutcome};
