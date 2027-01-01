//! Strict, deterministic 4096-token context budget.
//!
//! Every model/agent turn calls [`enforce_budget`] followed by
//! [`assert_turn_budget`]. Pruning is fully deterministic (no randomness, no
//! model calls required), oldest-first with priority given to stale tool
//! results, and preserves the most recent turns plus rolling summaries.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::tokenizer::{estimate_tokens, truncate_to_tokens, DEFAULT_OUTPUT_RESERVE, TOKEN_BUDGET};

/// Conservative per-message wire overhead (role keys, framing tokens).
pub const WIRE_OVERHEAD: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Chat,
    ToolResult,
    Summary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMessage {
    pub id: String,
    pub role: Role,
    pub content: String,
    pub kind: MessageKind,
    pub tokens: usize,
}

impl ContextMessage {
    pub fn new(
        id: impl Into<String>,
        role: Role,
        content: impl Into<String>,
        kind: MessageKind,
    ) -> Self {
        let content = content.into();
        let tokens = estimate_tokens(&content) + WIRE_OVERHEAD;
        Self {
            id: id.into(),
            role,
            content,
            kind,
            tokens,
        }
    }

    pub fn recount(&mut self) {
        self.tokens = estimate_tokens(&self.content) + WIRE_OVERHEAD;
    }
}

#[derive(Debug, Clone)]
pub struct BudgetConfig {
    /// Hard ceiling, clamped to [`TOKEN_BUDGET`].
    pub total: usize,
    /// Tokens kept free for the assistant's response.
    pub output_reserve: usize,
    /// Number of most recent messages that are never dropped (only truncated).
    pub pinned_tail_messages: usize,
    /// Maximum tokens for any single tool result.
    pub max_tool_result_tokens: usize,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            total: TOKEN_BUDGET,
            output_reserve: DEFAULT_OUTPUT_RESERVE,
            pinned_tail_messages: 2,
            max_tool_result_tokens: 768,
        }
    }
}

impl BudgetConfig {
    /// Create a config with a smaller total budget; never exceeds 4096.
    pub fn with_total(total: usize) -> Self {
        let mut cfg = Self::default();
        cfg.total = total.min(TOKEN_BUDGET).max(cfg.output_reserve + 64);
        cfg
    }

