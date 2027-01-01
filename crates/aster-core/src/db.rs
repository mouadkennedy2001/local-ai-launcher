//! SQLite-backed session history and settings (bundled SQLite, no external DB).

use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::budget::Role;
use crate::tokenizer::estimate_tokens;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub provider: String,
    pub model: String,
    pub workspace: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredMessage {
    pub id: String,
    pub session_id: String,
    pub role: Role,
    pub content: String,
    pub tool_json: Option<String>,
    pub token_estimate: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryRecord {
    pub id: String,
    pub session_id: String,
    pub up_to_message_id: String,
    pub content: String,
    pub token_estimate: usize,
    pub created_at: String,
}

fn role_to_str(role: Role) -> &'static str {
    match role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

fn str_to_role(raw: &str) -> Role {
    match raw {
        "system" => Role::System,
        "user" => Role::User,
        "tool" => Role::Tool,
        _ => Role::Assistant,
    }
}

pub struct HistoryStore {
    conn: Mutex<Connection>,
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating database directory {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening SQLite database {}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA user_version = 1;

             CREATE TABLE IF NOT EXISTS sessions (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 provider TEXT NOT NULL DEFAULT 'ollama',
                 model TEXT NOT NULL DEFAULT '',
                 workspace TEXT NOT NULL DEFAULT '',
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS messages (
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('system','user','assistant','tool')),
                 content TEXT NOT NULL,
                 tool_json TEXT,
                 token_estimate INTEGER NOT NULL,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);

             CREATE TABLE IF NOT EXISTS summaries (
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 up_to_message_id TEXT NOT NULL,
                 content TEXT NOT NULL,
                 token_estimate INTEGER NOT NULL,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_summaries_session ON summaries(session_id, created_at);

             CREATE TABLE IF NOT EXISTS settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn create_session(
        &self,
        title: impl Into<String>,
        provider: impl Into<String>,
        model: impl Into<String>,
        workspace: impl Into<String>,
    ) -> Result<Session> {
        let now = Utc::now().to_rfc3339();
        let session = Session {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.into(),
            provider: provider.into(),
            model: model.into(),
            workspace: workspace.into(),
            created_at: now.clone(),
            updated_at: now,
        };
        self.conn.lock().unwrap().execute(
            "INSERT INTO sessions (id, title, provider, model, workspace, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                session.id,
                session.title,
                session.provider,
                session.model,
                session.workspace,
                session.created_at,
                session.updated_at
            ],
        )?;
        Ok(session)
    }

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, provider, model, workspace, created_at, updated_at
             FROM sessions ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Session {
                id: row.get(0)?,
                title: row.get(1)?,
                provider: row.get(2)?,
                model: row.get(3)?,
                workspace: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("listing sessions")
    }

    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, provider, model, workspace, created_at, updated_at
             FROM sessions WHERE id = ?1",
        )?;
        stmt.query_row([id], |row| {
            Ok(Session {
                id: row.get(0)?,
                title: row.get(1)?,
                provider: row.get(2)?,
                model: row.get(3)?,
                workspace: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })
        .optional()
        .context("fetching session")
    }

    pub fn rename_session(&self, id: &str, title: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE sessions SET title = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, title, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn append_message(
        &self,
        session_id: &str,
        role: Role,
        content: impl Into<String>,
        tool_json: Option<String>,
    ) -> Result<StoredMessage> {
        let content = content.into();
        let now = Utc::now().to_rfc3339();
        let msg = StoredMessage {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            role,
            token_estimate: estimate_tokens(&content),
            content,
            tool_json,
            created_at: now.clone(),
        };
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO messages (id, session_id, role, content, tool_json, token_estimate, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                msg.id,
                msg.session_id,
                role_to_str(msg.role),
                msg.content,
                msg.tool_json,
                msg.token_estimate as i64,
                msg.created_at
            ],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, now],
        )?;
        tx.commit()?;
        Ok(msg)
    }

    pub fn list_messages(&self, session_id: &str) -> Result<Vec<StoredMessage>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, role, content, tool_json, token_estimate, created_at
             FROM messages WHERE session_id = ?1 ORDER BY rowid ASC",
        )?;
        let rows = stmt.query_map([session_id], |row| {
            let role_str: String = row.get(2)?;
            let role = str_to_role(&role_str);
            Ok(StoredMessage {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role,
                content: row.get(3)?,
                tool_json: row.get(4)?,
                token_estimate: row.get::<_, i64>(5)? as usize,
                created_at: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("listing messages")
    }

    pub fn delete_messages_after(&self, session_id: &str, message_id: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "DELETE FROM messages WHERE session_id = ?1
             AND rowid > (SELECT rowid FROM messages WHERE id = ?2 AND session_id = ?1)",
            params![session_id, message_id],
        )?;
        Ok(())
    }

    pub fn save_summary(
        &self,
        session_id: &str,
        up_to_message_id: &str,
        content: impl Into<String>,
    ) -> Result<SummaryRecord> {
        let content = content.into();
        let record = SummaryRecord {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            up_to_message_id: up_to_message_id.to_string(),
            token_estimate: estimate_tokens(&content),
            content,
            created_at: Utc::now().to_rfc3339(),
        };
        self.conn.lock().unwrap().execute(
            "INSERT INTO summaries (id, session_id, up_to_message_id, content, token_estimate, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                record.id,
                record.session_id,
                record.up_to_message_id,
                record.content,
                record.token_estimate as i64,
                record.created_at
            ],
        )?;
        Ok(record)
    }

    pub fn latest_summary(&self, session_id: &str) -> Result<Option<SummaryRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, up_to_message_id, content, token_estimate, created_at
             FROM summaries WHERE session_id = ?1 ORDER BY rowid DESC LIMIT 1",
        )?;
        stmt.query_row([session_id], |row| {
            Ok(SummaryRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                up_to_message_id: row.get(2)?,
                content: row.get(3)?,
                token_estimate: row.get::<_, i64>(4)? as usize,
                created_at: row.get(5)?,
            })
        })
        .optional()
        .context("fetching latest summary")
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .context("reading setting")
    }

    pub fn total_token_estimate(&self, session_id: &str) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(token_estimate), 0) FROM messages WHERE session_id = ?1",
            [session_id],
            |row| row.get(0),
        )?;
        Ok(total as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_and_message_crud() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(&dir.path().join("history.sqlite")).unwrap();
        let s = store
            .create_session("Test", "ollama", "qwen2.5-coder:3b", "/tmp")
            .unwrap();
        assert_eq!(store.list_sessions().unwrap().len(), 1);
        let m = store
            .append_message(&s.id, Role::User, "Hello Aster", None)
            .unwrap();
        assert!(m.token_estimate > 0);
        assert_eq!(store.list_messages(&s.id).unwrap().len(), 1);
        store.save_summary(&s.id, &m.id, "Summary").unwrap();
        assert!(store.latest_summary(&s.id).unwrap().is_some());
        store.set_setting("lang", "ar").unwrap();
        assert_eq!(store.get_setting("lang").unwrap().as_deref(), Some("ar"));
        store.delete_session(&s.id).unwrap();
        assert!(store.list_sessions().unwrap().is_empty());
    }
}
