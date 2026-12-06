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
    NonEuclideanMutation,
    SemanticViolation,
    #[serde(other)]
    PhysicalAnomaly,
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
        let safe_amt = if amount.is_finite() {
            amount.max(0.0)
        } else {
            0.0
        };
        let base = if self.assimilation.is_finite() {
            self.assimilation
        } else {
            0.0
        };
        self.assimilation = (base + safe_amt).clamp(0.0, 100.0);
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
    lang: Language,
) -> JudgeOutcome {
    let zh = lang == Language::Chinese;
    let dup_msg = || {
        if zh {
            "该处破绽已归档，重复拍摄会推高同化度。".to_string()
        } else {
            "Already archived. Repeating evidence raises assimilation.".to_string()
        }
    };

    let key = snapshot.dedup_key();
    if captured_keys.contains(&key) {
        return JudgeOutcome::InstantRejected {
            assimilation_added: difficulty.false_capture_assimilation() * 0.5,
            dream_comment: dup_msg(),
        };
    }

    let weave_key = format!("weave:{}:{}", snapshot.chunk.x, snapshot.chunk.z);
    let ne_room_key = format!("ne_room:{}:{}", snapshot.chunk.x, snapshot.chunk.z);

    // 1) Catching AI terrain while still Pending/Weaving, or explicit WeavingGlitch seam prop
    //    (even during the 1-frame window when chunk_state just settled). Do NOT intercept real
    //    embedded prop anomalies in a 95%-woven room unless the player explicitly tagged WeavingGlitch.
    let is_weaving_chunk = matches!(
        snapshot.chunk_state,
        ChunkLifecycle::Pending | ChunkLifecycle::Weaving { .. }
    );
    let wants_weaving_capture = snapshot.prop_anomaly == AnomalyKind::WeavingGlitch
        || (is_weaving_chunk
            && (snapshot.prop_anomaly == AnomalyKind::None
                || (snapshot.player_tag == FlawCategory::WeavingGlitch
                    && !captured_keys.contains(&weave_key))));
    if wants_weaving_capture {
        if captured_keys.contains(&weave_key) {
            return JudgeOutcome::InstantRejected {
                assimilation_added: difficulty.false_capture_assimilation() * 0.5,
                dream_comment: dup_msg(),
            };
        }
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: weave_key,
            category: FlawCategory::WeavingGlitch,
            title: if zh {
                format!(
                    "未完成梦境接缝 ({}, {})",
                    snapshot.chunk.x, snapshot.chunk.z
                )
            } else {
                format!(
                    "Unfinished Dream Seam ({}, {})",
                    snapshot.chunk.x, snapshot.chunk.z
                )
            },
            dream_comment: if zh {
                "在墙体尚未完全固化前抓拍到正在编织的梦境接缝。".to_string()
            } else {
                "Caught the dreamer mid-render before the walls solidified.".to_string()
            },
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 2) Non-Euclidean spatial anomalies (behind-the-back shift, weeping chair, spatial loop).
    //    Unified under per-chunk `ne_room:{x}:{z}` so one mutated/NE room never yields double flaws!
    let room_level_ne = snapshot.prop_anomaly == AnomalyKind::None
        && (snapshot.chunk_was_mutated || snapshot.chunk_has_non_euclidean)
        && snapshot.player_tag == FlawCategory::NonEuclideanMutation;
    if snapshot.prop_anomaly.is_non_euclidean() || room_level_ne {
        if captured_keys.contains(&ne_room_key) {
            return JudgeOutcome::InstantRejected {
                assimilation_added: difficulty.false_capture_assimilation() * 0.5,
                dream_comment: dup_msg(),
            };
        }
        let comment = snapshot.flaw_hint.clone().unwrap_or_else(|| {
            if zh {
                "已证实非欧几里得空间折叠或背后改写。".to_string()
            } else {
                "Non-Euclidean spatial distortion confirmed.".to_string()
            }
        });
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: ne_room_key,
            category: FlawCategory::NonEuclideanMutation,
            title: if zh {
                format!("非欧空间折叠 ({}, {})", snapshot.chunk.x, snapshot.chunk.z)
            } else {
                format!(
                    "Non-Euclidean Fold ({}, {})",
                    snapshot.chunk.x, snapshot.chunk.z
                )
            },
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 3) Physical / spatial anomalies (gravity, ceiling stairs, backwards clock, Escher tilt).
    if snapshot.prop_anomaly.is_physical_anomaly() {
        let title = if zh {
            format!("物理违常 ({}, {})", snapshot.chunk.x, snapshot.chunk.z)
        } else {
            snapshot
                .prop_kind
                .map(|k| format!("Anomalous {}", k.label()))
                .unwrap_or_else(|| "Spatial Anomaly".to_string())
        };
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
    //    Block farming normal props inside an already-claimed mutated/NE room via custom reasons.
    let has_custom_reason = !snapshot.player_reason.trim().is_empty();
    let is_semantic = snapshot.prop_anomaly == AnomalyKind::SemanticPlaque;
    if !is_semantic
        && (snapshot.chunk_was_mutated || snapshot.chunk_has_non_euclidean)
        && captured_keys.contains(&ne_room_key)
    {
        return JudgeOutcome::InstantRejected {
            assimilation_added: difficulty.false_capture_assimilation() * 0.5,
            dream_comment: dup_msg(),
        };
    }
    if ai_enabled && (is_semantic || has_custom_reason) {
        return JudgeOutcome::NeedsAiJudge(snapshot.clone());
    }

    if is_semantic {
        let comment = snapshot
            .flaw_hint
            .clone()
            .or_else(|| snapshot.prop_text.clone())
            .unwrap_or_else(|| {
                if zh {
                    "设施铭牌包含自相矛盾的梦境逻辑文本。".to_string()
                } else {
                    "Uncanny facility signage contradicted reality.".to_string()
                }
            });
        return JudgeOutcome::InstantAccepted(FlawEvidence {
            index: next_index,
            dedup_key: key,
            category: FlawCategory::SemanticViolation,
            title: if zh {
                "荒诞设施铭牌".to_string()
            } else {
                "Impossible Signage".to_string()
            },
            dream_comment: comment,
            captured_at_secs: elapsed_secs,
            judged_by_ai: false,
        });
    }

    // 5) Normal decoy / empty wall -> dream backlash.
    JudgeOutcome::InstantRejected {
        assimilation_added: difficulty.false_capture_assimilation(),
        dream_comment: if zh {
            "这只是正常校准设施，同化度上升。".to_string()
        } else {
            "Ordinary calibration prop. Assimilation rising.".to_string()
        },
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
    fn capturing_weaving_terrain_succeeds_once_then_dedups() {
        let mut snap = base_snapshot();
        snap.chunk_state = ChunkLifecycle::Weaving { progress: 0.4 };
        let mut keys = HashSet::new();
        let res = evaluate_capture_hybrid(
            &snap,
            &keys,
            true,
            Difficulty::Liminal,
            5.0,
            1,
            Language::English,
        );
        let ev = match res {
            JudgeOutcome::InstantAccepted(ev) => ev,
            other => panic!("expected first acceptance, got {other:?}"),
        };
        keys.insert(ev.dedup_key);
        // Aiming at a different prop in the same weaving chunk MUST be rejected as duplicate!
        snap.prop_id = Some("p2".to_string());
        let second = evaluate_capture_hybrid(
            &snap,
            &keys,
            true,
            Difficulty::Liminal,
            5.5,
            2,
            Language::English,
        );
        assert!(matches!(second, JudgeOutcome::InstantRejected { .. }));
    }

    #[test]
    fn mutated_room_non_euclidean_dedups_across_normal_props() {
        let mut snap = base_snapshot();
        snap.chunk_was_mutated = true;
        snap.player_tag = FlawCategory::NonEuclideanMutation;
        let mut keys = HashSet::new();
        let first = evaluate_capture_hybrid(
            &snap,
            &keys,
            false,
            Difficulty::Liminal,
            8.0,
            1,
            Language::Chinese,
        );
        let ev = match first {
            JudgeOutcome::InstantAccepted(ev) => ev,
            other => panic!("expected first acceptance, got {other:?}"),
        };
        keys.insert(ev.dedup_key);
        snap.prop_id = Some("other_normal_prop".to_string());
        let second = evaluate_capture_hybrid(
            &snap,
            &keys,
            false,
            Difficulty::Liminal,
            9.0,
            2,
            Language::Chinese,
        );
        assert!(matches!(second, JudgeOutcome::InstantRejected { .. }));
    }

    #[test]
    fn weeping_chair_registers_as_non_euclidean() {
        let mut snap = base_snapshot();
        snap.prop_anomaly = AnomalyKind::WeepingShift;
        let keys = HashSet::new();
        let res = evaluate_capture_hybrid(
            &snap,
            &keys,
            false,
            Difficulty::Liminal,
            7.0,
            1,
            Language::English,
        );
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
        assert!(!prog.apply_backlash(f32::NAN));
        assert_eq!(prog.assimilation, 40.0);
        assert!(prog.apply_backlash(65.0));
        assert_eq!(prog.ending, Some(EndingKind::DeepAssimilation));
    }

    #[test]
    fn non_euclidean_prop_and_room_share_chunk_dedup_key() {
        let mut snap = base_snapshot();
        snap.prop_anomaly = AnomalyKind::WeepingShift;
        snap.chunk_has_non_euclidean = true;
        let mut keys = HashSet::new();
        let first = evaluate_capture_hybrid(
            &snap,
            &keys,
            true,
            Difficulty::Liminal,
            10.0,
            1,
            Language::English,
        );
        let ev = match first {
            JudgeOutcome::InstantAccepted(ev) => ev,
            other => panic!("expected first acceptance, got {other:?}"),
        };
        keys.insert(ev.dedup_key);

        // Capturing a normal prop in the same NE room (even with custom reason) must NOT farm a 2nd flaw!
        let mut normal_prop = base_snapshot();
        normal_prop.prop_id = Some("pillar_0".to_string());
        normal_prop.chunk_has_non_euclidean = true;
        normal_prop.player_tag = FlawCategory::NonEuclideanMutation;
        normal_prop.player_reason = "room shifted".to_string();
        let second = evaluate_capture_hybrid(
            &normal_prop,
            &keys,
            true,
            Difficulty::Liminal,
            11.0,
            2,
            Language::English,
        );
        assert!(matches!(second, JudgeOutcome::InstantRejected { .. }));
    }
}
