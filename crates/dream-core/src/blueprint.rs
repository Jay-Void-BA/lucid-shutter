use serde::{Deserialize, Serialize};

use crate::CHUNK_SIZE;

/// Discrete grid coordinate for a 12m x 12m dream chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ChunkCoord {
    pub x: i32,
    pub z: i32,
}

impl ChunkCoord {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    pub fn from_world(x: f32, z: f32) -> Self {
        Self {
            x: (x / CHUNK_SIZE).round() as i32,
            z: (z / CHUNK_SIZE).round() as i32,
        }
    }

    pub fn world_center(self) -> [f32; 2] {
        [self.x as f32 * CHUNK_SIZE, self.z as f32 * CHUNK_SIZE]
    }

    pub fn chebyshev_distance(self, other: Self) -> i32 {
        (self.x - other.x).abs().max((self.z - other.z).abs())
    }

    pub fn neighbors(self) -> [Self; 4] {
        [
            Self::new(self.x, self.z - 1),
            Self::new(self.x, self.z + 1),
            Self::new(self.x + 1, self.z),
            Self::new(self.x - 1, self.z),
        ]
    }
}

/// Visual theme for procedurally built Backrooms, Poolrooms, and SOMNA-LABS backstage spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomTheme {
    /// Level 0 Backrooms: damp mono-yellow patterned wallpaper, acoustic drop ceiling, stained carpet.
    FluorescentHall,
    /// Concrete liminal stairwell with cold industrial railing feel.
    Stairwell,
    /// SOMNA-LABS clinical white/sage reception and testing lobby.
    OfficeLobby,
    /// Checkered marble atrium with grand columns.
    CheckeredAtrium,
    /// Open-ceiling foggy tile courtyard.
    FogCourtyard,
    /// Act 2+ behind-the-drywall maintenance corridor: bare concrete, pipes, hazard stripes, terminals.
    BackstageMaintenance,
    /// Act 4+ deep facility server core: dark conduits, red emergency lights, exposed architecture.
    ServerCore,
    /// Level 37 Poolrooms: glossy white/aqua ceramic tiles, shallow glowing caustic water, arches.
    #[default]
    #[serde(other)]
    Poolroom,
}

impl RoomTheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Poolroom => "Level 37 Poolroom",
            Self::FluorescentHall => "Level 0 Backrooms Hall",
            Self::Stairwell => "Endless Stairwell",
            Self::OfficeLobby => "SOMNA-LABS Reception",
            Self::CheckeredAtrium => "Checkered Atrium",
            Self::FogCourtyard => "Misty Courtyard",
            Self::BackstageMaintenance => "Backstage Maintenance",
            Self::ServerCore => "Facility Server Core",
        }
    }

    pub fn floor_rgb(self) -> [f32; 3] {
        match self {
            Self::Poolroom => [0.74, 0.90, 0.92],
            Self::FluorescentHall => [0.76, 0.70, 0.48],
            Self::Stairwell => [0.58, 0.60, 0.63],
            Self::OfficeLobby => [0.68, 0.72, 0.70],
            Self::CheckeredAtrium => [0.88, 0.86, 0.82],
            Self::FogCourtyard => [0.76, 0.82, 0.84],
            Self::BackstageMaintenance => [0.42, 0.44, 0.46],
            Self::ServerCore => [0.22, 0.24, 0.28],
        }
    }

    pub fn wall_rgb(self) -> [f32; 3] {
        match self {
            Self::Poolroom => [0.90, 0.96, 0.97],
            Self::FluorescentHall => [0.89, 0.84, 0.56],
            Self::Stairwell => [0.74, 0.76, 0.79],
            Self::OfficeLobby => [0.90, 0.92, 0.89],
            Self::CheckeredAtrium => [0.93, 0.91, 0.87],
            Self::FogCourtyard => [0.86, 0.90, 0.92],
            Self::BackstageMaintenance => [0.54, 0.55, 0.56],
            Self::ServerCore => [0.30, 0.32, 0.36],
        }
    }
}

/// Active Non-Euclidean spatial phenomenon altering room geometry or player traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NonEuclideanEffect {
    /// Walking across the room threshold seamlessly loops you backward along the hallway.
    LoopCorridor,
    /// Room ceiling/walls subtly breathe and stretch while you move through it.
    BreathingStretch,
    /// Room interior geometry and camera horizon subtly tilt off true gravity (Escher unease).
    EscherTilt,
    #[default]
    #[serde(other)]
    None,
}

/// Walkable doorway openings along the four cardinal edges of a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorMask {
    #[serde(default = "default_true")]
    pub north: bool,
    #[serde(default = "default_true")]
    pub south: bool,
    #[serde(default = "default_true")]
    pub east: bool,
    #[serde(default = "default_true")]
    pub west: bool,
}

