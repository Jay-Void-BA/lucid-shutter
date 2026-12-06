use bevy::prelude::*;
use dream_core::auth::PlayerAiConfig;
use dream_core::blueprint::ChunkCoord;
use dream_core::director::DreamDirector;
use dream_core::flaw::{CaptureTargetSnapshot, DreamRunProgress, FlawCategory};
use dream_core::logging::LogLevel;
use dream_core::stamina::HumanStamina;

/// High-level screen & gameplay states for Lucid Shutter.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    #[default]
    Title,
    Settings,
    Playing,
    Judging,
    Awakening,
    Bedroom,
}

/// Active editable text field inside Settings or Judging modals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTextField {
    BaseUrl,
    Model,
    ApiKey,
    OAuthClientId,
    OAuthClientSecret,
    OAuthAuthUrl,
    OAuthTokenUrl,
    OAuthScope,
    OAuthManualCode,
    JudgeReason,
}

/// Mobile virtual touch control state (works on Android, iOS, and touch screens).
#[derive(Resource, Default)]
pub struct TouchControls {
    pub move_touch_id: Option<u64>,
    pub move_origin: Vec2,
    pub move_axis: Vec2,
    pub look_touch_id: Option<u64>,
    pub look_last: Vec2,
    pub look_delta: Vec2,
    pub sprint_toggled: bool,
    pub show_touch_hud: bool,
}

/// Handheld camera aiming, zoom, flash, and currently scanned target info.
#[derive(Resource)]
pub struct LucidCameraState {
    pub raised: bool,
    pub aim_blend: f32,
    pub flash_timer: f32,
    pub scanned_label: String,
    pub scanned_sign_text: Option<String>,
    pub pending_capture: Option<CaptureTargetSnapshot>,
    pub selected_tag: FlawCategory,
    pub reason_input: String,
    pub awaiting_ai_judge: bool,
    pub awaiting_screenshot: bool,
}

impl Default for LucidCameraState {
    fn default() -> Self {
        Self {
            raised: false,
            aim_blend: 0.0,
            flash_timer: 0.0,
            scanned_label: String::new(),
            scanned_sign_text: None,
            pending_capture: None,
            selected_tag: FlawCategory::PhysicalAnomaly,
            reason_input: String::new(),
            awaiting_ai_judge: false,
            awaiting_screenshot: false,
        }
    }
}

/// Ephemeral banner toast shown during gameplay (verdicts, mutations, stamina warnings).
#[derive(Resource, Default)]
pub struct ToastNotice {
    pub text: String,
    pub color: Color,
    pub timer: f32,
}

impl ToastNotice {
    pub fn show(&mut self, text: impl Into<String>, color: Color, secs: f32) {
        self.text = text.into();
        self.color = color;
        self.timer = secs;
    }
}

/// State for the toggleable maintenance log panel (`F3` or top-right `LOG` button).
#[derive(Resource)]
pub struct LogPanelState {
    pub visible: bool,
    pub filter_tier: LogLevel,
}

impl Default for LogPanelState {
    fn default() -> Self {
        Self {
            visible: false,
            filter_tier: LogLevel::Info,
        }
    }
}

/// Core mutable game session holding config, world director, physiology, and run progress.
#[derive(Resource)]
pub struct GameSession {
    pub config: PlayerAiConfig,
    pub director: DreamDirector,
    pub stamina: HumanStamina,
    pub progress: DreamRunProgress,
    pub seed: u64,
    pub active_field: Option<ActiveTextField>,
    pub oauth_status: String,
    pub oauth_manual_code: String,
    pub oauth_device_prompt: Option<(String, String)>,
    pub awakening_timer: f32,
    pub current_ambient: String,
    pub current_chunk: ChunkCoord,
}

impl GameSession {
    pub fn new(config: PlayerAiConfig) -> Self {
        let seed = 0x51A7_E00D_u64;
        let diff = config.difficulty;
        Self {
            config,
            director: DreamDirector::new(seed, diff),
            stamina: HumanStamina::new(),
            progress: DreamRunProgress::new(),
            seed,
            active_field: None,
            oauth_status: "Provide your own API Key or OAuth Client ID (zero repo secrets)."
                .to_string(),
            oauth_manual_code: String::new(),
            oauth_device_prompt: None,
            awakening_timer: 0.0,
            current_ambient: "Warm chlorine air hangs beneath pale ceiling panels.".to_string(),
            current_chunk: ChunkCoord::new(0, 0),
        }
    }

    pub fn start_fresh_dream(&mut self) {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.director = DreamDirector::new(self.seed, self.config.difficulty);
        self.stamina = HumanStamina::new();
        self.progress = DreamRunProgress::new();
        self.awakening_timer = 0.0;
        self.current_chunk = ChunkCoord::new(0, 0);
        self.current_ambient = "Warm chlorine air hangs beneath pale ceiling panels.".to_string();
    }
}
