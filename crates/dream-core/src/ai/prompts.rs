use serde::{Deserialize, Serialize};

use crate::blueprint::{extract_json_object, ChunkCoord};
use crate::flaw::{CaptureTargetSnapshot, FlawCategory};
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
    "The dream flickers under your gaze.".to_string()
}

pub fn chunk_generation_system_prompt() -> &'static str {
    "You weave 3D liminal dreamcore rooms for the game Lucid Shutter. \
Respond with ONE compact JSON object only (no markdown). Schema:\n\
{\"theme\":\"poolroom|fluorescent_hall|stairwell|office_lobby|checkered_atrium|fog_courtyard\",\
\"doors\":{\"north\":true,\"south\":true,\"east\":true,\"west\":true},\
\"light_rgb\":[0.92,0.96,1.0],\"fog_density\":0.045,\
\"ambient_note\":\"one short eerie sentence\",\
\"props\":[{\"id\":\"p1\",\"kind\":\"pillar|chair|desk|pool_ladder|staircase|wall_clock|plaque|\
door_frame|ceiling_light|plant_pot|exit_sign\",\"pos\":[x,y,z],\"rot_y\":0.0,\"scale\":1.0,\
\"text\":null,\"anomaly\":\"none|floating_gravity|ceiling_staircase|backwards_clock|\
inverted_shadow|upside_down_prop|semantic_plaque\",\"flaw_hint\":null}]}\n\
Rules: x,z in [-4.5,4.5], y in [0,3.5]. Include 3-6 props and 0 or 1 subtle dream flaw. \
Keep output under 260 tokens."
}

pub fn chunk_generation_user_prompt(
    coord: ChunkCoord,
    neighbors: &str,
    difficulty: Difficulty,
) -> String {
    format!(
        "Generate chunk ({}, {}). Difficulty: {}. Adjacent rooms: {}. \
Plant uncanny liminal architecture with at most one clever anomaly.",
        coord.x,
        coord.z,
        difficulty.label(),
        neighbors
    )
}

pub fn judge_system_prompt() -> &'static str {
    "You are the Dream Judge in Lucid Shutter. A player photographed something in an AI-woven \
liminal dream to prove it is a dream flaw. Evaluate if the target or the player's reasoning \
identifies a genuine logical, physical, architectural, semantic, or generation-seam flaw. \
Reward sharp observation even for unintended oddities, but reject normal mundane objects with \
weak reasoning. Reply with ONE compact JSON object only:\n\
{\"valid\":true,\"category\":\"weaving_glitch|physical_anomaly|non_euclidean_mutation|\
semantic_violation\",\"title\":\"2-4 word polaroid title\",\
\"dream_comment\":\"one eerie sentence reaction from the dream\"}"
}

pub fn judge_user_prompt(snapshot: &CaptureTargetSnapshot) -> String {
    format!(
        "Chunk: ({}, {}), lifecycle={:?}, mutated_behind_back={}. Ambient: {}\n\
Target prop: kind={:?}, anomaly={:?}, sign_text={:?}, hidden_hint={:?}\n\
Player tag: {}. Player reason: \"{}\"",
        snapshot.chunk.x,
        snapshot.chunk.z,
        snapshot.chunk_state,
        snapshot.chunk_was_mutated,
        snapshot.chunk_ambient_note,
        snapshot.prop_kind,
        snapshot.prop_anomaly,
        snapshot.prop_text,
        snapshot.flaw_hint,
        snapshot.player_tag.label(),
        snapshot.player_reason.trim(),
    )
}

pub fn parse_ai_verdict_resilient(raw: &str) -> Result<AiVerdict, String> {
    let slice = extract_json_object(raw).ok_or_else(|| "no JSON verdict found".to_string())?;
    let mut verdict: AiVerdict =
        serde_json::from_str(slice).map_err(|e| format!("invalid verdict JSON: {e}"))?;
    if verdict.title.trim().is_empty() {
        verdict.title = default_title();
    }
    if verdict.dream_comment.trim().is_empty() {
        verdict.dream_comment = default_comment();
    }
    Ok(verdict)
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
        assert_eq!(v.title, "Feb 30 Calendar");
    }
}