impl Default for DoorMask {
    fn default() -> Self {
        Self {
            north: true,
            south: true,
            east: true,
            west: true,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Procedural 3D props built from multi-part liminal geometry primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    Chair,
    Desk,
    PoolLadder,
    Staircase,
    WallClock,
    Plaque,
    DoorFrame,
    CeilingLight,
    PlantPot,
    ExitSign,
    /// SOMNA-LABS diagnostic CRT terminal kiosk showing facility logs.
    Terminal,
    /// Previous subject scrawled wall warning panel.
    Graffiti,
    /// Industrial server rack in backstage/core rooms.
    ServerRack,
    #[default]
    #[serde(other)]
    Pillar,
}

impl PropKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pillar => "Pillar",
            Self::Chair => "Chair",
            Self::Desk => "Desk",
            Self::PoolLadder => "Pool Ladder",
            Self::Staircase => "Staircase",
            Self::WallClock => "Wall Clock",
            Self::Plaque => "Wall Plaque",
            Self::DoorFrame => "Doorway",
            Self::CeilingLight => "Fluorescent Troffer",
            Self::PlantPot => "Potted Plant",
            Self::ExitSign => "Exit Sign",
            Self::Terminal => "SOMNA Terminal",
            Self::Graffiti => "Subject Graffiti",
            Self::ServerRack => "Server Rack",
        }
    }
}

/// Embedded anomaly behavior attached to a prop or chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyKind {
    FloatingGravity,
    CeilingStaircase,
    BackwardsClock,
    InvertedShadow,
    UpsideDownProp,
    SemanticPlaque,
    NonEuclideanShift,
    WeavingGlitch,
    /// Prop silently turns/creeps closer whenever outside the player's camera view.
    WeepingShift,
    /// Infinite Non-Euclidean hallway loop trap.
    SpatialLoop,
    /// Subtle Escher horizon tilt contradicting upright gravity.
    EscherTilt,
    /// Room or object breathing / impossible internal stretch.
    ImpossibleScale,
    #[default]
    #[serde(other)]
    None,
}

impl AnomalyKind {
    pub fn is_physical_anomaly(self) -> bool {
        matches!(
            self,
            Self::FloatingGravity
                | Self::CeilingStaircase
                | Self::BackwardsClock
                | Self::InvertedShadow
                | Self::UpsideDownProp
                | Self::EscherTilt
                | Self::ImpossibleScale
        )
    }

    pub fn is_non_euclidean(self) -> bool {
        matches!(
            self,
            Self::NonEuclideanShift | Self::WeepingShift | Self::SpatialLoop
        )
    }

    pub fn is_flaw(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn short_description(self) -> &'static str {
        match self {
            Self::None => "Normal facility prop",
            Self::FloatingGravity => "Object hovers against gravity",
            Self::CeilingStaircase => "Staircase terminates straight into solid ceiling",
            Self::BackwardsClock => "Clock hands rotate counter-clockwise",
            Self::InvertedShadow => "Shadow stretches toward the light instead of away",
            Self::UpsideDownProp => "Furniture rests inverted upside-down",
            Self::SemanticPlaque => "Signage contains contradictory dream-logic text",
            Self::NonEuclideanShift => "Room geometry shifted while out of sight",
            Self::WeavingGlitch => "Terrain caught mid-generation before solidifying",
            Self::WeepingShift => "Object moved closer whenever you looked away",
            Self::SpatialLoop => "Corridor loops back onto itself non-Euclideanly",
            Self::EscherTilt => "Room architecture tilts off true vertical gravity",
            Self::ImpossibleScale => "Corridor dimensions stretch beyond outer bounds",
        }
    }
}

/// Compact description of a single prop inside a chunk blueprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropSpec {
    pub id: String,
    #[serde(default)]
    pub kind: PropKind,
    #[serde(default)]
    pub pos: [f32; 3],
    #[serde(default)]
    pub rot_y: f32,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub anomaly: AnomalyKind,
    #[serde(default)]
    pub flaw_hint: Option<String>,
}

fn default_scale() -> f32 {
    1.0
}

/// Compact JSON blueprint returned by an AI model or the offline procedural engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkBlueprint {
    #[serde(default)]
    pub theme: RoomTheme,
    #[serde(default)]
    pub doors: DoorMask,
    #[serde(default = "default_light_rgb")]
    pub light_rgb: [f32; 3],
    #[serde(default = "default_fog_density")]
    pub fog_density: f32,
    #[serde(default = "default_ambient_note")]
    pub ambient_note: String,
    #[serde(default)]
    pub non_euclidean: NonEuclideanEffect,
    #[serde(default)]
    pub props: Vec<PropSpec>,
}

