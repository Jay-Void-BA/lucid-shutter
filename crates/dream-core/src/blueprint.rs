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

/// Visual theme for procedurally built liminal / dreamcore spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomTheme {
    #[default]
    Poolroom,
    FluorescentHall,
    Stairwell,
    OfficeLobby,
    CheckeredAtrium,
    FogCourtyard,
}

impl RoomTheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Poolroom => "Tiled Poolroom",
            Self::FluorescentHall => "Fluorescent Corridor",
            Self::Stairwell => "Endless Stairwell",
            Self::OfficeLobby => "Empty Office Lobby",
            Self::CheckeredAtrium => "Checkered Atrium",
            Self::FogCourtyard => "Misty Courtyard",
        }
    }

    pub fn floor_rgb(self) -> [f32; 3] {
        match self {
            Self::Poolroom => [0.68, 0.85, 0.88],
            Self::FluorescentHall => [0.78, 0.75, 0.62],
            Self::Stairwell => [0.70, 0.72, 0.74],
            Self::OfficeLobby => [0.62, 0.65, 0.63],
            Self::CheckeredAtrium => [0.85, 0.84, 0.80],
            Self::FogCourtyard => [0.76, 0.80, 0.82],
        }
    }

    pub fn wall_rgb(self) -> [f32; 3] {
        match self {
            Self::Poolroom => [0.84, 0.93, 0.94],
            Self::FluorescentHall => [0.91, 0.88, 0.74],
            Self::Stairwell => [0.82, 0.83, 0.85],
            Self::OfficeLobby => [0.87, 0.88, 0.84],
            Self::CheckeredAtrium => [0.92, 0.90, 0.86],
            Self::FogCourtyard => [0.85, 0.88, 0.90],
        }
    }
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

/// Procedural 3D props built from simple liminal geometry primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    #[default]
    Pillar,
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
            Self::CeilingLight => "Fluorescent Tube",
            Self::PlantPot => "Potted Plant",
            Self::ExitSign => "Exit Sign",
        }
    }
}

/// Embedded anomaly behavior attached to a prop or chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyKind {
    #[default]
    None,
    FloatingGravity,
    CeilingStaircase,
    BackwardsClock,
    InvertedShadow,
    UpsideDownProp,
    SemanticPlaque,
    NonEuclideanShift,
    WeavingGlitch,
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
        )
    }

    pub fn is_flaw(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn short_description(self) -> &'static str {
        match self {
            Self::None => "Normal dream prop",
            Self::FloatingGravity => "Object ignores gravity and hovers mid-air",
            Self::CeilingStaircase => "Staircase climbs straight into a solid ceiling",
            Self::BackwardsClock => "Clock hands rotate counter-clockwise",
            Self::InvertedShadow => "Shadow points toward the light instead of away",
            Self::UpsideDownProp => "Furniture rests inverted against logic",
            Self::SemanticPlaque => "Signage contains impossible or dream-logic text",
            Self::NonEuclideanShift => "Room geometry shifted while out of sight",
            Self::WeavingGlitch => "Terrain caught mid-generation before solidifying",
        }
    }
}

/// Compact description of a single prop inside a chunk blueprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropSpec {
    pub id: String,
    #[serde(default)]
    pub kind: PropKind,
    /// Local position inside chunk: x,z in -4.8..=4.8, y in 0.0..=3.8.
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
            *c = c.clamp(0.35, 1.0);
        }
        self.fog_density = self.fog_density.clamp(0.015, 0.11);
        if self.ambient_note.trim().is_empty() {
            self.ambient_note = default_ambient_note();
        }
        if self.props.len() > 14 {
            self.props.truncate(14);
        }
        for (idx, prop) in self.props.iter_mut().enumerate() {
            if prop.id.trim().is_empty() {
                prop.id = format!("prop_{idx}");
            }
            prop.pos[0] = prop.pos[0].clamp(-4.6, 4.6);
            prop.pos[1] = prop.pos[1].clamp(0.0, 3.6);
            prop.pos[2] = prop.pos[2].clamp(-4.6, 4.6);
            prop.scale = prop.scale.clamp(0.45, 2.2);
            if prop.anomaly == AnomalyKind::FloatingGravity && prop.pos[1] < 1.1 {
                prop.pos[1] = 1.65;
            }
        }
        // Guarantee at least two exits so players never get trapped by AI output.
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
    }
}

/// Extract and parse a `ChunkBlueprint` from raw LLM output (handling markdown fences or chatter).
pub fn parse_blueprint_resilient(raw: &str) -> Result<ChunkBlueprint, String> {
    let json_slice = extract_json_object(raw).ok_or_else(|| "no JSON object found".to_string())?;
    let mut blueprint: ChunkBlueprint =
        serde_json::from_str(json_slice).map_err(|err| format!("invalid blueprint JSON: {err}"))?;
    blueprint.sanitize();
    Ok(blueprint)
}

/// Find the outermost balanced JSON object substring inside an LLM text response.
pub fn extract_json_object(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let start = trimmed.find('{')?;
    let bytes = trimmed.as_bytes();
    let mut depth = 0_i32;
    let mut in_string = false;
    let mut escaped = false;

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
                    return Some(&trimmed[start..=start + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_wrapped_blueprint_and_sanitizes_bounds() {
        let raw = r#"
Here is the next dream room:
```json
{
  "theme": "poolroom",
  "doors": { "north": false, "south": false, "east": false, "west": false },
  "light_rgb": [2.0, 0.9, 0.1],
  "fog_density": 0.99,
  "ambient_note": "Echoing tile ripples.",
  "props": [
    {
      "id": "chair_1",
      "kind": "chair",
      "pos": [99.0, 0.0, -99.0],
      "scale": 10.0,
      "anomaly": "floating_gravity",
      "flaw_hint": "Chair hovers above dry pool tiles"
    }
  ]
}
```
"#;
        let bp = parse_blueprint_resilient(raw).expect("should parse wrapped JSON");
        assert_eq!(bp.theme, RoomTheme::Poolroom);
        assert!(bp.doors.north && bp.doors.south);
        assert!(bp.fog_density <= 0.11);
        assert_eq!(bp.props.len(), 1);
        assert!(bp.props[0].pos[0] <= 4.6);
        assert!(bp.props[0].pos[1] >= 1.1);
        assert!(bp.props[0].scale <= 2.2);
    }
}
