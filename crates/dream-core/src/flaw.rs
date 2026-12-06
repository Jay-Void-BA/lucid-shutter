use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::blueprint::{AnomalyKind, ChunkCoord, PropKind};
use crate::director::ChunkLifecycle;
use crate::{Difficulty, TARGET_FLAWS};

/// Four player-facing flaw categories selectable in the Lucid Camera HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlawCategory {
    #[default]
    WeavingGlitch,
    PhysicalAnomaly,
    NonEuclideanMutation,
    SemanticViolation,
}

impl FlawCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::WeavingGlitch => "Terrain Generating Glitch",
            Self::PhysicalAnomaly => "Physics / Spatial Error",
            Self::NonEuclideanMutation => "Shifted Behind My Back",
            Self::SemanticViolation => "Absurd Sign / Logic Error",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::WeavingGlitch => Self::PhysicalAnomaly,
            Self::PhysicalAnomaly => Self::NonEuclideanMutation,
            Self::NonEuclideanMutation => Self::SemanticViolation,
            Self::SemanticViolation => Self::WeavingGlitch,
        }
    }
}

/// Snapshot of what the handheld Lucid Camera captured when the shutter fired.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureTargetSnapshot {
    pub chunk: ChunkCoord,
    pub chunk_state: ChunkLifecycle,
    pub prop_id: Option<String>,
    pub prop_kind: Option<PropKind>,
    pub prop_anomaly: AnomalyKind,
    pub prop_text: Option<String>,
    pub flaw_hint: Option<String>,
    pub chunk_was_mutated: bool,
    pub chunk_ambient_note: String,
    pub player_tag: FlawCategory,
    pub player_reason: String,
    /// Optional Base64-encoded PNG screenshot attached when Vision AI is enabled.
    pub screenshot_png_base64: Option<String>,
}

impl CaptureTargetSnapshot {
    /// Stable deduplication key so the same prop or weaving chunk cannot be photographed twice.
    pub fn dedup_key(&self) -> String {
        if let Some(id) = &self.prop_id {
            format!("prop:{}:{}:{id}", self.chunk.x, self.chunk.z)
        } else {
            format!("chunk:{}:{}", self.chunk.x, self.chunk.z)
        }
    }
}

/// Confirmed flaw record displayed on the Awakening Polaroid Evidence gallery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlawEvidence {
    pub index: usize,
    pub dedup_key: String,
    pub category: FlawCategory,
    pub title: String,
    pub dream_comment: String,
    pub captured_at_secs: f32,
    pub judged_by_ai: bool,
}

/// Result of running the hybrid local-first judge on a camera shutter capture.
#[derive(Debug, Clone)]
pub enum JudgeOutcome {
    InstantAccepted(FlawEvidence),
    InstantRejected {
        assimilation_added: f32,
        dream_comment: String,
    },
    NeedsAiJudge(CaptureTargetSnapshot),
}

/// Which awakening path broke the dream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AwakeningKind {
    /// Found 5 confirmed dream flaws and dismantled the illusion.
    LucidAnalysis,
    /// Sprinted fast enough to breach the ungenerated AI frontier.
    VoidBreach,
}

/// Mutable run progression for one dream session.
#[derive(Debug, Clone, Default)]
pub struct DreamRunProgress {
    pub evidences: Vec<FlawEvidence>,
    pub captured_keys: HashSet<String>,
    pub assimilation: f32,
    pub backlash_timer: f32,
    pub elapsed_secs: f32,
    pub awakening: Option<AwakeningKind>,
    pub sixth_flaw_found: bool,
}

impl DreamRunProgress {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn flaw_count(&self) -> usize {
        self.evidences.len()
    }

    pub fn record_accepted(&mut self, mut evidence: FlawEvidence) -> bool {
        if self.captured_keys.contains(&evidence.dedup_key) {
            return false;
        }
        evidence.index = self.evidences.len() + 1;
        self.captured_keys.insert(evidence.dedup_key.clone());
        self.evidences.push(evidence);
        if self.evidences.len() >= TARGET_FLAWS {
            self.awakening = Some(AwakeningKind::LucidAnalysis);
        }
        true
    }

    /// Apply false-capture dream backlash; returns true if assimilation hit 100% (sleep reset).
    pub fn apply_backlash(&mut self, amount: f32) -> bool {
        self.assimilation = (self.assimilation + amount).min(100.0);
        self.backlash_timer = 2.6;
        self.assimilation >= 100.0
    }
}

