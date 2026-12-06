use std::f32::consts::{FRAC_PI_2, PI, TAU};

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::blueprint::{
    AnomalyKind, ChunkBlueprint, ChunkCoord, DoorMask, PropKind, PropSpec, RoomTheme,
};
use crate::Difficulty;

const SEMANTIC_PLAQUES: &[(&str, &str)] = &[
    (
        "POOL DEPTH: -4.2 METERS (UPWARD)",
        "Negative pool depth pointing upward defies physics",
    ),
    (
        "FLOOR 3.5 — DO NOT COUNT THE TILES",
        "Fractional floor number and dream-logic warning",
    ),
    (
        "CALENDAR: TUESDAY, FEB 30",
        "February 30 does not exist in reality",
    ),
    (
        "EMERGENCY EXIT: ALWAYS BEHIND YOU",
        "Self-referential exit sign impossible in a real building",
    ),
    (
        "GRAVITY SCHEDULED FOR MAINTENANCE 25:00",
        "25:00 time and scheduled gravity maintenance",
    ),
    (
        "ROOM 404: FOUR CORNERS, THREE WALLS",
        "Geometric contradiction printed on room plaque",
    ),
    (
        "WATER TEMPERATURE: DRY",
        "Water cannot have a temperature of 'dry'",
    ),
    (
        "ELEVATOR TO BASEMENT +9",
        "Positive ninth floor labeled as a basement",
    ),
    (
        "NO REFLECTIONS AFTER MIDNIGHT",
        "Uncanny dream rule posted as facility policy",
    ),
    (
        "STAIRS OUT OF ORDER — PLEASE FALL UP",
        "Instruction to fall upward violates common sense",
    ),
];

const NORMAL_PLAQUES: &[&str] = &[
    "SECTOR B — QUIET ZONE",
    "POOL DECK — NO RUNNING",
    "CORRIDOR 04 — NORTH WING",
    "MAINTENANCE ACCESS ONLY",
    "ATRIUM LEVEL 02",
];

const AMBIENT_NOTES: &[&str] = &[
    "Warm chlorine air hangs beneath pale ceiling panels.",
    "A faint 60Hz ballast buzz vibrates through the empty hall.",
    "Footsteps echo slightly longer than the room should allow.",
    "Dry fluorescent light washes over spotless linoleum.",
    "Soft fog pools along the far doorway thresholds.",
];

