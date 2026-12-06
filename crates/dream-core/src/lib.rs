pub mod ai;
pub mod auth;
pub mod blueprint;
pub mod director;
pub mod flaw;
pub mod logging;
pub mod narrative;
pub mod procedural;
pub mod stamina;

use serde::{Deserialize, Serialize};

/// Width and depth (in meters) of each square liminal dream chunk.
pub const CHUNK_SIZE: f32 = 12.0;

/// Number of confirmed flaws required to trigger Act V finale.
pub const TARGET_FLAWS: usize = 5;

/// Difficulty levels controlling prefetch, anomaly density/subtlety, stamina, and backlash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Difficulty {
    Lucid,
    #[default]
    Liminal,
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

    pub fn prefetch_radius_chunks(self) -> i32 {
        match self {
            Self::Lucid => 1,
            Self::Liminal => 2,
            Self::Abyss => 3,
        }
    }

    pub fn weaving_duration_secs(self) -> f32 {
        match self {
            Self::Lucid => 3.0,
            Self::Liminal => 2.0,
            Self::Abyss => 1.2,
        }
    }

    pub fn mutation_interval_secs(self) -> f32 {
        match self {
            Self::Lucid => 17.0,
            Self::Liminal => 10.5,
            Self::Abyss => 6.0,
        }
    }

    pub fn sprint_multiplier(self) -> f32 {
        match self {
            Self::Lucid => 1.65,
            Self::Liminal => 1.45,
            Self::Abyss => 1.30,
        }
    }

    pub fn false_capture_assimilation(self) -> f32 {
        match self {
            Self::Lucid => 20.0,
            Self::Liminal => 25.0,
            Self::Abyss => 35.0,
        }
    }

    /// Subtle emissive clue strength: barely noticeable on Easy, ZERO glow on Normal & Hard!
    pub fn flaw_hint_glow(self) -> f32 {
        match self {
            Self::Lucid => 0.14,
            Self::Liminal => 0.0,
            Self::Abyss => 0.0,
        }
    }
}

pub fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent(concat!("LucidShutter/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(24))
        .build()
}