/// Hybrid smart judge:
/// 1. Instant zero-latency verification for mid-weaving terrain, clear physical anomalies,
///    and behind-the-back Non-Euclidean shifts.
/// 2. Delegates semantic signage or player-typed custom reasons to the AI Judge when configured.
/// 3. Falls back cleanly to deterministic rule checking in offline mode.
pub fn evaluate_capture_hybrid(
    snapshot: &CaptureTargetSnapshot,
    captured_keys: &HashSet<String>,
    ai_enabled: bool,
    difficulty: Difficulty,
    elapsed_secs: f32,
    next_index: usize,
) -> JudgeOutcome {
    let key = snapshot.dedup_key();
    if captured_keys.contains(&key) {
        return JudgeOutcome::InstantRejected {
            assimilation_added: difficulty.false_capture_assimilation() * 0.5,
            dream_comment: "You already logged that seam. The dream tightens around you."
                .to_string(),
        };
    }

    // 1) Catching AI terrain while it is still Pending or Weaving is ALWAYS an instant valid flaw!
    if matches!(
        snapshot.chunk_state,
        ChunkLifecycle::Pending | ChunkLifecycle::Weaving { .. }
    ) {
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: format!("weave:{}:{}", snapshot.chunk.x, snapshot.chunk.z),
            category: FlawCategory::WeavingGlitch,
            title: format!(
                "Unfinished Dream Seam ({}, {})",
                snapshot.chunk.x, snapshot.chunk.z
            ),
            dream_comment: "Caught the dreamer mid-render before the walls could solidify."
                .to_string(),
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 2) Explicit hard physical/spatial anomaly -> instant hit.
    if snapshot.prop_anomaly.is_physical_anomaly() {
        let title = snapshot
            .prop_kind
            .map(|k| format!("Anomalous {}", k.label()))
            .unwrap_or_else(|| "Physical Anomaly".to_string());
        let comment = snapshot
            .flaw_hint
            .clone()
            .unwrap_or_else(|| snapshot.prop_anomaly.short_description().to_string());
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: key,
            category: FlawCategory::PhysicalAnomaly,
            title,
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 3) Out-of-sight Non-Euclidean rewrite -> instant hit.
    if snapshot.prop_anomaly == AnomalyKind::NonEuclideanShift
        || (snapshot.chunk_was_mutated && snapshot.player_tag == FlawCategory::NonEuclideanMutation)
    {
        let comment = snapshot
            .flaw_hint
            .clone()
            .unwrap_or_else(|| "This room changed the moment you turned your back.".to_string());
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: key,
            category: FlawCategory::NonEuclideanMutation,
            title: format!(
                "Non-Euclidean Rewrite ({}, {})",
                snapshot.chunk.x, snapshot.chunk.z
            ),
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 4) Semantic signage or custom player explanation -> route to AI Judge if online.
    let has_custom_reason = !snapshot.player_reason.trim().is_empty();
    let is_semantic = snapshot.prop_anomaly == AnomalyKind::SemanticPlaque;
    if ai_enabled && (is_semantic || has_custom_reason) {
        return JudgeOutcome::NeedsAiJudge(snapshot.clone());
    }

    if is_semantic {
        let comment = snapshot
            .flaw_hint
            .clone()
            .or_else(|| snapshot.prop_text.clone())
            .unwrap_or_else(|| "Uncanny signage broke dream plausibility.".to_string());
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: key,
            category: FlawCategory::SemanticViolation,
            title: "Impossible Signage".to_string(),
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 5) False capture -> dream backlash.
    JudgeOutcome::InstantRejected {
        assimilation_added: difficulty.false_capture_assimilation(),
        dream_comment: "Nothing seems broken here... the dream pulls harder at your mind."
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_snapshot() -> CaptureTargetSnapshot {
        CaptureTargetSnapshot {
            chunk: ChunkCoord::new(1, 0),
            chunk_state: ChunkLifecycle::Settled,
            prop_id: Some("p1".to_string()),
            prop_kind: Some(PropKind::Chair),
            prop_anomaly: AnomalyKind::None,
            prop_text: None,
            flaw_hint: None,
            chunk_was_mutated: false,
            chunk_ambient_note: "Quiet tiles.".to_string(),
            player_tag: FlawCategory::PhysicalAnomaly,
            player_reason: String::new(),
            screenshot_png_base64: None,
        }
    }

    #[test]
    fn capturing_weaving_terrain_succeeds_instantly() {
        let mut snap = base_snapshot();
        snap.chunk_state = ChunkLifecycle::Weaving { progress: 0.4 };
        let keys = HashSet::new();
        let res = evaluate_capture_hybrid(&snap, &keys, true, Difficulty::Liminal, 5.0, 1);
        assert!(matches!(res, JudgeOutcome::InstantAccepted(_)));
    }

    #[test]
    fn semantic_plaque_delegates_to_ai_when_enabled() {
        let mut snap = base_snapshot();
        snap.prop_anomaly = AnomalyKind::SemanticPlaque;
        snap.prop_text = Some("CALENDAR: FEB 30".to_string());
        let keys = HashSet::new();
        let res = evaluate_capture_hybrid(&snap, &keys, true, Difficulty::Liminal, 8.0, 1);
        assert!(matches!(res, JudgeOutcome::NeedsAiJudge(_)));

        let offline = evaluate_capture_hybrid(&snap, &keys, false, Difficulty::Liminal, 8.0, 1);
        assert!(matches!(offline, JudgeOutcome::InstantAccepted(_)));
    }

    #[test]
    fn false_capture_triggers_assimilation_penalty() {
        let snap = base_snapshot();
        let keys = HashSet::new();
        let res = evaluate_capture_hybrid(&snap, &keys, false, Difficulty::Abyss, 12.0, 1);
        match res {
            JudgeOutcome::InstantRejected {
                assimilation_added, ..
            } => assert_eq!(assimilation_added, 35.0),
            other => panic!("expected rejection, got {other:?}"),
        }
    }
}
