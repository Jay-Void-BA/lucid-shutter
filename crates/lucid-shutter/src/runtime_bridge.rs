use std::io::Cursor;
use std::sync::Mutex;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STD;
use base64::Engine;
use bevy::prelude::*;
use crossbeam_channel::{unbounded, Receiver, Sender};
use dream_core::ai::prompts::AiVerdict;
use dream_core::ai::AiService;
use dream_core::auth::device_flow::{poll_device_token, start_device_flow};
use dream_core::auth::pkce::{
    await_loopback_code_on, bind_loopback_listener, build_pkce_session, exchange_code_for_token,
    open_browser_url, parse_callback_code, PkceSession,
};
use dream_core::auth::{OAuthConfig, OAuthPreset, PlayerAiConfig};
use dream_core::blueprint::{ChunkBlueprint, ChunkCoord};
use dream_core::flaw::{CaptureTargetSnapshot, FlawCategory};
use dream_core::logging::{log_event, LogLevel};
use dream_core::narrative::{
    evaluate_talkback_offline, offline_flaw_reaction, NarrativeState, OverseerReply, SubjectArchive,
};
use dream_core::procedural::generate_procedural_chunk;
use dream_core::Difficulty;
use image::ImageFormat;
use tokio::task::JoinHandle;

/// Messages returned asynchronously from the background Tokio runtime to Bevy ECS.
pub enum AsyncEvent {
    ChunkReady {
        run_id: u64,
        coord: ChunkCoord,
        blueprint: ChunkBlueprint,
    },
    ChunkFailed {
        run_id: u64,
        coord: ChunkCoord,
        reason: String,
    },
    ScreenshotEncoded {
        run_id: u64,
        capture_nonce: u64,
        png_base64: Option<String>,
    },
    JudgeVerdict {
        run_id: u64,
        judge_nonce: u64,
        snapshot: CaptureTargetSnapshot,
        verdict: Result<AiVerdict, String>,
    },
    OverseerBroadcast {
        run_id: u64,
        reply: OverseerReply,
        from_talkback: bool,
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
    oauth_task: Mutex<Option<JoinHandle<()>>>,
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
            oauth_task: Mutex::new(None),
        }
    }

    fn abort_oauth_task(&self) {
        if let Ok(mut guard) = self.oauth_task.lock() {
            if let Some(prev) = guard.take() {
                prev.abort();
            }
        }
    }

    fn replace_oauth_task(&self, handle: JoinHandle<()>) {
        if let Ok(mut guard) = self.oauth_task.lock() {
            if let Some(prev) = guard.take() {
                prev.abort();
            }
            *guard = Some(handle);
        }
    }

    pub fn poll_events(&self) -> Vec<AsyncEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    /// Downscale & PNG-encode a captured Bevy `Image` on a background blocking thread so the render
    /// thread never hitches on mobile or desktop (and handles BGRA/RGBA format conversion safely).
    pub fn spawn_screenshot_encode(&self, run_id: u64, capture_nonce: u64, img: Image) {
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let encoded = (|| -> Option<String> {
                let dyn_img = img.try_into_dynamic().ok()?;
                let resized = dyn_img.thumbnail(512, 512);
                let mut png_bytes = Vec::new();
                resized
                    .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
                    .ok()?;
                Some(BASE64_STD.encode(png_bytes))
            })();
            let _ = tx.send(AsyncEvent::ScreenshotEncoded {
                run_id,
                capture_nonce,
                png_base64: encoded,
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_chunk_generation(
        &self,
        run_id: u64,
        cfg: PlayerAiConfig,
        coord: ChunkCoord,
        neighbors: String,
        seed: u64,
        difficulty: Difficulty,
        act: u8,
        subject_number: u32,
        archive: SubjectArchive,
    ) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        self.runtime.spawn(async move {
            if cfg.is_external_ai_ready() {
                match ai
                    .generate_chunk(&cfg, coord, &neighbors, difficulty, act, subject_number)
                    .await
                {
                    Ok(blueprint) => {
                        let _ = tx.send(AsyncEvent::ChunkReady {
                            run_id,
                            coord,
                            blueprint,
                        });
                    }
                    Err(err) => {
                        let _ = tx.send(AsyncEvent::ChunkFailed {
                            run_id,
                            coord,
                            reason: err.to_string(),
                        });
                    }
                }
            } else {
                let delay_ms = match difficulty {
                    Difficulty::Lucid => 950,
                    Difficulty::Liminal => 720,
                    Difficulty::Abyss => 500,
                };
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                let blueprint =
                    generate_procedural_chunk(coord, seed, difficulty, act, cfg.language, &archive);
                let _ = tx.send(AsyncEvent::ChunkReady {
                    run_id,
                    coord,
                    blueprint,
                });
            }
        });
    }

    pub fn spawn_ai_judge(
        &self,
        run_id: u64,
        judge_nonce: u64,
        cfg: PlayerAiConfig,
        snapshot: CaptureTargetSnapshot,
    ) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        self.runtime.spawn(async move {
            let verdict = ai
                .judge_capture(&cfg, &snapshot)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AsyncEvent::JudgeVerdict {
                run_id,
                judge_nonce,
                snapshot,
                verdict,
            });
        });
    }

    /// Ask A.R.I.A. to react dynamically to a newly proven flaw (external AI or offline persona).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_overseer_flaw_reaction(
        &self,
        run_id: u64,
        cfg: PlayerAiConfig,
        subject_number: u32,
        act: u8,
        instability: f32,
        category: FlawCategory,
        flaw_title: String,
    ) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        let lang = cfg.language;
        self.runtime.spawn(async move {
            let reply = if cfg.is_external_ai_ready() {
                match ai
                    .overseer_react_flaw(
                        &cfg,
                        subject_number,
                        act,
                        instability,
                        category,
                        &flaw_title,
                    )
                    .await
                {
                    Ok(r) => r,
                    Err(err) => {
                        log_event(
                            LogLevel::Warn,
                            "aria",
                            format!("AI reaction fallback: {err}"),
                        );
                        offline_flaw_reaction(act, category, subject_number, lang)
                    }
                }
            } else {
                offline_flaw_reaction(act, category, subject_number, lang)
            };
            let _ = tx.send(AsyncEvent::OverseerBroadcast {
                run_id,
                reply,
                from_talkback: false,
            });
        });
    }

    /// Send a player intercom talk-back message to A.R.I.A. (external AI or offline heuristic).
    pub fn spawn_overseer_talkback(
        &self,
        run_id: u64,
        cfg: PlayerAiConfig,
        narrative: NarrativeState,
        heart_rate_bpm: f32,
        player_message: String,
    ) {
        let tx = self.tx.clone();
        let ai = self.ai.clone();
        let lang = cfg.language;
        self.runtime.spawn(async move {
            let reply = if cfg.is_external_ai_ready() {
                let hist = narrative.compact_history_summary();
                match ai
                    .overseer_talkback(
                        &cfg,
                        narrative.subject_number,
                        narrative.act,
                        narrative.instability,
                        heart_rate_bpm,
                        &hist,
                        &player_message,
                    )
                    .await
                {
                    Ok(r) => r,
                    Err(err) => {
                        log_event(
                            LogLevel::Warn,
                            "aria",
                            format!("AI talkback fallback: {err}"),
                        );
                        evaluate_talkback_offline(&narrative, &player_message, lang)
                    }
                }
            } else {
                tokio::time::sleep(Duration::from_millis(280)).await;
                evaluate_talkback_offline(&narrative, &player_message, lang)
            };
            let _ = tx.send(AsyncEvent::OverseerBroadcast {
                run_id,
                reply,
                from_talkback: true,
            });
        });
    }

    pub fn spawn_oauth_login(&self, oauth_cfg: OAuthConfig) {
        // Cancel any prior OAuth loopback listener and clear stale PKCE secrets first!
        self.abort_oauth_task();
        if let Ok(mut guard) = self.active_pkce.lock() {
            *guard = None;
        }

        let tx = self.tx.clone();
        let client = self.ai.http_client().clone();

        if oauth_cfg.preset == OAuthPreset::GitHubDeviceFlow
            || !oauth_cfg.device_code_url.trim().is_empty()
        {
            let handle = self.runtime.spawn(async move {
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
            self.replace_oauth_task(handle);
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

        let port = if oauth_cfg.redirect_port == 0 {
            14555
        } else {
            oauth_cfg.redirect_port
        };

        // Bind loopback TCP listener INSIDE the async task BEFORE launching the browser so fast
        // redirects never hit ERR_CONNECTION_REFUSED and cancelled sockets release cleanly!
        let handle = self.runtime.spawn(async move {
            let mut listener_res = bind_loopback_listener(port).await;
            if listener_res.is_err() {
                tokio::time::sleep(Duration::from_millis(80)).await;
                listener_res = bind_loopback_listener(port).await;
            }
            let listener = match listener_res {
                Ok(l) => l,
                Err(err) => {
                    let _ = open_browser_url(&session.authorize_url);
                    let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                        "Loopback unavailable ({err}). Open URL then paste callback code: {}",
                        session.authorize_url
                    )));
                    return;
                }
            };

            let opened = open_browser_url(&session.authorize_url);
            if opened {
                let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                    "Browser opened. Waiting on 127.0.0.1:{port}/callback..."
                )));
            } else {
                let _ = tx.send(AsyncEvent::OAuthStatus(format!(
                    "Open URL then paste callback code: {}",
                    session.authorize_url
                )));
            }

            let expected_state = if session.preset == OAuthPreset::OpenRouterPkce {
                None
            } else {
                Some(session.state.as_str())
            };
            match await_loopback_code_on(listener, expected_state, Duration::from_secs(180)).await {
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
                        "Loopback ended ({err}). You can paste callback code manually."
                    )));
                }
            }
        });
        self.replace_oauth_task(handle);
    }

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

        let expected_state = if session.preset == OAuthPreset::OpenRouterPkce {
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

        // Consume PKCE session and cancel any lingering loopback listener!
        if let Ok(mut guard) = self.active_pkce.lock() {
            *guard = None;
        }
        let mut exchange_cfg = oauth_cfg;
        exchange_cfg.preset = session.preset;

        let handle = self.runtime.spawn(async move {
            let _ = tx.send(AsyncEvent::OAuthStatus(
                "Exchanging manual PKCE code...".to_string(),
            ));
            match exchange_code_for_token(
                &client,
                &exchange_cfg,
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
        self.replace_oauth_task(handle);
    }
}

impl Default for RuntimeBridge {
    fn default() -> Self {
        Self::new()
    }
}