fn default_light_rgb() -> [f32; 3] {
    [0.95, 0.97, 1.0]
}

fn default_fog_density() -> f32 {
    0.042
}

fn default_ambient_note() -> String {
    "Distant fluorescent hum lingers in the humid air.".to_string()
}

impl ChunkBlueprint {
    /// Clamp untrusted AI numeric values so geometry and lights stay inside safe liminal bounds.
    pub fn sanitize(&mut self) {
        for c in &mut self.light_rgb {
            *c = if c.is_finite() {
                c.clamp(0.25, 1.0)
            } else {
                0.92
            };
        }
        self.fog_density = if self.fog_density.is_finite() {
            self.fog_density.clamp(0.015, 0.11)
        } else {
            default_fog_density()
        };
        if self.ambient_note.trim().is_empty() {
            self.ambient_note = default_ambient_note();
        }
        if self.props.len() > 16 {
            self.props.truncate(16);
        }
        let open_count = [
            self.doors.north,
            self.doors.south,
            self.doors.east,
            self.doors.west,
        ]
        .into_iter()
        .filter(|&open| open)
        .count();
        if open_count < 2 {
            self.doors.north = true;
            self.doors.south = true;
        }
        for (idx, prop) in self.props.iter_mut().enumerate() {
            if prop.id.trim().is_empty() {
                prop.id = format!("prop_{idx}");
            }
            let wall_mounted = matches!(
                prop.kind,
                PropKind::WallClock | PropKind::Plaque | PropKind::Graffiti | PropKind::ExitSign
            );
            let xz_limit = if wall_mounted { 5.74 } else { 4.8 };
            for axis in &mut prop.pos {
                if !axis.is_finite() {
                    *axis = 0.0;
                }
            }
            prop.pos[0] = prop.pos[0].clamp(-xz_limit, xz_limit);
            prop.pos[1] = prop.pos[1].clamp(0.0, 3.65);
            prop.pos[2] = prop.pos[2].clamp(-xz_limit, xz_limit);
            if !prop.rot_y.is_finite() {
                prop.rot_y = 0.0;
            }
            prop.scale = if prop.scale.is_finite() {
                prop.scale.clamp(0.45, 2.2)
            } else {
                1.0
            };
            if prop.anomaly == AnomalyKind::FloatingGravity && prop.pos[1] < 1.1 {
                prop.pos[1] = 1.65;
            }
        }
        self.enforce_wall_prop_door_clearance();
    }

    /// Nudge wall-mounted signs/clocks/graffiti with `y < 2.95` out of open doorway spans
    /// (`[-2.3, +2.3]`) onto solid wall panels (`±3.7`). Called after `sanitize()` and after
    /// `DreamDirector::reconcile_doors()` whenever doorways change.
    pub fn enforce_wall_prop_door_clearance(&mut self) {
        for prop in &mut self.props {
            let wall_mounted = matches!(
                prop.kind,
                PropKind::WallClock | PropKind::Plaque | PropKind::Graffiti | PropKind::ExitSign
            );
            if !wall_mounted || prop.pos[1] >= 2.95 {
                continue;
            }
            let near_ns_wall = prop.pos[2].abs() > 5.2;
            let near_ew_wall = prop.pos[0].abs() > 5.2;
            if near_ns_wall && prop.pos[0].abs() < 2.3 {
                let door_open = if prop.pos[2] < 0.0 {
                    self.doors.north
                } else {
                    self.doors.south
                };
                if door_open {
                    prop.pos[0] = if prop.pos[0] >= 0.0 { 3.7 } else { -3.7 };
                }
            } else if near_ew_wall && prop.pos[2].abs() < 2.3 {
                let door_open = if prop.pos[0] > 0.0 {
                    self.doors.east
                } else {
                    self.doors.west
                };
                if door_open {
                    prop.pos[2] = if prop.pos[2] >= 0.0 { 3.7 } else { -3.7 };
                }
            }
        }
    }
}

/// Strip `<think>...</think>` reasoning blocks emitted by reasoning LLMs (DeepSeek-R1, Qwen3, etc.).
pub fn strip_think_blocks(raw: &str) -> String {
    let mut out = raw.to_string();
    loop {
        let lower = out.to_ascii_lowercase();
        let Some(start) = lower.find("<think>") else {
            break;
        };
        if let Some(rel_end) = lower[start + 7..].find("</think>") {
            let end = start + 7 + rel_end + 8;
            out.replace_range(start..end, " ");
        } else {
            // Unclosed <think> tag: drop trailing reasoning scratchpad.
            out.truncate(start);
            break;
        }
    }
    out
}