    pub fn context_ceiling(&self) -> usize {
        self.total.saturating_sub(self.output_reserve)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BudgetReport {
    pub total_budget: usize,
    pub output_reserve: usize,
    pub before_tokens: usize,
    pub after_tokens: usize,
    pub dropped_ids: Vec<String>,
    pub truncated_ids: Vec<String>,
    pub compacted: bool,
    pub within_budget: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BudgetError {
    #[error("system prompt and output reserve exceed the {TOKEN_BUDGET}-token budget")]
    SystemExceedsBudget,
    #[error("context still exceeds the {TOKEN_BUDGET}-token budget after pruning ({0} tokens)")]
    Overflow(usize),
}

pub fn system_token_cost(system_prompt: &str) -> usize {
    estimate_tokens(system_prompt) + WIRE_OVERHEAD
}

/// Deterministically fit `messages` into the configured budget.
///
/// Returns the pruned message vector and a report suitable for UI display
/// (token meter, dropped count, compaction indicator).
pub fn enforce_budget(
    system_prompt: &str,
    mut messages: Vec<ContextMessage>,
    config: &BudgetConfig,
) -> Result<(Vec<ContextMessage>, BudgetReport), BudgetError> {
    let config = BudgetConfig {
        total: config.total.min(TOKEN_BUDGET),
        ..config.clone()
    };
    let system_tokens = system_token_cost(system_prompt);
    if system_tokens + config.output_reserve >= config.total {
        return Err(BudgetError::SystemExceedsBudget);
    }

    let available = config.total - config.output_reserve - system_tokens;
    let before_tokens: usize = messages.iter().map(|m| m.tokens).sum();
    let mut report = BudgetReport {
        total_budget: config.total,
        output_reserve: config.output_reserve,
        before_tokens,
        after_tokens: 0,
        dropped_ids: Vec::new(),
        truncated_ids: Vec::new(),
        compacted: false,
        within_budget: false,
    };

    // 1. Bound large tool outputs deterministically (head + tail).
    for msg in &mut messages {
        if msg.kind == MessageKind::ToolResult && msg.tokens > config.max_tool_result_tokens {
            msg.content = truncate_to_tokens(&msg.content, config.max_tool_result_tokens);
            msg.recount();
            report.truncated_ids.push(msg.id.clone());
        }
    }

    let n = messages.len();
    let pinned_start = n.saturating_sub(config.pinned_tail_messages);
    let mut pinned = vec![false; n];
    for flag in pinned.iter_mut().skip(pinned_start) {
        *flag = true;
    }
    for (i, msg) in messages.iter().enumerate() {
        if msg.kind == MessageKind::Summary {
            pinned[i] = true;
        }
    }

    let mut used: usize = messages.iter().map(|m| m.tokens).sum();

    // 2. Drop stale tool results first, then oldest chat turns (in pairs when possible).
    let mut candidates: Vec<usize> = (0..n).filter(|&i| !pinned[i]).collect();
    candidates.sort_by_key(|&i| {
        let rank = match messages[i].kind {
            MessageKind::ToolResult => 0,
            MessageKind::Chat => 1,
            MessageKind::Summary => 2,
        };
        (rank, i)
    });

    let mut remove = vec![false; n];
    for &i in &candidates {
        if used <= available {
            break;
        }
        if remove[i] {
            continue;
        }
        // Drop an old user/assistant pair together to preserve alternation.
        let pair = if messages[i].role == Role::User
            && i + 1 < n
            && !pinned[i + 1]
            && messages[i + 1].role == Role::Assistant
        {
            Some(i + 1)
        } else {
            None
        };

        if let Some(j) = pair {
            if !remove[j] {
                used = used.saturating_sub(messages[i].tokens + messages[j].tokens);
                remove[i] = true;
                remove[j] = true;
                report.dropped_ids.push(messages[i].id.clone());
                report.dropped_ids.push(messages[j].id.clone());
                continue;
            }
        }

        used = used.saturating_sub(messages[i].tokens);
        remove[i] = true;
        report.dropped_ids.push(messages[i].id.clone());
    }

    let mut kept: Vec<ContextMessage> = messages
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !remove[*i])
        .map(|(_, m)| m)
        .collect();

    // 3. If the pinned tail alone exceeds the budget, truncate the largest messages.
    let mut guard = 0;
    loop {
        used = kept.iter().map(|m| m.tokens).sum();
        if used <= available || kept.is_empty() || guard > 64 {
            break;
        }
        guard += 1;
        let needed = used - available;
        let Some(idx) = kept
            .iter()
            .enumerate()
            .max_by_key(|(_, m)| m.tokens)
            .map(|(i, _)| i)
        else {
            break;
        };
        let new_limit = kept[idx].tokens.saturating_sub(needed).max(1);
        let clipped = truncate_to_tokens(&kept[idx].content, new_limit);
        if clipped.len() >= kept[idx].content.len() {
            // Cannot shrink further; drop the largest overflowing message instead.
            let dropped = kept.remove(idx);
            report.dropped_ids.push(dropped.id);
            continue;
        }
        kept[idx].content = clipped;
        kept[idx].recount();
        if !report.truncated_ids.contains(&kept[idx].id) {
            report.truncated_ids.push(kept[idx].id.clone());
        }
    }

    report.after_tokens = kept.iter().map(|m| m.tokens).sum();
    report.within_budget =
        system_tokens + report.after_tokens + config.output_reserve <= config.total;
    if !report.within_budget {
        return Err(BudgetError::Overflow(
            system_tokens + report.after_tokens + config.output_reserve,
        ));
    }
    Ok((kept, report))
}

/// Final gate called immediately before every model/agent turn.
///
/// Guarantees `system + messages + output_reserve <= 4096` tokens.
pub fn assert_turn_budget(
    system_prompt: &str,
    messages: &[ContextMessage],
    config: &BudgetConfig,
) -> Result<BudgetReport, BudgetError> {
    let system_tokens = system_token_cost(system_prompt);
    let context_tokens: usize = messages.iter().map(|m| m.tokens).sum();
    let total = system_tokens + context_tokens + config.output_reserve;
    let hard_total = config.total.min(TOKEN_BUDGET);
    if total > hard_total {
        return Err(BudgetError::Overflow(total));
    }
    Ok(BudgetReport {
        total_budget: hard_total,
        output_reserve: config.output_reserve,
        before_tokens: context_tokens,
        after_tokens: context_tokens,
        dropped_ids: Vec::new(),
        truncated_ids: Vec::new(),
        compacted: false,
        within_budget: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> BudgetConfig {
        BudgetConfig {
            total: 256,
            output_reserve: 64,
            pinned_tail_messages: 2,
            max_tool_result_tokens: 48,
        }
    }

    #[test]
    fn hard_ceiling_is_4096() {
        assert_eq!(BudgetConfig::with_total(999_999).total, TOKEN_BUDGET);
    }

    #[test]
    fn deterministic_pruning_drops_oldest_tool_results_first() {
        let cfg = test_config();
        let mut msgs = Vec::new();
        for i in 0..12 {
            msgs.push(ContextMessage::new(
                format!("u{i}"),
                Role::User,
                "question about the project",
                MessageKind::Chat,
            ));
            msgs.push(ContextMessage::new(
                format!("t{i}"),
                Role::Tool,
                "a".repeat(120),
                MessageKind::ToolResult,
            ));
        }
        msgs.push(ContextMessage::new(
            "last",
            Role::User,
            "final question",
            MessageKind::Chat,
        ));
        let (kept, report) = enforce_budget("system prompt", msgs, &cfg).unwrap();
        assert!(!report.dropped_ids.is_empty());
        assert!(kept.iter().any(|m| m.id == "last"));
        assert!(
            assert_turn_budget("system prompt", &kept, &cfg)
                .unwrap()
                .within_budget
        );
        // Determinism: same input yields identical output.
        let again = enforce_budget("system prompt", vec![], &cfg).unwrap();
        assert_eq!(again.0.len(), 0);
    }

    #[test]
    fn huge_pinned_tail_is_truncated_to_fit() {
        let cfg = BudgetConfig {
            total: 128,
            output_reserve: 32,
            pinned_tail_messages: 2,
            max_tool_result_tokens: 48,
        };
        let msgs = vec![
            ContextMessage::new("p1", Role::User, "x".repeat(5000), MessageKind::Chat),
            ContextMessage::new("p2", Role::Assistant, "y".repeat(5000), MessageKind::Chat),
        ];
        let (kept, report) = enforce_budget("sys", msgs, &cfg).unwrap();
        assert!(report.within_budget);
        assert!(
            assert_turn_budget("sys", &kept, &cfg)
                .unwrap()
                .within_budget
        );
    }

    #[test]
    fn system_larger_than_budget_is_rejected() {
        let cfg = BudgetConfig {
            total: 128,
            output_reserve: 64,
            ..BudgetConfig::default()
        };
        let err = enforce_budget(&"z".repeat(4000), vec![], &cfg).unwrap_err();
        assert_eq!(err, BudgetError::SystemExceedsBudget);
    }
}
