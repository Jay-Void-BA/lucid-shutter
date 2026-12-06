pub mod prompts;

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use thiserror::Error;

use crate::ai::prompts::{
    chunk_generation_system_prompt, chunk_generation_user_prompt, judge_system_prompt,
    judge_user_prompt, overseer_flaw_reaction_prompt, overseer_system_prompt,
    overseer_talkback_user_prompt, parse_ai_verdict_resilient, parse_overseer_reply_resilient,
    AiVerdict,
};
use crate::auth::{AiBackendKind, AuthMethod, PlayerAiConfig};
use crate::blueprint::{parse_blueprint_resilient, ChunkBlueprint, ChunkCoord};
use crate::flaw::{CaptureTargetSnapshot, FlawCategory};
use crate::logging::{log_event, LogLevel};
use crate::narrative::OverseerReply;
use crate::Difficulty;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("external AI backend is disabled or missing credentials")]
    NotConfigured,
    #[error("HTTP request error: {0}")]
    Http(String),
    #[error("provider HTTP {status}: {body}")]
    ProviderStatus { status: u16, body: String },
    #[error("failed to parse provider response: {0}")]
    Parse(String),
}

/// Unified asynchronous AI client supporting OpenAI-compatible, Gemini, and Claude APIs
/// with API Keys, player-provided OAuth tokens, Vision PNGs, and A.R.I.A. narrative reactions.
#[derive(Clone)]
pub struct AiService {
    client: reqwest::Client,
}

impl AiService {
    pub fn new() -> Result<Self, AiError> {
        let client = reqwest::Client::builder()
            .user_agent("LucidShutter/0.2.0")
            .timeout(Duration::from_secs(24))
            .build()
            .map_err(|e| AiError::Http(e.to_string()))?;
        Ok(Self { client })
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.client
    }

    pub async fn generate_chunk(
        &self,
        cfg: &PlayerAiConfig,
        coord: ChunkCoord,
        neighbors: &str,
        difficulty: Difficulty,
        act: u8,
        subject_number: u32,
    ) -> Result<ChunkBlueprint, AiError> {
        if !cfg.is_external_ai_ready() {
            return Err(AiError::NotConfigured);
        }
        let started = Instant::now();
        let sys = chunk_generation_system_prompt(cfg.language);
        let usr = chunk_generation_user_prompt(coord, neighbors, difficulty, act, subject_number);
        let text = self.complete_prompt(cfg, &sys, &usr, None, 400).await?;
        let bp = parse_blueprint_resilient(&text).map_err(AiError::Parse)?;
        log_event(
            LogLevel::Info,
            "ai",
            format!(
                "generated chunk ({}, {}) act={} via {} in {}ms (theme={})",
                coord.x,
                coord.z,
                act,
                cfg.model,
                started.elapsed().as_millis(),
                bp.theme.label()
            ),
        );
        Ok(bp)
    }

    pub async fn judge_capture(
        &self,
        cfg: &PlayerAiConfig,
        snapshot: &CaptureTargetSnapshot,
    ) -> Result<AiVerdict, AiError> {
        if !cfg.is_external_ai_ready() {
            return Err(AiError::NotConfigured);
        }
        let started = Instant::now();
        let sys = judge_system_prompt(cfg.language);
        let usr = judge_user_prompt(snapshot);
        let img = if cfg.vision_enabled {
            snapshot.screenshot_png_base64.as_deref()
        } else {
            None
        };
        let text = self.complete_prompt(cfg, &sys, &usr, img, 240).await?;
        let verdict = parse_ai_verdict_resilient(&text).map_err(AiError::Parse)?;
        log_event(
            LogLevel::Info,
            "ai",
            format!(
                "judged capture at ({}, {}) in {}ms -> valid={} ({})",
                snapshot.chunk.x,
                snapshot.chunk.z,
                started.elapsed().as_millis(),
                verdict.valid,
                verdict.title
            ),
        );
        Ok(verdict)
    }

    /// Ask A.R.I.A. to react dynamically over the intercom to a newly proven flaw.
    pub async fn overseer_react_flaw(
        &self,
        cfg: &PlayerAiConfig,
        subject_number: u32,
        act: u8,
        instability: f32,
        category: FlawCategory,
        flaw_title: &str,
    ) -> Result<OverseerReply, AiError> {
        if !cfg.is_external_ai_ready() {
            return Err(AiError::NotConfigured);
        }
        let sys = overseer_system_prompt(cfg.language);
        let usr = overseer_flaw_reaction_prompt(
            subject_number,
            act,
            instability,
            category,
            flaw_title,
        );
        let text = self.complete_prompt(cfg, &sys, &usr, None, 180).await?;
        parse_overseer_reply_resilient(&text).map_err(AiError::Parse)
    }

    /// Handle a player's direct intercom talk-back message to A.R.I.A.
    #[allow(clippy::too_many_arguments)]
    pub async fn overseer_talkback(
        &self,
        cfg: &PlayerAiConfig,
        subject_number: u32,
        act: u8,
        instability: f32,
        heart_rate_bpm: f32,
        history: &str,
        player_message: &str,
    ) -> Result<OverseerReply, AiError> {
        if !cfg.is_external_ai_ready() {
            return Err(AiError::NotConfigured);
        }
        let sys = overseer_system_prompt(cfg.language);
        let usr = overseer_talkback_user_prompt(
            subject_number,
            act,
            instability,
            heart_rate_bpm,
            history,
            player_message,
        );
        let text = self.complete_prompt(cfg, &sys, &usr, None, 200).await?;
        parse_overseer_reply_resilient(&text).map_err(AiError::Parse)
    }