fn hash_coord(seed: u64, coord: ChunkCoord, salt: u64) -> u64 {
    let mut h = seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (coord.x as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = h.rotate_left(27).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= (coord.z as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^ (h >> 31)
}

/// Generate a complete, playable liminal room blueprint offline (used for No-Key mode,
/// network fallback, and deterministic CI tests).
pub fn generate_procedural_chunk(
    coord: ChunkCoord,
    seed: u64,
    difficulty: Difficulty,
) -> ChunkBlueprint {
    let mut rng = StdRng::seed_from_u64(hash_coord(seed, coord, 1));
    let is_origin = coord.x == 0 && coord.z == 0;

    let themes = [
        RoomTheme::Poolroom,
        RoomTheme::FluorescentHall,
        RoomTheme::Stairwell,
        RoomTheme::OfficeLobby,
        RoomTheme::CheckeredAtrium,
        RoomTheme::FogCourtyard,
    ];
    let theme = if is_origin {
        RoomTheme::Poolroom
    } else {
        themes[rng.gen_range(0..themes.len())]
    };

    // Keep corridors open and navigable so players can explore and sprint freely.
    let doors = if is_origin {
        DoorMask::default()
    } else {
        let mut mask = DoorMask {
            north: rng.gen_bool(0.85),
            south: rng.gen_bool(0.85),
            east: rng.gen_bool(0.80),
            west: rng.gen_bool(0.80),
        };
        if !mask.north && !mask.south {
            mask.north = true;
            mask.south = true;
        }
        if !mask.east && !mask.west {
            mask.east = true;
        }
        mask
    };

    let light_rgb = match theme {
        RoomTheme::Poolroom => [0.88, 0.96, 1.0],
        RoomTheme::FluorescentHall => [1.0, 0.96, 0.84],
        RoomTheme::Stairwell => [0.90, 0.92, 0.96],
        RoomTheme::OfficeLobby => [0.95, 0.97, 0.91],
        RoomTheme::CheckeredAtrium => [0.98, 0.95, 0.90],
        RoomTheme::FogCourtyard => [0.86, 0.92, 0.95],
    };

    let mut props = Vec::new();

    // Base structural liminal props.
    props.push(PropSpec {
        id: format!("pillar_{}_{}", coord.x, coord.z),
        kind: PropKind::Pillar,
        pos: [rng.gen_range(-3.5..-1.8), 0.0, rng.gen_range(-3.5..-1.8)],
        rot_y: 0.0,
        scale: 1.0,
        text: None,
        anomaly: AnomalyKind::None,
        flaw_hint: None,
    });

    props.push(PropSpec {
        id: format!("light_{}_{}", coord.x, coord.z),
        kind: PropKind::CeilingLight,
        pos: [0.0, 3.55, 0.0],
        rot_y: 0.0,
        scale: 1.0,
        text: None,
        anomaly: AnomalyKind::None,
        flaw_hint: None,
    });

    if is_origin {
        // Safe starting room with a readable welcome plaque and clear sightlines.
        props.push(PropSpec {
            id: "origin_plaque".to_string(),
            kind: PropKind::Plaque,
            pos: [2.8, 1.7, -4.4],
            rot_y: 0.0,
            scale: 1.0,
            text: Some("SECTOR 00 — RAISE CAMERA TO INSPECT ANOMALIES".to_string()),
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });
        props.push(PropSpec {
            id: "origin_ladder".to_string(),
            kind: PropKind::PoolLadder,
            pos: [-3.4, 0.0, 2.2],
            rot_y: FRAC_PI_2,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });
    } else {
        // Add normal atmospheric props.
        let normal_plaque = NORMAL_PLAQUES[rng.gen_range(0..NORMAL_PLAQUES.len())];
        props.push(PropSpec {
            id: format!("sign_{}_{}", coord.x, coord.z),
            kind: PropKind::Plaque,
            pos: [-2.6, 1.75, -4.45],
            rot_y: 0.0,
            scale: 1.0,
            text: Some(normal_plaque.to_string()),
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });

        let extra_kind = match theme {
            RoomTheme::Poolroom => PropKind::PoolLadder,
            RoomTheme::OfficeLobby => PropKind::Desk,
            RoomTheme::CheckeredAtrium => PropKind::PlantPot,
            _ => PropKind::Chair,
        };
        props.push(PropSpec {
            id: format!("decor_{}_{}", coord.x, coord.z),
            kind: extra_kind,
            pos: [rng.gen_range(1.6..3.6), 0.0, rng.gen_range(1.2..3.4)],
            rot_y: rng.gen_range(0.0..TAU),
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });

        // Plant a dream flaw based on difficulty cadence (~75% Easy, ~65% Normal, ~55% Hard).
        let flaw_chance = match difficulty {
            Difficulty::Lucid => 0.78,
            Difficulty::Liminal => 0.66,
            Difficulty::Abyss => 0.56,
        };
        if rng.gen_bool(flaw_chance) {
            props.push(spawn_flaw_prop(&mut rng, coord, difficulty));
        }
    }

    let ambient_note = AMBIENT_NOTES[rng.gen_range(0..AMBIENT_NOTES.len())].to_string();
    let mut bp = ChunkBlueprint {
        theme,
        doors,
        light_rgb,
        fog_density: match difficulty {
            Difficulty::Lucid => 0.032,
            Difficulty::Liminal => 0.044,
            Difficulty::Abyss => 0.058,
        },
        ambient_note,
        props,
    };
    bp.sanitize();
    bp
}

fn spawn_flaw_prop(rng: &mut StdRng, coord: ChunkCoord, difficulty: Difficulty) -> PropSpec {
    // Abyss favors subtler semantic/clock flaws; Lucid favors unmistakable physical anomalies.
    let roll: f32 = rng.gen();
    let semantic_cut = match difficulty {
        Difficulty::Lucid => 0.28,
        Difficulty::Liminal => 0.42,
        Difficulty::Abyss => 0.58,
    };

    if roll < semantic_cut {
        let (text, hint) = SEMANTIC_PLAQUES[rng.gen_range(0..SEMANTIC_PLAQUES.len())];
        return PropSpec {
            id: format!("flaw_plaque_{}_{}", coord.x, coord.z),
            kind: PropKind::Plaque,
            pos: [2.6, 1.75, -4.45],
            rot_y: 0.0,
            scale: 1.05,
            text: Some(text.to_string()),
            anomaly: AnomalyKind::SemanticPlaque,
            flaw_hint: Some(hint.to_string()),
        };
    }

    let pick = rng.gen_range(0..5);
    match pick {
        0 => PropSpec {
            id: format!("flaw_float_{}_{}", coord.x, coord.z),
            kind: PropKind::Chair,
            pos: [rng.gen_range(-1.5..1.8), 1.85, rng.gen_range(-1.5..1.8)],
            rot_y: 0.7,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::FloatingGravity,
            flaw_hint: Some("Chair hovers in mid-air without support".to_string()),
        },
        1 => PropSpec {
            id: format!("flaw_stairs_{}_{}", coord.x, coord.z),
            kind: PropKind::Staircase,
            pos: [2.4, 0.0, 0.0],
            rot_y: FRAC_PI_2,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::CeilingStaircase,
            flaw_hint: Some(
                "Staircase terminates directly into solid concrete ceiling".to_string(),
            ),
        },
        2 => PropSpec {
            id: format!("flaw_clock_{}_{}", coord.x, coord.z),
            kind: PropKind::WallClock,
            pos: [0.0, 2.35, -4.5],
            rot_y: 0.0,
            scale: 1.15,
            text: Some("CLOCK RUNNING BACKWARDS".to_string()),
            anomaly: AnomalyKind::BackwardsClock,
            flaw_hint: Some("Wall clock ticks counter-clockwise".to_string()),
        },
        3 => PropSpec {
            id: format!("flaw_inverted_{}_{}", coord.x, coord.z),
            kind: PropKind::Desk,
            pos: [-1.8, 0.85, 2.0],
            rot_y: 0.4,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::UpsideDownProp,
            flaw_hint: Some("Office desk stands completely upside-down".to_string()),
        },
        _ => PropSpec {
            id: format!("flaw_shadow_{}_{}", coord.x, coord.z),
            kind: PropKind::Pillar,
            pos: [1.6, 0.0, -1.6],
            rot_y: 0.0,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::InvertedShadow,
            flaw_hint: Some("Pillar casts a dark shadow toward the light source".to_string()),
        },
    }
}

/// Apply an out-of-sight Non-Euclidean rewrite to an existing settled chunk behind the player.
pub fn mutate_chunk_behind_back(
    blueprint: &ChunkBlueprint,
    coord: ChunkCoord,
    mutation_index: u32,
    seed: u64,
) -> (ChunkBlueprint, String) {
    let mut rng = StdRng::seed_from_u64(hash_coord(seed, coord, 100 + mutation_index as u64));
    let mut next = blueprint.clone();
    let mode = rng.gen_range(0..3);

    let summary = match mode {
        0 => {
            next.props.push(PropSpec {
                id: format!("shift_door_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::DoorFrame,
                pos: [rng.gen_range(-2.2..2.2), 0.0, rng.gen_range(-2.2..2.2)],
                rot_y: rng.gen_range(0.0..PI),
                scale: 1.05,
                text: Some("DOORWAY THAT WAS NOT HERE BEFORE".to_string()),
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some("Freestanding doorway appeared behind your back".to_string()),
            });
            "A freestanding doorway materialized behind you.".to_string()
        }
        1 => {
            next.props.push(PropSpec {
                id: format!("shift_exit_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::ExitSign,
                pos: [0.0, 2.75, 2.2],
                rot_y: PI,
                scale: 1.1,
                text: Some("EXIT MOVED WHILE YOU LOOKED AWAY".to_string()),
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some("Room layout shifted while out of sight".to_string()),
            });
            next.light_rgb = [0.98, 0.86, 0.88];
            "Lighting hue and signage shifted behind your back.".to_string()
        }
        _ => {
            next.props.push(PropSpec {
                id: format!("shift_chair_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::Chair,
                pos: [0.2, 1.9, 0.2],
                rot_y: 1.1,
                scale: 1.15,
                text: None,
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some("Furniture shifted and hovered behind you".to_string()),
            });
            "A hovering chair appeared in the empty room behind you.".to_string()
        }
    };

    next.sanitize();
    (next, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_chunk_has_all_doors_open() {
        let bp = generate_procedural_chunk(ChunkCoord::new(0, 0), 42, Difficulty::Liminal);
        assert!(bp.doors.north && bp.doors.south && bp.doors.east && bp.doors.west);
        assert_eq!(bp.theme, RoomTheme::Poolroom);
    }

    #[test]
    fn mutation_plants_non_euclidean_shift() {
        let base = generate_procedural_chunk(ChunkCoord::new(1, 0), 7, Difficulty::Liminal);
        let (mutated, desc) = mutate_chunk_behind_back(&base, ChunkCoord::new(1, 0), 1, 7);
        assert!(!desc.is_empty());
        let has_shift = mutated
            .props
            .iter()
            .any(|p| p.anomaly == AnomalyKind::NonEuclideanShift);
        assert!(has_shift);
    }
}
