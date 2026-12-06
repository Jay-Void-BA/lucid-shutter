pub mod device_flow;
pub mod pkce;

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::logging::{log_event, redact_secret, LogLevel};
use crate::narrative::{Language, SubjectArchive};
use crate::Difficulty;

/// Selectable mobile touch locomotion styles inspired by Minecraft Bedrock Edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TouchControlScheme {
    /// Floating/fixed virtual thumbstick (push forward past 82% to auto-sprint).
    #[default]
    Joystick,
    /// Classic Bedrock 4-way translucent directional D-Pad with slide-between-arrows support.
    DPad,
}

impl TouchControlScheme {
    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Joystick, Language::Chinese) => "摇杆 + 上推冲刺",
            (Self::DPad, Language::Chinese) => "十字方向键 (MC基岩风)",
            (Self::Joystick, Language::English) => "Joystick + Push-Sprint",
            (Self::DPad, Language::English) => "Classic D-Pad (Bedrock)",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Joystick => Self::DPad,
            Self::DPad => Self::Joystick,
        }
    }
}

/// Customizable mobile touch HUD settings persisted locally per player.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchSettings {
    #[serde(default)]
    pub scheme: TouchControlScheme,
    #[serde(default)]
    pub left_handed: bool,
    #[serde(default = "default_btn_scale")]
    pub button_scale: f32,
    #[serde(default = "default_touch_sens")]
    pub look_sensitivity: f32,
    #[serde(default)]
    pub force_show_touch_hud: bool,
}

fn default_btn_scale() -> f32 {
    1.0
}

fn default_touch_sens() -> f32 {
    0.0052
}

impl Default for TouchSettings {
    fn default() -> Self {
        Self {
            scheme: TouchControlScheme::Joystick,
            left_handed: false,
            button_scale: default_btn_scale(),
            look_sensitivity: default_touch_sens(),
            force_show_touch_hud: false,
        }
    }
}

/// Supported external AI model backends plus the built-in offline procedural engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiBackendKind {
    #[default]
    OfflineProcedural,
    OpenAiCompatible,
    Gemini,
    Claude,
}

impl AiBackendKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::OfflineProcedural => "Offline Procedural Dream (No Key)",
            Self::OpenAiCompatible => "OpenAI-Compatible / Custom URL",
            Self::Gemini => "Google Gemini",
            Self::Claude => "Anthropic Claude",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::OfflineProcedural => Self::OpenAiCompatible,
            Self::OpenAiCompatible => Self::Gemini,
            Self::Gemini => Self::Claude,
            Self::Claude => Self::OfflineProcedural,
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OfflineProcedural => "",
            Self::OpenAiCompatible => "https://api.openai.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::Claude => "https://api.anthropic.com/v1",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::OfflineProcedural => "procedural-liminal-v2",
            Self::OpenAiCompatible => "gpt-4o-mini",
            Self::Gemini => "gemini-2.0-flash",
            Self::Claude => "claude-3-5-haiku-latest",
        }
    }
}

/// Authentication mechanism chosen by the player at runtime (zero secrets in repo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    #[default]
    ApiKey,
    OAuth,
}

impl AuthMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::ApiKey => "API Key",
            Self::OAuth => "OAuth 2.0",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::ApiKey => Self::OAuth,
            Self::OAuth => Self::ApiKey,
        }
    }
}

/// Mainstream OAuth provider presets configured at runtime with the player's own credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OAuthPreset {
    #[default]
    OpenRouterPkce,
    GitHubDeviceFlow,
    GooglePkce,
    CustomOAuth2,
}

