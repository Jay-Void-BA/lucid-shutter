pub mod logging;
pub mod stamina;

use serde::{Deserialize, Serialize};

/// Difficulty levels controlling dream prefetch, anomaly subtlety, stamina curve, and backlash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Difficulty {
    /// Easy: closer prefetch boundary, forgiving stamina, clearer flaws.
    Lucid,
    /// Normal: balanced liminal tension and realistic human stamina pacing.
    #[default]
    Liminal,
    /// Hard: aggressive prefetch, harsher dream fog drag, subtle semantic and behind-the-back flaws.
    Abyss,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lucid => "Lucid (Easy)",
            Self::Liminal => "Liminal (Normal)",
            Self::Abyss => "Abyss (Hard)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Lucid => Self::Liminal,
            Self::Liminal => Self::Abyss,
            Self::Abyss => Self::Lucid,
        }
    }

    /// Base sprint speed multiplier before physiological fatigue attenuation.
    pub fn sprint_multiplier(self) -> f32 {
        match self {
            Self::Lucid => 1.65,
            Self::Liminal => 1.45,
            Self::Abyss => 1.30,
        }
    }

    /// Assimilation penalty added on a false camera capture (0..=100 scale).
    pub fn false_capture_assimilation(self) -> f32 {
        match self {
            Self::Lucid => 20.0,
            Self::Liminal => 25.0,
            Self::Abyss => 35.0,
        }
    }
}

/// Build the shared cross-platform rustls HTTP client used for AI providers and OAuth flows.
pub fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent("LucidShutter/0.1.0")
        .build()
}