    async fn complete_prompt(
        &self,
        cfg: &PlayerAiConfig,
        system_prompt: &str,
        user_prompt: &str,
        png_base64: Option<&str>,
        max_tokens: u32,
    ) -> Result<String, AiError> {
        match cfg.backend {
            AiBackendKind::OfflineProcedural => Err(AiError::NotConfigured),
            AiBackendKind::OpenAiCompatible => {
                self.call_openai_compat(cfg, system_prompt, user_prompt, png_base64, max_tokens)
                    .await
            }
            AiBackendKind::Gemini => {
                self.call_gemini(cfg, system_prompt, user_prompt, png_base64, max_tokens)
                    .await
            }
            AiBackendKind::Claude => {
                self.call_claude(cfg, system_prompt, user_prompt, png_base64, max_tokens)
                    .await
            }
        }
    }

    async fn call_openai_compat(
        &self,
        cfg: &PlayerAiConfig,
        system_prompt: &str,
        user_prompt: &str,
        png_base64: Option<&str>,
        max_tokens: u32,
    ) -> Result<String, AiError> {
        let base = cfg.base_url.trim().trim_end_matches('/');
        let url = if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        };

        let user_content = if let Some(b64) = png_base64 {
            json!([
                { "type": "text", "text": user_prompt },
                {
                    "type": "image_url",
                    "image_url": { "url": format!("data:image/png;base64,{b64}") }
                }
            ])
        } else {
            json!(user_prompt)
        };

        let body = json!({
            "model": cfg.model.trim(),
            "temperature": 0.78,
            "max_tokens": max_tokens,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_content }
            ]
        });

        let mut req = self.client.post(&url).json(&body);
        if let Some(cred) = cfg.active_credential() {
            req = req.bearer_auth(cred);
        }
        if base.contains("openrouter.ai") {
            req = req
                .header(
                    "HTTP-Referer",
                    "https://github.com/Jay-Void-BA/lucid-shutter",
                )
                .header("X-Title", "Lucid Shutter");
        }

        let resp = req.send().await.map_err(|e| AiError::Http(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: truncate_for_log(&text, 240),
            });
        }

        let parsed: Value =
            serde_json::from_str(&text).map_err(|e| AiError::Parse(e.to_string()))?;
        parsed["choices"][0]["message"]["content"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| AiError::Parse("missing choices[0].message.content".to_string()))
    }

    async fn call_gemini(
        &self,
        cfg: &PlayerAiConfig,
        system_prompt: &str,
        user_prompt: &str,
        png_base64: Option<&str>,
        max_tokens: u32,
    ) -> Result<String, AiError> {
        let base = cfg.base_url.trim().trim_end_matches('/');
        let model = cfg.model.trim();
        let mut url = format!("{base}/models/{model}:generateContent");

        let mut parts = vec![json!({ "text": user_prompt })];
        if let Some(b64) = png_base64 {
            parts.push(json!({
                "inline_data": {
                    "mime_type": "image/png",
                    "data": b64
                }
            }));
        }

        let body = json!({
            "system_instruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": {
                "temperature": 0.78,
                "maxOutputTokens": max_tokens
            }
        });

        let mut req = match cfg.auth_method {
            AuthMethod::ApiKey => {
                let key = cfg.active_credential().ok_or(AiError::NotConfigured)?;
                url = format!("{url}?key={key}");
                self.client.post(&url)
            }
            AuthMethod::OAuth => {
                let token = cfg.active_credential().ok_or(AiError::NotConfigured)?;
                self.client.post(&url).bearer_auth(token)
            }
        };
        req = req.json(&body);

        let resp = req.send().await.map_err(|e| AiError::Http(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: truncate_for_log(&text, 240),
            });
        }

        let parsed: Value =
            serde_json::from_str(&text).map_err(|e| AiError::Parse(e.to_string()))?;
        parsed["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| AiError::Parse("missing Gemini candidate text".to_string()))
    }

    async fn call_claude(
        &self,
        cfg: &PlayerAiConfig,
        system_prompt: &str,
        user_prompt: &str,
        png_base64: Option<&str>,
        max_tokens: u32,
    ) -> Result<String, AiError> {
        let base = cfg.base_url.trim().trim_end_matches('/');
        let url = if base.ends_with("/messages") {
            base.to_string()
        } else {
            format!("{base}/messages")
        };

        let mut blocks = vec![json!({ "type": "text", "text": user_prompt })];
        if let Some(b64) = png_base64 {
            blocks.push(json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": "image/png",
                    "data": b64
                }
            }));
        }

        let body = json!({
            "model": cfg.model.trim(),
            "max_tokens": max_tokens,
            "system": system_prompt,
            "messages": [{ "role": "user", "content": blocks }]
        });

        let cred = cfg.active_credential().ok_or(AiError::NotConfigured)?;
        let mut req = self
            .client
            .post(&url)
            .header("anthropic-version", "2023-06-01")
            .json(&body);
        req = match cfg.auth_method {
            AuthMethod::ApiKey => req.header("x-api-key", cred),
            AuthMethod::OAuth => req.bearer_auth(cred),
        };

        let resp = req.send().await.map_err(|e| AiError::Http(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: truncate_for_log(&text, 240),
            });
        }

        let parsed: Value =
            serde_json::from_str(&text).map_err(|e| AiError::Parse(e.to_string()))?;
        parsed["content"][0]["text"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| AiError::Parse("missing Claude content[0].text".to_string()))
    }
}

fn truncate_for_log(raw: &str, max_chars: usize) -> String {
    let mut out: String = raw.chars().take(max_chars).collect();
    if raw.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
