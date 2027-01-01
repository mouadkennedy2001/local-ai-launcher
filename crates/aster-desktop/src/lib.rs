//! Tauri 2 + GTK/WebKitGTK desktop shell for Aster Core.
//!
//! The WebView is a pure presentation layer: no filesystem or network calls
//! originate from JavaScript. Every action goes through Rust commands.

use anyhow::Result;
use aster_core::{
    AgentEngine, ApprovalResult, ChatTurn, EndpointConfig, EngineConfig, Language,
    PendingActionView, Session, StoredMessage,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::Mutex;

pub struct AppState {
    engine: Mutex<AgentEngine>,
}

#[derive(Debug, Serialize)]
pub struct Bootstrap {
    pub language: Language,
    pub endpoint: EndpointConfig,
    pub workspace: String,
    pub total_budget: usize,
    pub output_reserve: usize,
    pub sessions: Vec<Session>,
    pub pending_actions: Vec<PendingActionView>,
}

#[derive(Debug, Clone, Serialize)]
struct DeltaEvent<'a> {
    session_id: &'a str,
    delta: &'a str,
}

#[tauri::command]
async fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let engine = state.engine.lock().await;
    Ok(Bootstrap {
        language: engine.language(),
        endpoint: engine.endpoint().clone(),
        workspace: engine.workspace().display().to_string(),
        total_budget: engine.budget_config().total,
        output_reserve: engine.budget_config().output_reserve,
        sessions: engine.list_sessions().map_err(|e| e.to_string())?,
        pending_actions: engine.pending_actions(),
    })
}

#[tauri::command]
async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<Session>, String> {
    state
        .engine
        .lock()
        .await
        .list_sessions()
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn create_session(state: State<'_, AppState>) -> Result<Session, String> {
    state
        .engine
        .lock()
        .await
        .create_session()
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn rename_session(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
) -> Result<(), String> {
    state
        .engine
        .lock()
        .await
        .rename_session(&session_id, &title)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_session(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    state
        .engine
        .lock()
        .await
        .delete_session(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn load_messages(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<StoredMessage>, String> {
    state
        .engine
        .lock()
        .await
        .load_messages(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn token_usage(state: State<'_, AppState>, session_id: String) -> Result<usize, String> {
    state
        .engine
        .lock()
        .await
        .token_usage(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state
        .engine
        .lock()
        .await
        .list_models()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_endpoint(state: State<'_, AppState>, endpoint: EndpointConfig) -> Result<(), String> {
    state
        .engine
        .lock()
        .await
        .set_endpoint(endpoint)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_language(state: State<'_, AppState>, language: String) -> Result<(), String> {
    state
        .engine
        .lock()
        .await
        .set_language(Language::from_code(&language))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_workspace(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let mut engine = state.engine.lock().await;
    engine
        .set_workspace(std::path::PathBuf::from(path))
        .map_err(|e| e.to_string())?;
    Ok(engine.workspace().display().to_string())
}

#[tauri::command]
fn choose_workspace(app: AppHandle) -> Result<Option<String>, String> {
    // Sync Tauri commands run on a worker thread, so the blocking dialog is safe.
    Ok(app
        .dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn chat_send(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    text: String,
) -> Result<ChatTurn, String> {
    let mut engine = state.engine.lock().await;
    engine
        .chat_stream(&session_id, &text, |delta| {
            let _ = app.emit(
                "chat-delta",
                DeltaEvent {
                    session_id: &session_id,
                    delta,
                },
            );
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn chat_resume(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<ChatTurn, String> {
    let mut engine = state.engine.lock().await;
    engine
        .resume_turn(&session_id, |delta| {
            let _ = app.emit(
                "chat-delta",
                DeltaEvent {
                    session_id: &session_id,
                    delta,
                },
            );
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn decide_action(
    state: State<'_, AppState>,
    action_id: String,
    session_id: String,
    approved: bool,
) -> Result<ApprovalResult, String> {
    state
        .engine
        .lock()
        .await
        .decide_action(&action_id, &session_id, approved)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pending_actions(state: State<'_, AppState>) -> Result<Vec<PendingActionView>, String> {
    Ok(state.engine.lock().await.pending_actions())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut cfg = EngineConfig::default();
    if !cfg.workspace.is_dir() {
        cfg.workspace = cfg.data_dir.clone();
        std::fs::create_dir_all(&cfg.workspace).expect("creating fallback workspace");
    }
    let engine = AgentEngine::new(cfg).expect("initializing Aster Core engine");
    let state = AppState {
        engine: Mutex::new(engine),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            list_sessions,
            create_session,
            rename_session,
            delete_session,
            load_messages,
            token_usage,
            list_models,
            set_endpoint,
            set_language,
            set_workspace,
            choose_workspace,
            chat_send,
            chat_resume,
            decide_action,
            pending_actions,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Aster Agent");
}
