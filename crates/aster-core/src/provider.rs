//! Streaming provider clients: OpenAI-compatible cloud API and Ollama / LAN.
//!
//! All HTTP traffic originates in Rust (never in the WebView), so the desktop
//! frontend stays fully offline-capable with a tight CSP.

use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAICompatible,
    #[default]
    Ollama,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointConfig {
    pub kind: ProviderKind,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    pub max_output_tokens: usize,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            kind: ProviderKind::Ollama,
            base_url: "http://127.0.0.1:11434".into(),
            api_key: String::new(),
            model: "qwen2.5-coder:3b".into(),
            temperature: 0.2,
            max_output_tokens: 1024,
        }
    }
}

impl EndpointConfig {
    pub fn normalized_base(&self) -> Result<String> {
        let raw = self.base_url.trim().trim_end_matches('/');
        let url = reqwest::Url::parse(raw)
            .with_context(|| format!("invalid base URL: {}", self.base_url))?;
        if !matches!(url.scheme(), "http" | "https") {
            bail!("base URL must use http or https");
        }
        if !url.username().is_empty() || url.password().is_some() {
            bail!("credentials in base URL are not allowed; use the API key field");
        }
        Ok(raw.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireMessage {
    pub role: String,
    pub content: String,
}

pub struct ProviderClient {
    http: reqwest::Client,
}

impl ProviderClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()?;
        Ok(Self { http })
    }

    pub async fn list_models(&self, config: &EndpointConfig) -> Result<Vec<String>> {
        let base = config.normalized_base()?;
        let (url, key) = match config.kind {
            ProviderKind::OpenAICompatible => (format!("{base}/models"), config.api_key.as_str()),
            ProviderKind::Ollama => (format!("{base}/api/tags"), ""),
        };
        let mut req = self.http.get(&url);
        if !key.is_empty() {
            req = req.bearer_auth(key);
        }
        let res = req
            .send()
            .await
            .with_context(|| format!("connecting to {url}"))?;
        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            bail!(
                "model listing failed ({status}): {}",
                body.chars().take(240).collect::<String>()
            );
        }
        let json: serde_json::Value = res.json().await?;
        let models = match config.kind {
            ProviderKind::OpenAICompatible => {
                json.get("data").and_then(|v| v.as_array()).map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("id").and_then(|s| s.as_str()))
                        .map(str::to_string)
                        .collect()
                })
            }
            ProviderKind::Ollama => json.get("models").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("name").and_then(|s| s.as_str()))
                    .map(str::to_string)
                    .collect()
            }),
        };
        Ok(models.unwrap_or_default())
    }

    /// Stream a chat completion, calling `on_delta` for each text fragment.
    /// Returns the full accumulated reply.
    pub async fn stream_chat<F>(
        &self,
        config: &EndpointConfig,
        system: &str,
        messages: &[WireMessage],
        mut on_delta: F,
    ) -> Result<String>
    where
        F: FnMut(&str),
    {
        let base = config.normalized_base()?;
        let mut wire = Vec::with_capacity(messages.len() + 1);
        wire.push(WireMessage {
            role: "system".into(),
            content: system.to_string(),
        });
        wire.extend(messages.iter().cloned());

        let res = match config.kind {
            ProviderKind::OpenAICompatible => {
                let url = format!("{base}/chat/completions");
                let body = serde_json::json!({
                    "model": config.model,
                    "messages": wire,
                    "stream": true,
                    "temperature": config.temperature,
                    "max_tokens": config.max_output_tokens,
                });
                let mut req = self.http.post(&url).json(&body);
                if !config.api_key.is_empty() {
                    req = req.bearer_auth(&config.api_key);
                }
                req.send()
                    .await
                    .with_context(|| format!("connecting to {url}"))?
            }
            ProviderKind::Ollama => {
                let url = format!("{base}/api/chat");
                let body = serde_json::json!({
                    "model": config.model,
                    "messages": wire,
                    "stream": true,
                    "options": {
                        "temperature": config.temperature,
                        "num_predict": config.max_output_tokens,
                    },
                });
                self.http
                    .post(&url)
                    .json(&body)
                    .send()
                    .await
                    .with_context(|| format!("connecting to {url}"))?
            }
        };

        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            bail!(
                "model request failed ({status}): {}",
                body.chars().take(400).collect::<String>()
            );
        }

        let mut stream = res.bytes_stream();
        // Byte-level buffering keeps UTF-8 sequences intact across chunk boundaries.
        let mut buffer: Vec<u8> = Vec::new();
        let mut full = String::new();
        while let Some(chunk) = stream.next().await {
            buffer.extend_from_slice(&chunk?);
            while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = buffer.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&raw);
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let delta = match config.kind {
                    ProviderKind::OpenAICompatible => {
                        let Some(payload) = line.strip_prefix("data:") else {
                            continue;
                        };
                        let payload = payload.trim();
                        if payload == "[DONE]" {
                            return Ok(full);
                        }
                        let json: serde_json::Value =
                            serde_json::from_str(payload).unwrap_or_default();
                        json.get("choices")
                            .and_then(|c| c.get(0))
                            .and_then(|c| c.get("delta"))
                            .and_then(|d| d.get("content"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    }
                    ProviderKind::Ollama => {
                        let json: serde_json::Value =
                            serde_json::from_str(line).unwrap_or_default();
                        json.get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    }
                };
                if !delta.is_empty() {
                    full.push_str(&delta);
                    on_delta(&delta);
                }
            }
        }
        Ok(full)
    }
}
