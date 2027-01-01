//! Agentic file tools: inspect, read, write, search, analyze.
//!
//! All paths are confined to the workspace [`Sandbox`]. Writes always produce a
//! unified diff preview and require a one-time, non-replayable approval token.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::diff::unified_diff;
use crate::i18n::{Language, Strings};
use crate::sandbox::Sandbox;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum ToolCall {
    Inspect {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        max_entries: Option<usize>,
    },
    Read {
        path: String,
        #[serde(default)]
        start_line: Option<usize>,
        #[serde(default)]
        max_lines: Option<usize>,
    },
    Write {
        path: String,
        content: String,
    },
    Search {
        query: String,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        regex: Option<bool>,
        #[serde(default)]
        max_results: Option<usize>,
    },
    Analyze {
        #[serde(default)]
        path: Option<String>,
    },
}

impl ToolCall {
    pub fn name(&self) -> &'static str {
        match self {
            ToolCall::Inspect { .. } => "inspect",
            ToolCall::Read { .. } => "read",
            ToolCall::Write { .. } => "write",
            ToolCall::Search { .. } => "search",
            ToolCall::Analyze { .. } => "analyze",
        }
    }

    pub fn target(&self) -> Option<&str> {
        match self {
            ToolCall::Inspect { path, .. }
            | ToolCall::Search { path, .. }
            | ToolCall::Analyze { path } => path.as_deref(),
            ToolCall::Read { path, .. } | ToolCall::Write { path, .. } => Some(path),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutcome {
    pub tool: String,
    pub path: Option<String>,
    pub output: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    pub applied: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAction {
    pub id: String,
    pub session_id: String,
    pub call: ToolCall,
    pub path: String,
    pub diff: String,
    pub risk: RiskLevel,
    pub created_at: String,
}

#[derive(Debug)]
pub enum ToolPlan {
    Ready(ToolCall),
    NeedsApproval(PendingAction),
}

pub struct ToolExecutor {
    sandbox: Sandbox,
    pending: HashMap<String, PendingAction>,
    lang: Language,
}

impl ToolExecutor {
    pub fn new(sandbox: Sandbox, lang: Language) -> Self {
        Self {
            sandbox,
            pending: HashMap::new(),
            lang,
        }
    }

    pub fn set_language(&mut self, lang: Language) {
        self.lang = lang;
    }

    pub fn sandbox(&self) -> &Sandbox {
        &self.sandbox
    }

    pub fn pending_actions(&self) -> Vec<PendingAction> {
        let mut actions: Vec<_> = self.pending.values().cloned().collect();
        actions.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        actions
    }

    /// Prepare a tool call: computes the diff for writes and returns either a
    /// ready-to-run call or an approval prompt.
    pub fn plan(&mut self, call: ToolCall, session_id: &str) -> Result<ToolPlan> {
        if let ToolCall::Write { path, content } = &call {
            if self.sandbox.require_write_approval() {
                let resolved = self.sandbox.resolve(path)?;
                self.sandbox.validate_write_target(&resolved)?;
                let display = self.sandbox.display_path(&resolved);
                let old = if resolved.exists() {
                    self.read_text_file(&resolved)?
                } else {
                    String::new()
                };
                let diff = unified_diff(&display, &old, content, 3);
                let risk = if resolved.exists() && !old.is_empty() {
                    RiskLevel::Medium
                } else {
                    RiskLevel::Low
                };
                let action = PendingAction {
                    id: uuid::Uuid::new_v4().to_string(),
                    session_id: session_id.to_string(),
                    call: call.clone(),
                    path: display,
                    diff,
                    risk,
                    created_at: chrono::Utc::now().to_rfc3339(),
                };
                self.pending.insert(action.id.clone(), action.clone());
                return Ok(ToolPlan::NeedsApproval(action));
            }
        }
        Ok(ToolPlan::Ready(call))
    }

    /// Consume a pending approval token exactly once and execute (or reject) it.
    pub fn decide(&mut self, action_id: &str, approved: bool) -> Result<Option<ToolOutcome>> {
        let Some(action) = self.pending.remove(action_id) else {
            bail!("unknown or already-consumed approval token");
        };
        if !approved {
            let output = Strings::write_rejected(self.lang, &action.path);
            return Ok(Some(ToolOutcome {
                tool: action.call.name().to_string(),
                path: Some(action.path),
                output,
                diff: Some(action.diff),
                applied: false,
                truncated: false,
            }));
        }
        let outcome = self.execute(action.call)?;
        Ok(Some(outcome))
    }

    pub fn execute(&self, call: ToolCall) -> Result<ToolOutcome> {
        match call {
            ToolCall::Inspect { path, max_entries } => self.inspect(path.as_deref(), max_entries),
            ToolCall::Read {
                path,
                start_line,
                max_lines,
            } => self.read(&path, start_line, max_lines),
            ToolCall::Write { path, content } => self.write(&path, &content),
            ToolCall::Search {
                query,
                path,
                regex,
                max_results,
            } => self.search(&query, path.as_deref(), regex.unwrap_or(false), max_results),
            ToolCall::Analyze { path } => self.analyze(path.as_deref()),
        }
    }

    fn read_text_file(&self, resolved: &Path) -> Result<String> {
        let meta = std::fs::metadata(resolved)
            .with_context(|| format!("reading metadata for {}", resolved.display()))?;
        if meta.len() as usize > self.sandbox.max_file_bytes() {
            bail!(
                "file exceeds size limit ({} bytes)",
                self.sandbox.max_file_bytes()
            );
        }
        String::from_utf8(std::fs::read(resolved)?)
            .with_context(|| format!("file is not valid UTF-8: {}", resolved.display()))
    }

    fn inspect(&self, path: Option<&str>, max_entries: Option<usize>) -> Result<ToolOutcome> {
        let target = match path {
            Some(p) => self.sandbox.resolve(p)?,
            None => self.sandbox.root().to_path_buf(),
        };
        if !target.is_dir() {
            bail!(
                "inspect target is not a directory: {}",
                self.sandbox.display_path(&target)
            );
        }
        let cap = max_entries.unwrap_or(80).clamp(1, 200);
        let mut entries: Vec<_> = std::fs::read_dir(&target)?
            .filter_map(|e| e.ok())
            .map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let meta = e.metadata().ok();
                let (kind, size) = match meta {
                    Some(m) if m.is_dir() => ("dir ", 0u64),
                    Some(m) => ("file", m.len()),
                    None => ("?", 0),
                };
                (name, kind, size)
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let truncated = entries.len() > cap;
        entries.truncate(cap);
        let mut out = format!("Directory: {}\n", self.sandbox.display_path(&target));
        for (name, kind, size) in entries {
            out.push_str(&format!("{kind}  {size:>9}  {name}\n"));
        }
        if truncated {
            out.push_str(&format!("… truncated to {cap} entries\n"));
        }
        Ok(ToolOutcome {
            tool: "inspect".into(),
            path: Some(self.sandbox.display_path(&target)),
            output: out,
            diff: None,
            applied: false,
            truncated,
        })
    }

    fn read(
        &self,
        path: &str,
        start_line: Option<usize>,
        max_lines: Option<usize>,
    ) -> Result<ToolOutcome> {
        let resolved = self.sandbox.resolve(path)?;
        if !resolved.is_file() {
            bail!("read target is not a file: {path}");
        }
        let text = self.read_text_file(&resolved)?;
        let start = start_line.unwrap_or(1).max(1);
        let cap = max_lines.unwrap_or(200).clamp(1, 400);
        let lines: Vec<&str> = text.lines().collect();
        let skipped = start.saturating_sub(1);
        let selected: Vec<_> = lines.iter().skip(skipped).take(cap).enumerate().collect();
        let truncated = skipped + selected.len() < lines.len();
        let mut out = String::new();
        for (offset, line) in &selected {
            out.push_str(&format!("{:>5} | {}\n", start + offset, line));
        }
        if truncated {
            out.push_str(&format!("… truncated ({} total lines)\n", lines.len()));
        }
        Ok(ToolOutcome {
            tool: "read".into(),
            path: Some(self.sandbox.display_path(&resolved)),
            output: out,
            diff: None,
            applied: false,
            truncated,
        })
    }

    fn write(&self, path: &str, content: &str) -> Result<ToolOutcome> {
        if content.len() > self.sandbox.max_file_bytes() {
            bail!(
                "content exceeds max file size ({} bytes)",
                self.sandbox.max_file_bytes()
            );
        }
        let resolved = self.sandbox.resolve(path)?;
        self.sandbox.validate_write_target(&resolved)?;
        let display = self.sandbox.display_path(&resolved);
        let old = if resolved.exists() {
            self.read_text_file(&resolved)?
        } else {
            String::new()
        };
        let diff = unified_diff(&display, &old, content, 3);

        if let Some(parent) = resolved.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating parent directory {}", parent.display()))?;
            // Re-verify after directory creation to prevent symlink races.
            if !self
                .sandbox
                .resolve(&display)?
                .starts_with(self.sandbox.root())
            {
                bail!("parent directory escapes workspace");
            }
        }
        let tmp = resolved.with_file_name(format!(".aster-write-{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&tmp, content)?;
        std::fs::rename(&tmp, &resolved)
            .with_context(|| format!("atomically replacing {}", resolved.display()))?;
        Ok(ToolOutcome {
            tool: "write".into(),
            path: Some(display),
            output: format!("Wrote {} bytes to {}\n{}", content.len(), path, diff),
            diff: Some(diff),
            applied: true,
            truncated: false,
        })
    }

    fn search(
        &self,
        query: &str,
        path: Option<&str>,
        is_regex: bool,
        max_results: Option<usize>,
    ) -> Result<ToolOutcome> {
        if query.trim().is_empty() {
            bail!("search query must not be empty");
        }
        let base = match path {
            Some(p) => self.sandbox.resolve(p)?,
            None => self.sandbox.root().to_path_buf(),
        };
        if !base.is_dir() {
            bail!("search path is not a directory");
        }
        let pattern = if is_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        let re = Regex::new(&pattern).context("compiling search pattern")?;
        let cap = max_results.unwrap_or(40).clamp(1, 100);
        let mut hits = Vec::new();
        let mut truncated = false;

        for entry in WalkBuilder::new(&base)
            .hidden(false)
            .git_ignore(true)
            .build()
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let p = entry.path();
            if p.metadata()
                .map(|m| m.len() as usize > self.sandbox.max_file_bytes())
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(p) else {
                continue;
            };
            for (idx, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    hits.push(format!(
                        "{}:{}: {}",
                        self.sandbox.display_path(p),
                        idx + 1,
                        line.trim()
                    ));
                    if hits.len() >= cap {
                        truncated = true;
                        break;
                    }
                }
            }
            if truncated {
                break;
            }
        }
        let mut out = format!(
            "Search {:?} in {}: {} hit(s)\n",
            query,
            self.sandbox.display_path(&base),
            hits.len()
        );
        out.push_str(&hits.join("\n"));
        if truncated {
            out.push_str(&format!("\n… truncated to {cap} results"));
        }
        Ok(ToolOutcome {
            tool: "search".into(),
            path: Some(self.sandbox.display_path(&base)),
            output: out,
            diff: None,
            applied: false,
            truncated,
        })
    }

    fn analyze(&self, path: Option<&str>) -> Result<ToolOutcome> {
        let base = match path {
            Some(p) => self.sandbox.resolve(p)?,
            None => self.sandbox.root().to_path_buf(),
        };
        let mut file_count = 0usize;
        let mut total_lines = 0usize;
        let mut ext_counts: HashMap<String, (usize, usize)> = HashMap::new();
        let mut largest: Vec<(usize, String)> = Vec::new();
        let mut markers = 0usize;
        let mut manifests: Vec<String> = Vec::new();
        let marker_re = Regex::new(r"\b(TODO|FIXME|HACK|XXX)\b").unwrap();
        const MANIFESTS: &[&str] = &[
            "Cargo.toml",
            "package.json",
            "pyproject.toml",
            "go.mod",
            "pom.xml",
            "CMakeLists.txt",
            "requirements.txt",
            "Makefile",
            "build.gradle",
        ];

        for entry in WalkBuilder::new(&base)
            .hidden(false)
            .git_ignore(true)
            .build()
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let p = entry.path();
            let rel = self.sandbox.display_path(p);
            if MANIFESTS.contains(&p.file_name().and_then(|n| n.to_str()).unwrap_or("")) {
                manifests.push(rel.clone());
            }
            let Ok(meta) = p.metadata() else { continue };
            if meta.len() as usize > self.sandbox.max_file_bytes() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(p) else {
                continue;
            };
            let count = text.lines().count();
            file_count += 1;
            total_lines += count;
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("(none)")
                .to_string();
            let stat = ext_counts.entry(ext).or_insert((0, 0));
            stat.0 += 1;
            stat.1 += count;
            markers += marker_re.find_iter(&text).count();
            largest.push((count, rel));
        }
        largest.sort_by_key(|a| std::cmp::Reverse(a.0));
        largest.truncate(5);
        let mut exts: Vec<_> = ext_counts.into_iter().collect();
        exts.sort_by_key(|a| std::cmp::Reverse(a.1 .0));
        exts.truncate(10);

        let mut out = format!("Project analysis: {}\nFiles: {file_count} | Lines: {total_lines} | TODO/FIXME markers: {markers}\n",
            self.sandbox.display_path(&base));
        if !manifests.is_empty() {
            out.push_str(&format!("Manifests: {}\n", manifests.join(", ")));
        }
        out.push_str("Top extensions (files, lines):\n");
        for (ext, (files, lines)) in exts {
            out.push_str(&format!("  .{ext}: {files} files, {lines} lines\n"));
        }
        out.push_str("Largest files (lines):\n");
        for (lines, rel) in largest {
            out.push_str(&format!("  {lines:>6}  {rel}\n"));
        }
        Ok(ToolOutcome {
            tool: "analyze".into(),
            path: Some(self.sandbox.display_path(&base)),
            output: out,
            diff: None,
            applied: false,
            truncated: false,
        })
    }
}

/// Extract structured tool calls from a model reply.
///
/// Supports fenced ```json / ```tool_call blocks as well as a single-line JSON
/// object with a `"tool"` key. Malformed blocks are ignored.
pub fn parse_tool_calls(text: &str) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    let fence_re = Regex::new(r"(?s)```(?:json|tool_call|tool-call)?\s*\n(.*?)```").unwrap();
    let mut candidates: Vec<String> = fence_re
        .captures_iter(text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
        .collect();
    for line in text.lines() {
        let s = line.trim();
        if s.starts_with("{\"tool\"") || s.starts_with("{\"name\"") {
            candidates.push(s.to_string());
        }
    }
    for candidate in candidates {
        if let Some(call) = parse_one(&candidate) {
            if !calls.iter().any(|existing| {
                serde_json::to_string(existing).ok() == serde_json::to_string(&call).ok()
            }) {
                calls.push(call);
            }
            if calls.len() >= 4 {
                break;
            }
        }
    }
    calls
}

fn parse_one(raw: &str) -> Option<ToolCall> {
    if let Ok(call) = serde_json::from_str::<ToolCall>(raw) {
        return Some(call);
    }
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let obj = value.as_object()?;
    // Tagged wrapper form: {"tool": "read", "arguments": {"path": "..."}}
    if let Some(name) = obj.get("tool").and_then(|v| v.as_str()) {
        let mut merged = obj
            .get("arguments")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        merged.insert(
            "tool".to_string(),
            serde_json::Value::String(name.to_string()),
        );
        return serde_json::from_value(serde_json::Value::Object(merged)).ok();
    }
    // Wrapper form: {"name": "read", "arguments": {"path": "..."}}
    if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
        let mut merged = obj
            .get("arguments")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        merged.insert(
            "tool".to_string(),
            serde_json::Value::String(name.to_string()),
        );
        return serde_json::from_value(serde_json::Value::Object(merged)).ok();
    }
    // Single-key form: {"write": {"path": "...", "content": "..."}}
    if obj.len() == 1 {
        let (name, payload) = obj.iter().next()?;
        let mut merged = payload.as_object().cloned().unwrap_or_default();
        merged.insert("tool".to_string(), serde_json::Value::String(name.clone()));
        return serde_json::from_value(serde_json::Value::Object(merged)).ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox() -> (tempfile::TempDir, Sandbox) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hello.txt"), "line one\nline two\n").unwrap();
        let sb = Sandbox::new(&crate::sandbox::SandboxConfig::new(dir.path())).unwrap();
        (dir, sb)
    }

    #[test]
    fn parses_fenced_and_wrapper_tool_calls() {
        let reply = "I will read the file:\n```json\n{\"tool\": \"read\", \"arguments\": {\"path\": \"hello.txt\"}}\n```\n";
        let calls = parse_tool_calls(reply);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name(), "read");
        let wrapped = "{\"name\": \"analyze\", \"arguments\": {}}";
        assert_eq!(parse_tool_calls(wrapped)[0].name(), "analyze");
    }

    #[test]
    fn write_requires_one_time_approval_and_applies_diff() {
        let (_dir, sb) = sandbox();
        let mut ex = ToolExecutor::new(sb, Language::English);
        let plan = ex
            .plan(
                ToolCall::Write {
                    path: "hello.txt".into(),
                    content: "line one\nline TWO\n".into(),
                },
                "session",
            )
            .unwrap();
        let ToolPlan::NeedsApproval(action) = plan else {
            panic!("expected approval")
        };
        assert!(action.diff.contains("-line two"));
        assert!(action.diff.contains("+line TWO"));
        assert!(!ex.decide(&action.id, false).unwrap().unwrap().applied);
        assert!(
            ex.decide(&action.id, true).is_err(),
            "approval token must not be replayable"
        );
        assert_eq!(
            std::fs::read_to_string(_dir.path().join("hello.txt")).unwrap(),
            "line one\nline two\n"
        );

        let plan = ex
            .plan(
                ToolCall::Write {
                    path: "hello.txt".into(),
                    content: "line one\nline TWO\n".into(),
                },
                "session",
            )
            .unwrap();
        let ToolPlan::NeedsApproval(action) = plan else {
            panic!("expected approval")
        };
        assert!(ex.decide(&action.id, true).unwrap().unwrap().applied);
        assert_eq!(
            std::fs::read_to_string(_dir.path().join("hello.txt")).unwrap(),
            "line one\nline TWO\n"
        );
    }

    #[test]
    fn read_search_inspect_analyze_work_within_sandbox() {
        let (_dir, sb) = sandbox();
        let ex = ToolExecutor::new(sb, Language::English);
        assert!(ex
            .execute(ToolCall::Read {
                path: "hello.txt".into(),
                start_line: None,
                max_lines: None
            })
            .unwrap()
            .output
            .contains("line one"));
        assert!(ex
            .execute(ToolCall::Search {
                query: "TWO|two".into(),
                path: None,
                regex: Some(true),
                max_results: None
            })
            .unwrap()
            .output
            .contains("hello.txt:2"));
        assert!(ex
            .execute(ToolCall::Inspect {
                path: None,
                max_entries: None
            })
            .unwrap()
            .output
            .contains("hello.txt"));
        assert!(ex
            .execute(ToolCall::Analyze { path: None })
            .unwrap()
            .output
            .contains("Files: 1"));
        assert!(ex
            .execute(ToolCall::Read {
                path: "../outside.txt".into(),
                start_line: None,
                max_lines: None
            })
            .is_err());
    }
}
