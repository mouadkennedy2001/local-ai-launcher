//! High-level agent orchestration: history, budget-gated turns, tool loop, approvals.

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use serde::Serialize;

use crate::budget::{assert_turn_budget, BudgetConfig, BudgetReport, Role};
use crate::context::ContextManager;
use crate::db::{HistoryStore, Session, StoredMessage};
use crate::i18n::{Language, Strings};
use crate::provider::{EndpointConfig, ProviderClient, WireMessage};
use crate::sandbox::{Sandbox, SandboxConfig};
use crate::tools::{parse_tool_calls, PendingAction, RiskLevel, ToolExecutor, ToolPlan};

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub data_dir: PathBuf,
    pub workspace: PathBuf,
    pub language: Language,
    pub endpoint: EndpointConfig,
    pub allowlist: Vec<String>,
    pub require_write_approval: bool,
    pub max_agent_turns: usize,
    pub budget: BudgetConfig,
}

impl Default for EngineConfig {
    fn default() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("aster-agent");
        let endpoint = EndpointConfig::default();
        Self {
            data_dir,
            workspace: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            language: Language::English,
            endpoint,
            allowlist: Vec::new(),
            require_write_approval: true,
            max_agent_turns: 4,
            budget: BudgetConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingActionView {
    pub id: String,
    pub session_id: String,
    pub path: String,
    pub diff: String,
    pub risk: RiskLevel,
    pub created_at: String,
}

impl From<&PendingAction> for PendingActionView {
    fn from(a: &PendingAction) -> Self {
        Self {
            id: a.id.clone(),
            session_id: a.session_id.clone(),
            path: a.path.clone(),
            diff: a.diff.clone(),
            risk: a.risk,
            created_at: a.created_at.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatTurn {
    pub session_id: String,
    pub reply: String,
    pub budget: BudgetReport,
    pub pending_actions: Vec<PendingActionView>,
    pub tool_log: Vec<String>,
    pub compacted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApprovalResult {
    pub action_id: String,
    pub path: String,
    pub applied: bool,
    pub diff: String,
    pub message: String,
}

pub struct AgentEngine {
    db: HistoryStore,
    sandbox: Sandbox,
    provider: ProviderClient,
    context: ContextManager,
    executor: ToolExecutor,
    config: EngineConfig,
    system_prompt: String,
}

impl AgentEngine {
    pub fn new(mut config: EngineConfig) -> Result<Self> {
        let db = HistoryStore::open(&config.data_dir.join("history.sqlite"))?;
        // Restore persisted settings when present.
        if let Some(lang) = db.get_setting("language")? {
            config.language = Language::from_code(&lang);
        }
        if let Some(ep) = db.get_setting("endpoint")? {
            if let Ok(parsed) = serde_json::from_str::<EndpointConfig>(&ep) {
                config.endpoint = parsed;
            }
        }
        if let Some(ws) = db.get_setting("workspace")? {
            if PathBuf::from(&ws).is_dir() {
                config.workspace = PathBuf::from(ws);
            }
        }
        config.budget.total = config.budget.total.min(4096);

        let sandbox_cfg = SandboxConfig {
            root: config.workspace.clone(),
            allowlist: config.allowlist.clone(),
            max_file_bytes: 2 * 1024 * 1024,
            require_write_approval: config.require_write_approval,
        };
        let sandbox = Sandbox::new(&sandbox_cfg)?;
        let executor = ToolExecutor::new(sandbox.clone(), config.language);
        let system_prompt = Strings::system_prompt(
            config.language,
            &sandbox.display_path(sandbox.root()),
            sandbox.require_write_approval(),
        );
        Ok(Self {
            db,
            sandbox,
            provider: ProviderClient::new()?,
            context: ContextManager {
                config: config.budget.clone(),
                ..ContextManager::default()
            },
            executor,
            config,
            system_prompt,
        })
    }

    pub fn language(&self) -> Language {
        self.config.language
    }

    pub fn set_language(&mut self, lang: Language) -> Result<()> {
        self.config.language = lang;
        self.executor.set_language(lang);
        self.db.set_setting("language", lang.code())?;
        self.refresh_system_prompt();
        Ok(())
    }

    pub fn endpoint(&self) -> &EndpointConfig {
        &self.config.endpoint
    }

    pub fn set_endpoint(&mut self, endpoint: EndpointConfig) -> Result<()> {
        endpoint.normalized_base()?;
        self.config.endpoint = endpoint;
        self.db
            .set_setting("endpoint", &serde_json::to_string(&self.config.endpoint)?)?;
        Ok(())
    }

    pub fn workspace(&self) -> &std::path::Path {
        self.sandbox.root()
    }

    pub fn set_workspace(&mut self, path: PathBuf) -> Result<()> {
        let mut cfg = SandboxConfig::new(&path);
        cfg.allowlist = self.config.allowlist.clone();
        cfg.require_write_approval = self.config.require_write_approval;
        let sandbox = Sandbox::new(&cfg)?;
        self.config.workspace = sandbox.root().to_path_buf();
        self.sandbox = sandbox.clone();
        self.executor = ToolExecutor::new(sandbox, self.config.language);
        self.db
            .set_setting("workspace", &self.config.workspace.to_string_lossy())?;
        self.refresh_system_prompt();
        Ok(())
    }

    pub fn refresh_system_prompt(&mut self) {
        self.system_prompt = Strings::system_prompt(
            self.config.language,
            &self.sandbox.display_path(self.sandbox.root()),
            self.sandbox.require_write_approval(),
        );
    }

    pub fn budget_config(&self) -> &BudgetConfig {
        &self.context.config
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        self.provider.list_models(&self.config.endpoint).await
    }

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        self.db.list_sessions()
    }

    pub fn create_session(&self) -> Result<Session> {
        let title = match self.config.language {
            Language::Arabic => "محادثة جديدة".to_string(),
            Language::English => "New session".to_string(),
        };
        self.db.create_session(
            title,
            serde_json::to_string(&self.config.endpoint.kind)?,
            &self.config.endpoint.model,
            self.sandbox.display_path(self.sandbox.root()),
        )
    }

    pub fn load_messages(&self, session_id: &str) -> Result<Vec<StoredMessage>> {
        self.db.list_messages(session_id)
    }

    pub fn rename_session(&self, session_id: &str, title: &str) -> Result<()> {
        self.db.rename_session(session_id, title)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        self.db.delete_session(session_id)
    }

    pub fn token_usage(&self, session_id: &str) -> Result<usize> {
        self.db.total_token_estimate(session_id)
    }

    pub fn pending_actions(&self) -> Vec<PendingActionView> {
        self.executor
            .pending_actions()
            .iter()
            .map(PendingActionView::from)
            .collect()
    }

    /// Approve or reject a pending file write. The approval token is consumed
    /// exactly once and the tool outcome is persisted to the session history.
    pub fn decide_action(
        &mut self,
        action_id: &str,
        session_id: &str,
        approved: bool,
    ) -> Result<ApprovalResult> {
        let outcome = self
            .executor
            .decide(action_id, approved)?
            .context("approval action not found")?;
        self.db.append_message(
            session_id,
            Role::Tool,
            outcome.output.clone(),
            Some(outcome.tool.clone()),
        )?;
        Ok(ApprovalResult {
            action_id: action_id.to_string(),
            path: outcome.path.clone().unwrap_or_default(),
            applied: outcome.applied,
            diff: outcome.diff.clone().unwrap_or_default(),
            message: outcome.output,
        })
    }

    /// Append the user's message and run the budget-gated agent loop.
    pub async fn chat_stream<F>(
        &mut self,
        session_id: &str,
        user_text: &str,
        mut on_delta: F,
    ) -> Result<ChatTurn>
    where
        F: FnMut(&str),
    {
        if self.db.get_session(session_id)?.is_none() {
            bail!("session not found: {session_id}");
        }
        if !user_text.trim().is_empty() {
            self.db
                .append_message(session_id, Role::User, user_text, None)?;
        }
        self.run_agent_loop(session_id, &mut on_delta).await
    }

    /// Continue the agent loop after a tool result (e.g., after approval).
    pub async fn resume_turn<F>(&mut self, session_id: &str, mut on_delta: F) -> Result<ChatTurn>
    where
        F: FnMut(&str),
    {
        self.run_agent_loop(session_id, &mut on_delta).await
    }

    async fn run_agent_loop<F>(&mut self, session_id: &str, on_delta: &mut F) -> Result<ChatTurn>
    where
        F: FnMut(&str),
    {
        let mut pending_actions = Vec::new();
        let mut tool_log = Vec::new();
        let mut last_report = BudgetReport::default();
        let mut last_compacted = false;
        let mut final_reply = String::new();

        for _ in 0..self.config.max_agent_turns {
            let stored = self.db.list_messages(session_id)?;
            let summary = self.db.latest_summary(session_id)?;
            let prepared = self.context.prepare(
                &self.system_prompt,
                &stored,
                summary.as_ref(),
                self.config.language,
            )?;

            // Hard gate immediately before the model call.
            let _gate = assert_turn_budget(
                &self.system_prompt,
                &prepared.messages,
                &self.context.config,
            )?;
            last_report = prepared.report.clone();
            last_compacted = prepared.compacted;
            if let Some((anchor_id, summary_text)) = prepared.new_summary {
                self.db.save_summary(session_id, &anchor_id, summary_text)?;
            }

            let wire: Vec<WireMessage> = prepared
                .messages
                .iter()
                .map(|m| WireMessage {
                    role: match m.role {
                        Role::System => "system",
                        Role::User => "user",
                        Role::Assistant => "assistant",
                        Role::Tool => "tool",
                    }
                    .to_string(),
                    content: m.content.clone(),
                })
                .collect();

            let reply = self
                .provider
                .stream_chat(
                    &self.config.endpoint,
                    &self.system_prompt,
                    &wire,
                    &mut |delta: &str| on_delta(delta),
                )
                .await?;
            final_reply = reply.clone();
            let calls = parse_tool_calls(&reply);
            let tool_json = if calls.is_empty() {
                None
            } else {
                serde_json::to_string(&calls).ok()
            };
            self.db
                .append_message(session_id, Role::Assistant, &reply, tool_json)?;

            if calls.is_empty() {
                break;
            }

            let mut approval_required = false;
            for call in calls {
                match self.executor.plan(call, session_id)? {
                    ToolPlan::Ready(ready) => {
                        let name = ready.name().to_string();
                        let outcome = self.executor.execute(ready)?;
                        tool_log.push(format!(
                            "{name}: {}",
                            outcome.path.clone().unwrap_or_default()
                        ));
                        self.db.append_message(
                            session_id,
                            Role::Tool,
                            outcome.output,
                            Some(name),
                        )?;
                    }
                    ToolPlan::NeedsApproval(action) => {
                        pending_actions.push(PendingActionView::from(&action));
                        tool_log.push(format!("pending approval: {}", action.path));
                        approval_required = true;
                        break;
                    }
                }
            }
            if approval_required {
                break;
            }
        }

        Ok(ChatTurn {
            session_id: session_id.to_string(),
            reply: final_reply,
            budget: last_report,
            pending_actions,
            tool_log,
            compacted: last_compacted,
        })
    }
}