impl OAuthPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenRouterPkce => "OpenRouter (PKCE)",
            Self::GitHubDeviceFlow => "GitHub Models (Device Flow)",
            Self::GooglePkce => "Google Gemini (PKCE)",
            Self::CustomOAuth2 => "Custom OAuth 2.0",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::OpenRouterPkce => Self::GitHubDeviceFlow,
            Self::GitHubDeviceFlow => Self::GooglePkce,
            Self::GooglePkce => Self::CustomOAuth2,
            Self::CustomOAuth2 => Self::OpenRouterPkce,
        }
    }

    pub fn apply_defaults(self, oauth: &mut OAuthConfig, cfg: &mut PlayerAiConfig) {
        oauth.preset = self;
        match self {
            Self::OpenRouterPkce => {
                oauth.auth_url = "https://openrouter.ai/auth".to_string();
                oauth.token_url = "https://openrouter.ai/api/v1/auth/keys".to_string();
                oauth.device_code_url.clear();
                oauth.scope.clear();
                cfg.backend = AiBackendKind::OpenAiCompatible;
                cfg.base_url = "https://openrouter.ai/api/v1".to_string();
                cfg.model = "openai/gpt-4o-mini".to_string();
            }
            Self::GitHubDeviceFlow => {
                oauth.auth_url = "https://github.com/login/oauth/authorize".to_string();
                oauth.token_url = "https://github.com/login/oauth/access_token".to_string();
                oauth.device_code_url = "https://github.com/login/device/code".to_string();
                oauth.scope = "read:user".to_string();
                cfg.backend = AiBackendKind::OpenAiCompatible;
                cfg.base_url = "https://models.inference.ai.azure.com".to_string();
                cfg.model = "gpt-4o-mini".to_string();
            }
            Self::GooglePkce => {
                oauth.auth_url = "https://accounts.google.com/o/oauth2/v2/auth".to_string();
                oauth.token_url = "https://oauth2.googleapis.com/token".to_string();
                oauth.device_code_url.clear();
                oauth.scope =
                    "https://www.googleapis.com/auth/generative-language.retriever".to_string();
                cfg.backend = AiBackendKind::Gemini;
                cfg.base_url = AiBackendKind::Gemini.default_base_url().to_string();
                cfg.model = AiBackendKind::Gemini.default_model().to_string();
            }
            Self::CustomOAuth2 => {}
        }
    }
}

/// Player-supplied OAuth 2.0 configuration and local tokens (never stored in the repo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthConfig {
    pub preset: OAuthPreset,
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub device_code_url: String,
    pub scope: String,
    pub redirect_port: u16,
    pub access_token: String,
    pub refresh_token: String,
}

impl Default for OAuthConfig {
    fn default() -> Self {
        Self {
            preset: OAuthPreset::OpenRouterPkce,
            client_id: String::new(),
            client_secret: String::new(),
            auth_url: "https://openrouter.ai/auth".to_string(),
            token_url: "https://openrouter.ai/api/v1/auth/keys".to_string(),
            device_code_url: String::new(),
            scope: String::new(),
            redirect_port: 14555,
            access_token: String::new(),
            refresh_token: String::new(),
        }
    }
}

/// Full player runtime configuration persisted exclusively in OS private user storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerAiConfig {
    pub backend: AiBackendKind,
    pub auth_method: AuthMethod,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub vision_enabled: bool,
    pub oauth: OAuthConfig,
    pub difficulty: Difficulty,
    pub log_level: LogLevel,
    pub mouse_sensitivity: f32,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub touch: TouchSettings,
}

impl Default for PlayerAiConfig {
    fn default() -> Self {
        Self {
            backend: AiBackendKind::OfflineProcedural,
            auth_method: AuthMethod::ApiKey,
            base_url: AiBackendKind::OpenAiCompatible
                .default_base_url()
                .to_string(),
            model: AiBackendKind::OpenAiCompatible.default_model().to_string(),
            api_key: String::new(),
            vision_enabled: true,
            oauth: OAuthConfig::default(),
            difficulty: Difficulty::Liminal,
            log_level: LogLevel::Info,
            mouse_sensitivity: 0.0024,
            language: Language::Chinese,
            touch: TouchSettings::default(),
        }
    }
}

