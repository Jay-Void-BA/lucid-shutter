use std::sync::Mutex;
use std::time::Duration;

use bevy::prelude::*;
use crossbeam_channel::{unbounded, Receiver, Sender};
use dream_core::ai::prompts::AiVerdict;
use dream_core::ai::AiService;
use dream_core::auth::device_flow::{poll_device_token, start_device_flow};
use dream_core::auth::pkce::{
    await_loopback_code, build_pkce_session, exchange_code_for_token, open_browser_url,
    parse_callback_code, PkceSession,
};
use dream_core::auth::{OAuthConfig, OAuthPreset, PlayerAiConfig};
use dream_core::blueprint::{ChunkBlueprint, ChunkCoord};
use dream_core::flaw::CaptureTargetSnapshot;
use dream_core::logging::{log_event, LogLevel};
use dream_core::procedural::generate_procedural_chunk;
use dream_core::Difficulty;

/// Messages returned asynchronously from the background Tokio runtime to Bevy ECS.
pub enum AsyncEvent {
    ChunkReady {
        coord: ChunkCoord,
        blueprint: ChunkBlueprint,
    },
    ChunkFailed {
        coord: ChunkCoord,
        reason: String,
    },
    JudgeVerdict {
        snapshot: CaptureTargetSnapshot,
        verdict: Result<AiVerdict, String>,
    },
    OAuthStatus(String),
    OAuthDevicePrompt {
        url: String,
        user_code: String,
    },
    OAuthAuthorized {
        access_token: String,
        refresh_token: Option<String>,
    },
}

/// Bridges a background Tokio multi-thread runtime into Bevy without ever blocking rendering.
#[derive(Resource)]
pub struct RuntimeBridge {
    runtime: tokio::runtime::Runtime,
    ai: AiService,
    tx: Sender<AsyncEvent>,
    rx: Receiver<AsyncEvent>,
    active_pkce: Mutex<Option<PkceSession>>,
}

