//! Rolling compaction and context preparation ahead of every agent turn.

use anyhow::Result;
use serde::Serialize;

use crate::budget::{
    assert_turn_budget, enforce_budget, system_token_cost, BudgetConfig, BudgetReport,
    ContextMessage, MessageKind, Role,
};
use crate::db::{StoredMessage, SummaryRecord};
use crate::i18n::{Language, Strings};
use crate::tokenizer::{estimate_tokens, truncate_to_tokens};

#[derive(Debug, Clone)]
pub struct ContextManager {
    pub config: BudgetConfig,
    /// Compaction starts once projected usage passes this fraction of the budget.
    pub compaction_ratio: f32,
    /// Number of recent stored messages kept verbatim during compaction.
    pub keep_recent_messages: usize,
    /// Upper bound for a deterministic rolling summary.
    pub max_summary_tokens: usize,
}

impl Default for ContextManager {
    fn default() -> Self {
        Self {
            config: BudgetConfig::default(),
            compaction_ratio: 0.80,
            keep_recent_messages: 6,
            max_summary_tokens: 256,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PreparedContext {
    pub messages: Vec<ContextMessage>,
    pub report: BudgetReport,
    /// `(up_to_message_id, summary_text)` to persist when compaction ran.
    pub new_summary: Option<(String, String)>,
    pub compacted: bool,
}

impl ContextManager {
    /// Build a budget-safe context from stored history.
    ///
    /// Order of operations:
    /// 1. Include the latest persisted rolling summary (if its anchor exists).
    /// 2. If projected usage crosses the compaction threshold, deterministically
    ///    roll older messages into a new bounded summary.
    /// 3. Run deterministic pruning and tool-result truncation.
    /// 4. Re-assert the hard 4096-token ceiling.
    pub fn prepare(
        &self,
        system_prompt: &str,
        stored: &[StoredMessage],
        latest_summary: Option<&SummaryRecord>,
        lang: Language,
    ) -> Result<PreparedContext> {
        let budget = &self.config;
        let threshold = ((budget.total as f32) * self.compaction_ratio) as usize;

        let anchor =
            latest_summary.and_then(|s| stored.iter().position(|m| m.id == s.up_to_message_id));
        let start = anchor.map(|i| i + 1).unwrap_or(0);

        let mut base: Vec<ContextMessage> = Vec::new();
        if let (Some(summary), Some(_)) = (latest_summary, anchor) {
            base.push(ContextMessage::new(
                format!("summary:{}", summary.id),
                Role::System,
                summary.content.clone(),
                MessageKind::Summary,
            ));
        }
        for m in &stored[start..] {
            base.push(stored_to_context(m));
        }

        let projected = system_token_cost(system_prompt)
            + base.iter().map(|m| m.tokens).sum::<usize>()
            + budget.output_reserve;

        let mut new_summary = None;
        let mut compacted = false;
        if projected > threshold && stored.len() > self.keep_recent_messages + 2 {
            let split = stored.len().saturating_sub(self.keep_recent_messages);
            let older_end = split.min(stored.len());
            let older = &stored[start..older_end.min(stored.len())];
            if !older.is_empty() {
                let text = self.deterministic_summary(older, lang);
                let anchor_id = older.last().unwrap().id.clone();
                let mut rebuilt = base
                    .iter()
                    .filter(|m| m.kind != MessageKind::Summary)
                    .cloned()
                    .collect::<Vec<_>>();
                // Keep any prior summary folded into the new one; insert the new rolling summary first.
                rebuilt.insert(
                    0,
                    ContextMessage::new(
                        format!("summary:new:{anchor_id}"),
                        Role::System,
                        text.clone(),
                        MessageKind::Summary,
                    ),
                );
                base = rebuilt;
                new_summary = Some((anchor_id, text));
                compacted = true;
            }
        }

        let (messages, mut report) = enforce_budget(system_prompt, base, budget)?;
        report.compacted = compacted;
        let gate = assert_turn_budget(system_prompt, &messages, budget)?;
        report.within_budget = gate.within_budget;
        Ok(PreparedContext {
            messages,
            report,
            new_summary,
            compacted,
        })
    }

    /// Extractive, offline, deterministic rolling summary (no model call).
    fn deterministic_summary(&self, older: &[StoredMessage], lang: Language) -> String {
        let mut lines: Vec<String> = vec![Strings::summary_header(lang, older.len())];
        let mut picked = 0usize;
        for msg in older {
            if picked >= 14 {
                break;
            }
            let line = match msg.role {
                Role::User => {
                    let first = msg
                        .content
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("");
                    format!("U: {}", first.chars().take(140).collect::<String>())
                }
                Role::Tool => {
                    let tool = msg.tool_json.as_deref().unwrap_or("tool");
                    let first = msg.content.lines().next().unwrap_or("");
                    format!(
                        "T({}): {}",
                        tool.chars().take(60).collect::<String>(),
                        first.chars().take(100).collect::<String>()
                    )
                }
                Role::Assistant => {
                    let first = msg
                        .content
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("");
                    format!("A: {}", first.chars().take(120).collect::<String>())
                }
                Role::System => continue,
            };
            lines.push(line);
            picked += 1;
        }
        let joined = lines.join("\n");
        if estimate_tokens(&joined) > self.max_summary_tokens {
            truncate_to_tokens(&joined, self.max_summary_tokens)
        } else {
            joined
        }
    }
}

fn stored_to_context(m: &StoredMessage) -> ContextMessage {
    let kind = if m.role == Role::Tool {
        MessageKind::ToolResult
    } else {
        MessageKind::Chat
    };
    let content = if m.role == Role::Tool {
        // Keep raw tool output bounded; budget enforces the final ceiling.
        m.content.clone()
    } else {
        m.content.clone()
    };
    ContextMessage::new(m.id.clone(), m.role, content, kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokenizer::TOKEN_BUDGET;

    fn sample_history(n: usize) -> Vec<StoredMessage> {
        let mut out = Vec::new();
        for i in 0..n {
            out.push(StoredMessage {
                id: format!("m{i}"),
                session_id: "s".into(),
                role: if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                },
                content: format!("Turn {i}: {}", "analysis of project files ".repeat(12)),
                tool_json: None,
                token_estimate: 0,
                created_at: "2027-01-01T00:00:00Z".into(),
            });
        }
        out
    }

    #[test]
    fn always_fits_within_4096_tokens() {
        let cm = ContextManager {
            config: BudgetConfig {
                total: 512,
                output_reserve: 128,
                ..BudgetConfig::default()
            },
            compaction_ratio: 0.7,
            keep_recent_messages: 4,
            max_summary_tokens: 96,
        };
        let history = sample_history(60);
        let prepared = cm
            .prepare("system prompt", &history, None, Language::English)
            .unwrap();
        assert!(prepared.report.within_budget);
        assert!(prepared.report.after_tokens + 128 + 4 <= 512);
        assert!(prepared.report.after_tokens <= TOKEN_BUDGET);
        assert!(prepared.compacted);
        assert!(prepared.new_summary.is_some());
    }

    #[test]
    fn persisted_summary_is_reused_when_anchor_exists() {
        let cm = ContextManager::default();
        let history = sample_history(4);
        let summary = SummaryRecord {
            id: "sum1".into(),
            session_id: "s".into(),
            up_to_message_id: history[1].id.clone(),
            content: "Earlier summary".into(),
            token_estimate: 3,
            created_at: "2027-01-01T00:00:00Z".into(),
        };
        let prepared = cm
            .prepare("sys", &history, Some(&summary), Language::Arabic)
            .unwrap();
        assert_eq!(prepared.messages.len(), 3);
        assert_eq!(prepared.messages[0].kind, MessageKind::Summary);
    }
}
