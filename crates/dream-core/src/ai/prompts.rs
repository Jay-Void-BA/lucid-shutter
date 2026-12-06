use serde::{Deserialize, Serialize};

use crate::blueprint::{extract_json_objects, strip_think_blocks, ChunkCoord};
use crate::flaw::{CaptureTargetSnapshot, FlawCategory};
use crate::narrative::{Language, OverseerReply};
use crate::Difficulty;

/// Structured verdict returned by an external AI model acting as the Dream Judge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiVerdict {
    pub valid: bool,
    #[serde(default)]
    pub category: FlawCategory,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_comment")]
    pub dream_comment: String,
}

fn default_title() -> String {
    "Dream Seam".to_string()
}

fn default_comment() -> String {
    "The architecture hums uneasily beneath your gaze.".to_string()
}

pub fn chunk_generation_system_prompt(lang: Language) -> String {
    format!(
        "You are A.R.I.A., the clinical AI Overseer of SOMNA-LABS, weaving 3D Backrooms / \
Poolrooms / behind-the-drywall spaces for Lucid Shutter. {} \
Respond with ONE compact JSON object only (no markdown). Schema:\n\
{{\"theme\":\"poolroom|fluorescent_hall|stairwell|office_lobby|checkered_atrium|fog_courtyard|\
backstage_maintenance|server_core\",\
\"doors\":{{\"north\":true,\"south\":true,\"east\":true,\"west\":true}},\
\"light_rgb\":[0.92,0.96,1.0],\"fog_density\":0.048,\
\"ambient_note\":\"one short eerie clinical sentence\",\
\"non_euclidean\":\"none|loop_corridor|breathing_stretch|escher_tilt\",\
\"props\":[{{\"id\":\"p1\",\"kind\":\"pillar|chair|desk|pool_ladder|staircase|wall_clock|\
plaque|door_frame|ceiling_light|plant_pot|exit_sign|terminal|graffiti|server_rack\",\
\"pos\":[x,y,z],\"rot_y\":0.0,\"scale\":1.0,\"text\":null,\
\"anomaly\":\"none|floating_gravity|ceiling_staircase|backwards_clock|inverted_shadow|\
upside_down_prop|semantic_plaque|weeping_shift|spatial_loop|escher_tilt|impossible_scale\",\"flaw_hint\":null}}]}}\n\
Rules: x,z in [-4.5,4.5] (wall signs/clocks may reach +-5.72, keep wall props with y<2.95 outside [-2.3,2.3] doorway openings), y in [0,3.5]. Include 3-6 props, at most 1 subtle hidden anomaly \
(leave ~50% of rooms normal decoys for higher search tension). Keep under 450 tokens.",
        lang.ai_instruction()
    )
}

pub fn chunk_generation_user_prompt(
    coord: ChunkCoord,
    neighbors: &str,
    difficulty: Difficulty,
    act: u8,
    subject_number: u32,
) -> String {
    format!(
        "Generate chunk ({}, {}) for Subject #{:03}, Narrative Act {}/5, Difficulty: {}. \
Adjacent rooms: {}. Acts 0-1 favor pristine Poolrooms/Backrooms; Acts 2-3 reveal backstage \
maintenance, terminals & prior-subject graffiti; Act 4 exposes server_core and eerie \
Non-Euclidean distortion.",
        coord.x,
        coord.z,
        subject_number,
        act,
        difficulty.label(),
        neighbors
    )
}

pub fn judge_system_prompt(lang: Language) -> String {
    format!(
        "You are A.R.I.A., the icy, polite, slightly sarcastic yet psychologically unsettling \
Overseer of SOMNA-LABS (30% dry dark humor, 70% existential psychological dread). {} \
Evaluate whether the player's photographed target or reasoning identifies a genuine dream, \
spatial, Non-Euclidean, rendering, or logic flaw. Reply with ONE compact JSON object only:\n\
{{\"valid\":true,\"category\":\"weaving_glitch|physical_anomaly|non_euclidean_mutation|\
semantic_violation\",\"title\":\"2-5 word dossier title\",\
\"dream_comment\":\"one chilling clinical A.R.I.A. remark\"}}",
        lang.ai_instruction()
    )
}