impl RuntimeBridge {
    pub fn new() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("failed to build background tokio runtime");
        let ai = AiService::new().expect("failed to build rustls AiService");
        let (tx, rx) = unbounded();
        Self {
            runtime,
            ai,
            tx,
            rx,
            active_pkce: Mutex::new(None),
        }
    }

    pub fn poll_events(&self) -> Vec<AsyncEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    /// Dispatch asynchronous chunk generation (external AI when ready, or realistic-latency
    /// procedural dream weaving when offline so players can still catch weaving seams or
    /// sprint past generation to trigger Void Breach!).
    pub fn spawn_chunk_generation(
        &self,
        cfg: PlayerAiConfig,
        coord: ChunkCoord,
        neighbors: String,
        seed: u64,
        difficulty: Difficulty,
    ) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        self.runtime.spawn(async move {
            if cfg.is_external_ai_ready() {
                match ai.generate_chunk(&cfg, coord, &neighbors, difficulty).await {
                    Ok(blueprint) => {
                        let _ = tx.send(AsyncEvent::ChunkReady { coord, blueprint });
                    }
                    Err(err) => {
                        let _ = tx.send(AsyncEvent::ChunkFailed {
                            coord,
                            reason: err.to_string(),
                        });
                    }
                }
            } else {
                // Simulate realistic AI generation delay in offline mode so both
                // mid-weave photography and outrunning the dreamer remain authentically playable.
                let delay_ms = match difficulty {
                    Difficulty::Lucid => 950,
                    Difficulty::Liminal => 700,
                    Difficulty::Abyss => 480,
                };
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                let blueprint = generate_procedural_chunk(coord, seed, difficulty);
                let _ = tx.send(AsyncEvent::ChunkReady { coord, blueprint });
            }
        });
    }

    /// Dispatch an async AI Judge evaluation (multimodal screenshot or structured text).
    pub fn spawn_ai_judge(&self, cfg: PlayerAiConfig, snapshot: CaptureTargetSnapshot) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        self.runtime.spawn(async move {
            let verdict = ai
                .judge_capture(&cfg, &snapshot)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AsyncEvent::JudgeVerdict { snapshot, verdict });
        });
    }

    /// Start OAuth 2.0 login (Device Flow for GitHub Models, or PKCE + loopback for others).
    pub fn spawn_oauth_login(&self, oauth_cfg: OAuthConfig) {
        let tx = self.tx.clone();
        let client = self.ai.http_client().clone();

        if oauth_cfg.preset == OAuthPreset::GitHubDeviceFlow
            || !oauth_cfg.device_code_url.trim().is_empty()
        {
            self.runtime.spawn(async move {
                let _ = tx.send(AsyncEvent::OAuthStatus(
                    "Requesting OAuth Device Authorization code...".to_string(),
                ));
                match start_device_flow(&client, &oauth_cfg).await {
                    Ok(prompt) => {
                        let opened = open_browser_url(&prompt.verification_uri);
                        let _ = tx.send(AsyncEvent::OAuthDevicePrompt {
                            url: prompt.verification_uri.clone(),
                            user_code: prompt.user_code.clone(),
                        });
                        let msg = if opened {
                            format!(
                                "Browser opened! Enter code {} at {}",
                                prompt.user_code, prompt.verification_uri
                            )
                        } else {
                            format!(
                                "Open {} and enter code: {}",
                                prompt.verification_uri, prompt.user_code
                            )
                        };
                        let _ = tx.send(AsyncEvent::OAuthStatus(msg));
                        match poll_device_token(&client, &oauth_cfg, &prompt).await {
                            Ok((access_token, refresh_token)) => {
                                let _ = tx.send(AsyncEvent::OAuthAuthorized {
                                    access_token,
                                    refresh_token,
                                });
                            }
                            Err(err) => {
                                let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                                    "Device flow error: {err}"
                                )));
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(AsyncEvent::OAuthStatus(format!("OAuth error: {err}")));
                    }
                }
            });
            return;
        }

        let session = match build_pkce_session(&oauth_cfg) {
            Ok(s) => s,
            Err(err) => {
                let _ = tx.send(AsyncEvent::OAuthStatus(err));
                return;
            }
        };

        if let Ok(mut guard) = self.active_pkce.lock() {
            *guard = Some(session.clone());
        }

        let opened = open_browser_url(&session.authorize_url);
        let port = if oauth_cfg.redirect_port == 0 {
            14555
        } else {
            oauth_cfg.redirect_port
        };

        if opened {
            let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                "Browser opened. Waiting on 127.0.0.1:{port}/callback..."
            )));
        } else {
            let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                "Open auth URL in browser, then paste callback code below: {}",
                session.authorize_url
            )));
        }

        self.runtime.spawn(async move {
            let expected_state = if oauth_cfg.preset == OAuthPreset::OpenRouterPkce {
                None
            } else {
                Some(session.state.as_str())
            };
            match await_loopback_code(port, expected_state, Duration::from_secs(180)).await {
                Ok(code) => {
                    let _ = tx.send(AsyncEvent::OAuthStatus(
                        "Callback received! Exchanging PKCE code...".to_string(),
                    ));
                    match exchange_code_for_token(
                        &client,
                        &oauth_cfg,
                        &code,
                        &session.code_verifier,
                        &session.redirect_uri,
                    )
                    .await
                    {
                        Ok(res) => {
                            let _ = tx.send(AsyncEvent::OAuthAuthorized {
                                access_token: res.access_token,
                                refresh_token: res.refresh_token,
                            });
                        }
                        Err(err) => {
                            log_event(LogLevel::Error, "oauth", &err);
                            let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                                "Token exchange failed: {err}"
                            )));
                        }
                    }
                }
                Err(err) => {
                    log_event(LogLevel::Warn, "oauth", &err);
                    let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                        "Loopback skipped/timed out ({err}). You can paste code manually."
                    )));
                }
            }
        });
    }

    /// Complete PKCE manually from a pasted callback URL or code (ideal for Android/iOS).
    pub fn spawn_manual_pkce_exchange(&self, oauth_cfg: OAuthConfig, raw_input: String) {
        let tx = self.tx.clone();
        let client = self.ai.http_client().clone();
        let session = self.active_pkce.lock().ok().and_then(|g| g.clone());
        let Some(session) = session else {
            let _ = tx.send(AsyncEvent::OAuthStatus(
                "Start OAuth Login first to generate a PKCE session.".to_string(),
            ));
            return;
        };

        let expected_state = if oauth_cfg.preset == OAuthPreset::OpenRouterPkce {
            None
        } else {
            Some(session.state.as_str())
        };
        let code = match parse_callback_code(&raw_input, expected_state) {
            Ok(c) => c,
            Err(err) => {
                let _ = tx.send(AsyncEvent::OAuthStatus(format!("Invalid callback: {err}")));
                return;
            }
        };

        self.runtime.spawn(async move {
            let _ = tx.send(AsyncEvent::OAuthStatus(
                "Exchanging manual PKCE code...".to_string(),
            ));
            match exchange_code_for_token(
                &client,
                &oauth_cfg,
                &code,
                &session.code_verifier,
                &session.redirect_uri,
            )
            .await
            {
                Ok(res) => {
                    let _ = tx.send(AsyncEvent::OAuthAuthorized {
                        access_token: res.access_token,
                        refresh_token: res.refresh_token,
                    });
                }
                Err(err) => {
                    let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                        "Manual exchange failed: {err}"
                    )));
                }
            }
        });
    }
}

impl Default for RuntimeBridge {
    fn default() -> Self {
        Self::new()
    }
}
