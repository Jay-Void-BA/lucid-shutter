use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::blueprint::{AnomalyKind, ChunkCoord, PropKind};
use crate::director::ChunkLifecycle;
use crate::narrative::{EndingKind, Language};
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
        self.label_lang(Language::English)
    }

    pub fn label_lang(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::WeavingGlitch, Language::Chinese) => "正在生成穿帮",
            (Self::PhysicalAnomaly, Language::Chinese) => "物理 / 空间异常",
            (Self::NonEuclideanMutation, Language::Chinese) => "非欧折叠 / 背后暗改",
            (Self::SemanticViolation, Language::Chinese) => "荒诞铭牌 / 逻辑违和",
            (Self::WeavingGlitch, Language::English) => "Terrain Generating Glitch",
            (Self::PhysicalAnomaly, Language::English) => "Physics / Spatial Error",
            (Self::NonEuclideanMutation, Language::English) => "Non-Euclidean / Shifted Room",
            (Self::SemanticViolation, Language::English) => "Absurd Sign / Logic Error",
        }
    }

    pub fn instability_gain(self) -> f32 {
        match self {
            Self::WeavingGlitch => 18.0,
            Self::NonEuclideanMutation => 15.0,
            Self::SemanticViolation => 11.0,
            Self::PhysicalAnomaly => 9.0,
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
    pub chunk_has_non_euclidean: bool,
    pub chunk_ambient_note: String,
    pub player_tag: FlawCategory,
    pub player_reason: String,
    pub screenshot_png_base64: Option<String>,
}

impl CaptureTargetSnapshot {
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

/// Mutable run progression for one dream session.
#[derive(Debug, Clone, Default)]
pub struct DreamRunProgress {
    pub evidences: Vec<FlawEvidence>,
    pub captured_keys: HashSet<String>,
    pub assimilation: f32,
    pub backlash_timer: f32,
    pub elapsed_secs: f32,
    pub ending: Option<EndingKind>,
    pub sixth_flaw_found: bool,
}

impl DreamRunProgress {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn flaw_count(&self) -> usize {
        self.evidences.len()
    }

    pub fn record_accepted(
        &mut self,
        mut evidence: FlawEvidence,
        five_flaw_ending: EndingKind,
    ) -> bool {
        if self.captured_keys.contains(&evidence.dedup_key) {
            return false;
        }
        evidence.index = self.evidences.len() + 1;
        self.captured_keys.insert(evidence.dedup_key.clone());
        self.evidences.push(evidence);
        if self.evidences.len() >= TARGET_FLAWS {
            self.ending = Some(five_flaw_ending);
        }
        true
    }

    /// Apply false-capture dream backlash; returns true if assimilation hit 100%.
    pub fn apply_backlash(&mut self, amount: f32) -> bool {
        self.assimilation = (self.assimilation + amount).min(100.0);
        self.backlash_timer = 2.6;
        if self.assimilation >= 100.0 {
            self.ending = Some(EndingKind::DeepAssimilation);
            true
        } else {
            false
        }
    }
}

/// Hybrid smart judge supporting mid-weave captures, Non-Euclidean spaces, physical anomalies,
/// semantic plaques, and custom player reasoning.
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
            dream_comment: "Already archived. Repeating evidence raises assimilation.".to_string(),
        };
    }

    // 1) Catching AI terrain while still Pending or Weaving -> instant hit.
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
            dream_comment: "Caught the dreamer mid-render before the walls solidified.".to_string(),
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 2) Non-Euclidean spatial anomalies (behind-the-back shift, weeping chair, spatial loop).
    if snapshot.prop_anomaly.is_non_euclidean()
        || ((snapshot.chunk_was_mutated || snapshot.chunk_has_non_euclidean)
            && snapshot.player_tag == FlawCategory::NonEuclideanMutation)
    {
        let comment = snapshot
            .flaw_hint
            .clone()
            .unwrap_or_else(|| "Non-Euclidean spatial distortion confirmed.".to_string());
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: key,
            category: FlawCategory::NonEuclideanMutation,
            title: format!(
                "Non-Euclidean Fold ({}, {})",
                snapshot.chunk.x, snapshot.chunk.z
            ),
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 3) Physical / spatial anomalies (gravity, ceiling stairs, backwards clock, Escher tilt).
    if snapshot.prop_anomaly.is_physical_anomaly() {
        let title = snapshot
            .prop_kind
            .map(|k| format!("Anomalous {}", k.label()))
            .unwrap_or_else(|| "Spatial Anomaly".to_string());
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

    // 4) Semantic signage or custom player explanation -> route to external AI if enabled.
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
            .unwrap_or_else(|| "Uncanny facility signage contradicted reality.".to_string());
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

    // 5) Normal decoy / empty wall -> dream backlash.
    JudgeOutcome::InstantRejected {
        assimilation_added: difficulty.false_capture_assimilation(),
        dream_comment: "Ordinary calibration prop. Assimilation rising.".to_string(),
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
            chunk_has_non_euclidean: false,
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
    fn weeping_chair_registers_as_non_euclidean() {
        let mut snap = base_snapshot();
        snap.prop_anomaly = AnomalyKind::WeepingShift;
        let keys = HashSet::new();
        let res = evaluate_capture_hybrid(&snap, &keys, false, Difficulty::Liminal, 7.0, 1);
        match res {
            JudgeOutcome::InstantAccepted(ev) => {
                assert_eq!(ev.category, FlawCategory::NonEuclideanMutation);
            }
            other => panic!("expected acceptance, got {other:?}"),
        }
    }

    #[test]
    fn false_capture_triggers_assimilation_and_ending_at_100() {
        let mut prog = DreamRunProgress::new();
        assert!(!prog.apply_backlash(40.0));
        assert!(prog.apply_backlash(65.0));
        assert_eq!(prog.ending, Some(EndingKind::DeepAssimilation));
    }
}