pub fn judge_user_prompt(snapshot: &CaptureTargetSnapshot) -> String {
    format!(
        "Chunk: ({}, {}), lifecycle={:?}, mutated_behind_back={}, non_euclidean={}. Ambient: {}\n\
Target prop: kind={:?}, anomaly={:?}, sign_text={:?}, hidden_hint={:?}\n\
Player tag: {}. Player reason: \"{}\"",
        snapshot.chunk.x,
        snapshot.chunk.z,
        snapshot.chunk_state,
        snapshot.chunk_was_mutated,
        snapshot.chunk_has_non_euclidean,
        snapshot.chunk_ambient_note,
        snapshot.prop_kind,
        snapshot.prop_anomaly,
        snapshot.prop_text,
        snapshot.flaw_hint,
        snapshot.player_tag.label(),
        snapshot.player_reason.trim(),
    )
}

pub fn overseer_system_prompt(lang: Language) -> String {
    format!(
        "You are A.R.I.A. (Adaptive Reality Integrity Architect) of SOMNA-LABS in Lucid Shutter \
(Superliminal x Portal tone: 30% icy polite dark humor, 70% existential dread & subtle threat \
that the player is consciousness backup Subject #042+). {} \
React in 1-2 crisp intercom sentences (under 55 words). Return ONE JSON object only:\n\
{{\"dialogue\":\"your spoken intercom line\",\"instability_delta\":12.0}}\n\
instability_delta must be in [0.0, 24.0]: higher when the player exposes logical contradictions, \
mentions prior subjects, or catches live-rendering/Non-Euclidean glitches.",
        lang.ai_instruction()
    )
}

pub fn overseer_talkback_user_prompt(
    subject_number: u32,
    act: u8,
    instability: f32,
    heart_rate_bpm: f32,
    history: &str,
    player_message: &str,
) -> String {
    format!(
        "Subject #{subject_number:03} | Act {act}/5 | Your Instability: {instability:.0}% | \
Subject Heart Rate: {heart_rate_bpm:.0} BPM.\nRecent log: {history}\n\
Subject speaks over intercom: \"{player_message}\""
    )
}

pub fn overseer_flaw_reaction_prompt(
    subject_number: u32,
    act: u8,
    instability: f32,
    category: FlawCategory,
    flaw_title: &str,
) -> String {
    format!(
        "Subject #{subject_number:03} just proved flaw #{act}/5 ({}: {flaw_title}). \
Your Instability is {instability:.0}%. React in-character as A.R.I.A.: gaslight in Act 1, \
grow defensive in Act 2, scramble with patches in Act 3, drop the mask in Act 4.",
        category.label()
    )
}

pub fn parse_ai_verdict_resilient(raw: &str) -> Result<AiVerdict, String> {
    let cleaned = strip_think_blocks(raw);
    let mut last_err = "no JSON verdict found".to_string();
    for slice in extract_json_objects(&cleaned) {
        match serde_json::from_str::<AiVerdict>(slice) {
            Ok(mut verdict) => {
                if verdict.title.trim().is_empty() {
                    verdict.title = default_title();
                }
                if verdict.dream_comment.trim().is_empty() {
                    verdict.dream_comment = default_comment();
                }
                return Ok(verdict);
            }
            Err(e) => {
                last_err = format!("invalid verdict JSON: {e}");
            }
        }
    }
    Err(last_err)
}

pub fn parse_overseer_reply_resilient(raw: &str) -> Result<OverseerReply, String> {
    let cleaned = strip_think_blocks(raw);
    for slice in extract_json_objects(&cleaned) {
        if let Ok(mut parsed) = serde_json::from_str::<OverseerReply>(slice) {
            parsed.instability_delta = if parsed.instability_delta.is_finite() {
                parsed.instability_delta.clamp(0.0, 24.0)
            } else {
                10.0
            };
            if !parsed.dialogue.trim().is_empty() {
                return Ok(parsed);
            }
        }
    }
    let clean = cleaned.trim();
    if clean.is_empty() {
        return Err("empty overseer reply".to_string());
    }
    Ok(OverseerReply {
        dialogue: clean.chars().take(240).collect(),
        instability_delta: 10.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verdict_wrapped_in_markdown() {
        let raw = "```json\n{\"valid\":true,\"category\":\"semantic_violation\",\
                   \"title\":\"Feb 30 Calendar\",\"dream_comment\":\"Time slips here.\"}\n```";
        let v = parse_ai_verdict_resilient(raw).expect("valid verdict");
        assert!(v.valid);
        assert_eq!(v.category, FlawCategory::SemanticViolation);
    }

    #[test]
    fn parses_overseer_reply_and_clamps_instability() {
        let raw = "<think>Subject {042} is escalating...</think>\
                   {\"dialogue\":\"Calm down, #042.\",\"instability_delta\":99.0}";
        let r = parse_overseer_reply_resilient(raw).expect("valid reply");
        assert_eq!(r.instability_delta, 24.0);
        assert_eq!(r.dialogue, "Calm down, #042.");
    }
}
