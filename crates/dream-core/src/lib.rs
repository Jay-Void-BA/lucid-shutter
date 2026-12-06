pub mod ai;
pub mod auth;
pub mod blueprint;
pub mod director;
pub mod flaw;
pub mod logging;
pub mod procedural;
pub mod stamina;

use serde::{Deserialize, Serialize};

/// Width and depth (in meters) of each square liminal dream chunk.
pub const CHUNK_SIZE: f32 = 12.0;

/// Number of confirmed flaws required to trigger Lucid Awakening.
pub const TARGET_FLAWS: usize = 5;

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

    /// How many chunks ahead of the player the director requests in advance.
    pub fn prefetch_radius_chunks(self) -> i32 {
        match self {
            Self::Lucid => 1,
            Self::Liminal => 2,
            Self::Abyss => 3,
        }
    }

    /// Duration (seconds) a chunk remains visibly in its wireframe Weaving phase.
    pub fn weaving_duration_secs(self) -> f32 {
        match self {
            Self::Lucid => 3.2,
            Self::Liminal => 2.2,
            Self::Abyss => 1.3,
        }
    }

    /// Seconds between out-of-sight Non-Euclidean behind-the-back mutations.
    pub fn mutation_interval_secs(self) -> f32 {
        match self {
            Self::Lucid => 18.0,
            Self::Liminal => 11.0,
            Self::Abyss => 6.5,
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

    /// Subtle emissive clue strength on flaws (higher on Easy, zero on Hard).
    pub fn flaw_hint_glow(self) -> f32 {
        match self {
            Self::Lucid => 0.40,
            Self::Liminal => 0.14,
            Self::Abyss => 0.0,
        }
    }
}

/// Build the shared cross-platform rustls HTTP client used for AI providers and OAuth flows.
pub fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent("LucidShutter/0.1.0")
        .build()
}
