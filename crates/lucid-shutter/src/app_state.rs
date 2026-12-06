use std::collections::HashMap;

use bevy::prelude::*;
use dream_core::auth::PlayerAiConfig;
use dream_core::blueprint::ChunkCoord;
use dream_core::director::DreamDirector;
use dream_core::flaw::{CaptureTargetSnapshot, DreamRunProgress, FlawCategory};
use dream_core::logging::LogLevel;
use dream_core::narrative::{NarrativeState, SubjectArchive};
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

/// Minecraft Bedrock-inspired clean tabbed settings categories (fits small phones effortlessly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    AiAndAuth,
    ControlsAndTouch,
    GameAndLogs,
}

/// Active editable text field across Settings, Judging, Intercom Comms, and Ending Console.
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
    TalkBackInput,
    EndingNoteInput,
}

/// Logical touch HUD zones hit-tested per finger ID for true 3+ finger multi-touch!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TouchZoneKind {
    JoystickPad,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    DPadSprint,
    BtnSprint,
    BtnCamera,
    BtnShutter,
    BtnComms,
    BtnMenu,
    BtnLog,
}

/// Per-finger multi-touch role tracked simultaneously by `touch.id`.
#[derive(Debug, Clone, Copy)]
pub enum TouchRole {
    Joystick { origin: Vec2 },
    DPad { dir: Vec2, sprint: bool },
    Look { last: Vec2 },
    Action(TouchZoneKind),
}

/// Multi-touch mobile controller resource supporting simultaneous movement, camera look, and buttons.
#[derive(Resource, Default)]
pub struct TouchControls {
    pub active_fingers: HashMap<u64, TouchRole>,
    pub move_axis: Vec2,
    pub joystick_visual_offset: Vec2,
    pub look_delta: Vec2,
    pub sprint_toggled: bool,
    pub joystick_auto_sprint: bool,
    pub hardware_touch_detected: bool,
    pub show_touch_hud: bool,
    pub pending_shutter_tap: bool,
    pub pending_comms_tap: bool,
    pub pending_menu_tap: bool,
    pub pending_log_tap: bool,
    pub hud_touch_debounce: f32,
}

/// Handheld camera aiming, zoom, flash, screenshot capture sequencing, and scanned target info.
#[derive(Resource)]
pub struct LucidCameraState {
    pub raised: bool,
    pub aim_blend: f32,
    pub flash_timer: f32,
    pub scanned_label: String,
    pub scanned_sign_text: Option<String>,
    pub pending_capture: Option<CaptureTargetSnapshot>,
    /// True while waiting 1-2 frames in `Playing` for clean 3D screenshot before opening `Judging`.
    pub waiting_for_clean_screenshot: bool,
    pub screenshot_wait_timer: f32,
    pub selected_tag: FlawCategory,
    pub reason_input: String,
    pub awaiting_ai_judge: bool,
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
            waiting_for_clean_screenshot: false,
            screenshot_wait_timer: 0.0,
            selected_tag: FlawCategory::PhysicalAnomaly,
            reason_input: String::new(),
            awaiting_ai_judge: false,
        }
    }
}

/// Ephemeral banner toast shown at the bottom of the screen.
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

/// State for the toggleable maintenance log panel (`F3` or top-center `LOG` button).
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

/// Intercom talk-back overlay state (allows arguing with A.R.I.A. mid-dream via keyboard or touch).
#[derive(Resource, Default)]
pub struct CommsOverlayState {
    pub open: bool,
    pub draft: String,
    pub awaiting_reply: bool,
}

/// Core mutable game session holding config, archive, narrative, director, stamina, and progress.
#[derive(Resource)]
pub struct GameSession {
    pub config: PlayerAiConfig,
    pub archive: SubjectArchive,
    pub narrative: NarrativeState,
    pub director: DreamDirector,
    pub stamina: HumanStamina,
    pub progress: DreamRunProgress,
    pub seed: u64,
    pub settings_tab: SettingsTab,
    pub active_field: Option<ActiveTextField>,
    pub prev_active_field: Option<ActiveTextField>,
    pub ime_preedit: String,
    pub show_virtual_kb: bool,
    pub oauth_status: String,
    pub oauth_manual_code: String,
    pub oauth_device_prompt: Option<(String, String)>,
    pub awakening_timer: f32,
    pub current_ambient: String,
    pub current_chunk: ChunkCoord,
    pub spatial_loop_cooldown: f32,
}

impl GameSession {
    pub fn new(config: PlayerAiConfig, archive: SubjectArchive) -> Self {
        let seed = 0x51A7_E00D_u64;
        let diff = config.difficulty;
        let lang = config.language;
        let subj = archive.next_subject_number;
        Self {
            director: DreamDirector::new(seed, diff, lang, archive.clone()),
            narrative: NarrativeState::new(subj, lang),
            config,
            archive,
            stamina: HumanStamina::new(),
            progress: DreamRunProgress::new(),
            seed,
            settings_tab: SettingsTab::AiAndAuth,
            active_field: None,
            prev_active_field: None,
            ime_preedit: String::new(),
            show_virtual_kb: false,
            oauth_status: "Player-provided API Key / OAuth (zero repo secrets).".to_string(),
            oauth_manual_code: String::new(),
            oauth_device_prompt: None,
            awakening_timer: 0.0,
            current_ambient: String::new(),
            current_chunk: ChunkCoord::new(0, 0),
            spatial_loop_cooldown: 0.0,
        }
    }

    pub fn start_fresh_dream(&mut self) {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let subj = self.archive.next_subject_number;
        let lang = self.config.language;
        self.narrative = NarrativeState::new(subj, lang);
        self.director = DreamDirector::new(
            self.seed,
            self.config.difficulty,
            lang,
            self.archive.clone(),
        );
        self.stamina = HumanStamina::new();
        self.progress = DreamRunProgress::new();
        self.awakening_timer = 0.0;
        self.current_chunk = ChunkCoord::new(0, 0);
        self.current_ambient.clear();
        self.spatial_loop_cooldown = 0.0;
    }
}