impl PlayerAiConfig {
    pub fn active_credential(&self) -> Option<&str> {
        let raw = match self.auth_method {
            AuthMethod::ApiKey => self.api_key.trim(),
            AuthMethod::OAuth => self.oauth.access_token.trim(),
        };
        if raw.is_empty() {
            None
        } else {
            Some(raw)
        }
    }

    pub fn is_external_ai_ready(&self) -> bool {
        if self.backend == AiBackendKind::OfflineProcedural {
            return false;
        }
        if self.active_credential().is_some() {
            return true;
        }
        let url = self.base_url.to_ascii_lowercase();
        url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1")
    }

    pub fn redacted_credential_summary(&self) -> String {
        match self.active_credential() {
            Some(cred) => redact_secret(cred),
            None => "[none]".to_string(),
        }
    }
}

pub fn config_file_path() -> Option<PathBuf> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        directories::ProjectDirs::from("com", "LucidShutter", "LucidShutter")
            .map(|dirs| dirs.config_dir().join("player_config.json"))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Some(std::env::temp_dir().join("lucid-shutter-player-config.json"))
    }
}

pub fn archive_file_path() -> Option<PathBuf> {
    config_file_path().map(|p| p.with_file_name("subject_archive.json"))
}

pub fn load_player_config() -> PlayerAiConfig {
    let mut cfg = config_file_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<PlayerAiConfig>(&raw).ok())
        .unwrap_or_default();

    if cfg.api_key.is_empty() {
        if let Ok(key) = std::env::var("LUCID_AI_API_KEY") {
            if !key.trim().is_empty() {
                cfg.api_key = key.trim().to_string();
                if cfg.backend == AiBackendKind::OfflineProcedural {
                    cfg.backend = AiBackendKind::OpenAiCompatible;
                }
            }
        }
    }
    if let Ok(base_url) = std::env::var("LUCID_AI_BASE_URL") {
        if !base_url.trim().is_empty() {
            cfg.base_url = base_url.trim().to_string();
        }
    }
    if let Ok(model) = std::env::var("LUCID_AI_MODEL") {
        if !model.trim().is_empty() {
            cfg.model = model.trim().to_string();
        }
    }
    cfg
}

pub fn save_player_config(cfg: &PlayerAiConfig) -> Result<PathBuf, String> {
    let path = config_file_path().ok_or_else(|| "unable to resolve OS config path".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("failed to serialize config: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("failed to write config: {e}"))?;
    log_event(
        LogLevel::Info,
        "auth",
        format!(
            "saved config (backend={}, lang={}, touch={:?}, cred={})",
            cfg.backend.label(),
            cfg.language.label(),
            cfg.touch.scheme,
            cfg.redacted_credential_summary()
        ),
    );
    Ok(path)
}

pub fn load_subject_archive() -> SubjectArchive {
    archive_file_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<SubjectArchive>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_subject_archive(archive: &SubjectArchive) -> Result<(), String> {
    let path = archive_file_path().ok_or_else(|| "unable to resolve archive path".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(archive)
        .map_err(|e| format!("failed to serialize archive: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("failed to write archive: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localhost_proxy_works_without_api_key() {
        let mut cfg = PlayerAiConfig::default();
        assert!(!cfg.is_external_ai_ready());
        cfg.backend = AiBackendKind::OpenAiCompatible;
        cfg.base_url = "http://127.0.0.1:11434/v1".to_string();
        assert!(cfg.is_external_ai_ready());
    }

    #[test]
    fn oauth_presets_configure_endpoints_cleanly() {
        let mut cfg = PlayerAiConfig::default();
        let mut oauth = OAuthConfig::default();
        OAuthPreset::GitHubDeviceFlow.apply_defaults(&mut oauth, &mut cfg);
        assert_eq!(oauth.preset, OAuthPreset::GitHubDeviceFlow);
        assert!(oauth.device_code_url.contains("github.com/login/device"));
    }
}