/// Extract all top-level balanced `{...}` JSON candidate substrings from an LLM response.
pub fn extract_json_objects(raw: &str) -> Vec<&str> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    let mut results = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0_i32;
        let mut in_string = false;
        let mut escaped = false;
        let mut matched_end = None;
        for (offset, &byte) in bytes[start..].iter().enumerate() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    in_string = false;
                }
                continue;
            }
            match byte {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        matched_end = Some(start + offset);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = matched_end {
            results.push(&trimmed[start..=end]);
            i = end + 1;
        } else {
            break;
        }
    }
    results
}

/// Extract and parse a `ChunkBlueprint` from raw LLM output (handling `<think>` blocks,
/// markdown fences, or prose containing `{...}` before the JSON object).
pub fn parse_blueprint_resilient(raw: &str) -> Result<ChunkBlueprint, String> {
    let cleaned = strip_think_blocks(raw);
    let mut last_err = "no JSON object found".to_string();
    for candidate in extract_json_objects(&cleaned) {
        match serde_json::from_str::<ChunkBlueprint>(candidate) {
            Ok(mut blueprint) => {
                blueprint.sanitize();
                return Ok(blueprint);
            }
            Err(err) => {
                last_err = format!("invalid blueprint JSON: {err}");
            }
        }
    }
    Err(last_err)
}

/// Find the first outermost balanced JSON object substring inside an LLM text response.
pub fn extract_json_object(raw: &str) -> Option<&str> {
    extract_json_objects(raw).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_wrapped_blueprint_and_sanitizes_bounds() {
        let raw = r#"
```json
{
  "theme": "backstage_maintenance",
  "doors": { "north": false, "south": false, "east": false, "west": false },
  "light_rgb": [2.0, 0.9, 0.1],
  "fog_density": 0.99,
  "ambient_note": "Exposed conduit hums behind drywall.",
  "non_euclidean": "loop_corridor",
  "props": [
    {
      "id": "chair_1",
      "kind": "chair",
      "pos": [99.0, 0.0, -99.0],
      "scale": 10.0,
      "anomaly": "weeping_shift",
      "flaw_hint": "Chair moved closer while out of view"
    }
  ]
}
```
"#;
        let bp = parse_blueprint_resilient(raw).expect("should parse wrapped JSON");
        assert_eq!(bp.theme, RoomTheme::BackstageMaintenance);
        assert_eq!(bp.non_euclidean, NonEuclideanEffect::LoopCorridor);
        assert!(bp.doors.north && bp.doors.south);
        assert!(bp.fog_density <= 0.11);
        assert_eq!(bp.props[0].anomaly, AnomalyKind::WeepingShift);
    }

    #[test]
    fn gracefully_handles_unknown_llm_enum_values_and_wall_prop_bounds() {
        let raw = r#"{
            "theme": "hallucinated_arcade",
            "non_euclidean": "escher_tilt",
            "props": [
                {
                    "id": "wall_sign",
                    "kind": "plaque",
                    "pos": [3.7, 1.75, -5.72],
                    "anomaly": "hallucinated_bug"
                },
                {
                    "id": "mystery",
                    "kind": "laser_cat",
                    "pos": [0.0, 0.0, 0.0]
                }
            ]
        }"#;
        let bp = parse_blueprint_resilient(raw).expect("unknown enums should degrade cleanly");
        assert_eq!(bp.theme, RoomTheme::Poolroom);
        assert_eq!(bp.non_euclidean, NonEuclideanEffect::EscherTilt);
        assert!((bp.props[0].pos[2] - (-5.72)).abs() < 0.001);
        assert_eq!(bp.props[0].anomaly, AnomalyKind::None);
        assert_eq!(bp.props[1].kind, PropKind::Pillar);
    }

    #[test]
    fn strips_think_blocks_and_skips_prose_braces_before_json() {
        let raw = "<think>Considering room {1, 0} with theme {poolroom}...</think>\n\
                   Here is chunk {1, 0}:\n\
                   {\"theme\":\"server_core\",\"props\":[{\"id\":\"p\",\"kind\":\"plaque\",\
                   \"pos\":[0.0,1.75,-5.72]}]}";
        let bp = parse_blueprint_resilient(raw).expect("should skip think & prose braces");
        assert_eq!(bp.theme, RoomTheme::ServerCore);
        // Plaque placed in open North doorway must be nudged onto solid wall panel!
        assert!(bp.props[0].pos[0].abs() >= 3.5);
    }
}
