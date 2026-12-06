use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::blueprint::{ChunkBlueprint, ChunkCoord, DoorMask};
use crate::logging::{log_event, LogLevel};
use crate::narrative::{Language, SubjectArchive};
use crate::procedural::{generate_procedural_chunk, mutate_chunk_behind_back};
use crate::{Difficulty, CHUNK_SIZE};

const PENDING_CHUNK_TIMEOUT_SECS: f32 = 30.0;
const CHUNK_MEMORY_PRUNE_RADIUS: i32 = 12;

/// Visual & logical lifecycle state of a single dream chunk.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ChunkLifecycle {
    Pending,
    Weaving { progress: f32 },
    Settled,
}

#[derive(Debug, Clone)]
pub struct ManagedChunk {
    pub coord: ChunkCoord,
    pub lifecycle: ChunkLifecycle,
    pub blueprint: Option<ChunkBlueprint>,
    pub mutated_count: u32,
    pub last_mutation_note: Option<String>,
    pub dirty_render: bool,
    pub requested_at_secs: f32,
}

/// Output emitted each tick by `DreamDirector` for Bevy systems and async AI workers.
#[derive(Debug, Default)]
pub struct DirectorTickOutput {
    pub chunks_to_generate: Vec<ChunkCoord>,
    pub mutated_chunks: Vec<(ChunkCoord, String)>,
    pub void_breach_triggered: bool,
    pub in_pending_frontier: bool,
}

/// Orchestrates streaming AI chunk generation, doorway alignment, visible weaving phases,
/// out-of-sight Non-Euclidean mutations, and Void Breach detection.
pub struct DreamDirector {
    pub seed: u64,
    pub difficulty: Difficulty,
    pub act: u8,
    pub language: Language,
    pub archive: SubjectArchive,
    pub chunks: HashMap<ChunkCoord, ManagedChunk>,
    /// Compact doorway archive for pruned distant chunks so backtracking stays aligned without RAM growth.
    door_memory: HashMap<ChunkCoord, DoorMask>,
    pub elapsed_secs: f32,
    mutation_cooldown: f32,
    max_in_flight: usize,
    void_breach_exposure_secs: f32,
}

impl DreamDirector {
    pub fn new(
        seed: u64,
        difficulty: Difficulty,
        language: Language,
        archive: SubjectArchive,
    ) -> Self {
        let mut chunks = HashMap::new();
        let origin = ChunkCoord::new(0, 0);
        let origin_bp = generate_procedural_chunk(origin, seed, difficulty, 0, language, &archive);
        let mut door_memory = HashMap::new();
        door_memory.insert(origin, origin_bp.doors);
        chunks.insert(
            origin,
            ManagedChunk {
                coord: origin,
                lifecycle: ChunkLifecycle::Settled,
                blueprint: Some(origin_bp),
                mutated_count: 0,
                last_mutation_note: None,
                dirty_render: true,
                requested_at_secs: 0.0,
            },
        );
        Self {
            seed,
            difficulty,
            act: 0,
            language,
            archive,
            chunks,
            door_memory,
            elapsed_secs: 0.0,
            mutation_cooldown: difficulty.mutation_interval_secs(),
            max_in_flight: 3,
            void_breach_exposure_secs: 0.0,
        }
    }

    fn known_doors(&self, coord: ChunkCoord) -> Option<DoorMask> {
        self.chunks
            .get(&coord)
            .and_then(|c| c.blueprint.as_ref().map(|b| b.doors))
            .or_else(|| self.door_memory.get(&coord).copied())
    }

    pub fn in_flight_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|c| matches!(c.lifecycle, ChunkLifecycle::Pending))
            .count()
    }

    /// Reconcile shared walls/doorways with already-generated adjacent chunks so players
    /// NEVER walk through an open doorway straight into a solid wall on the neighbor chunk,
    /// while preventing sealed 0-door rooms (soft-locks) if all 4 neighbors completed closed!
    fn reconcile_doors(&mut self, coord: ChunkCoord, bp: &mut ChunkBlueprint) {
        let mut north_locked = false;
        let mut south_locked = false;
        let mut east_locked = false;
        let mut west_locked = false;

        let north = ChunkCoord::new(coord.x, coord.z - 1);
        if let Some(nb) = self.known_doors(north) {
            bp.doors.north = nb.south;
            north_locked = true;
        }
        let south = ChunkCoord::new(coord.x, coord.z + 1);
        if let Some(nb) = self.known_doors(south) {
            bp.doors.south = nb.north;
            south_locked = true;
        }
        let east = ChunkCoord::new(coord.x + 1, coord.z);
        if let Some(nb) = self.known_doors(east) {
            bp.doors.east = nb.west;
            east_locked = true;
        }
        let west = ChunkCoord::new(coord.x - 1, coord.z);
        if let Some(nb) = self.known_doors(west) {
            bp.doors.west = nb.east;
            west_locked = true;
        }

        let open_count = |d: &DoorMask| {
            [d.north, d.south, d.east, d.west]
                .into_iter()
                .filter(|&o| o)
                .count()
        };
        if open_count(&bp.doors) < 2 {
            if !north_locked && !bp.doors.north {
                bp.doors.north = true;
            }
            if open_count(&bp.doors) < 2 && !south_locked && !bp.doors.south {
                bp.doors.south = true;
            }
            if open_count(&bp.doors) < 2 && !east_locked && !bp.doors.east {
                bp.doors.east = true;
            }
            if open_count(&bp.doors) < 2 && !west_locked && !bp.doors.west {
                bp.doors.west = true;
            }
        }
        // Defense-in-depth: if all 4 neighbors were already locked closed (0 open doors), punch
        // a matching doorway into one neighbor so the player can NEVER be trapped inside!
        if open_count(&bp.doors) == 0 {
            bp.doors.north = true;
            if let Some(nb_chunk) = self.chunks.get_mut(&north) {
                if let Some(nb_bp) = nb_chunk.blueprint.as_mut() {
                    nb_bp.doors.south = true;
                    nb_bp.enforce_wall_prop_door_clearance();
                    nb_chunk.dirty_render = true;
                    self.door_memory.insert(north, nb_bp.doors);
                }
            } else if let Some(mem) = self.door_memory.get_mut(&north) {
                mem.south = true;
            }
        }
        bp.enforce_wall_prop_door_clearance();
    }

    /// Deliver an asynchronously generated chunk blueprint (from external AI or local engine).
    pub fn complete_chunk_generation(&mut self, coord: ChunkCoord, mut blueprint: ChunkBlueprint) {
        blueprint.sanitize();
        self.reconcile_doors(coord, &mut blueprint);
        let doors = blueprint.doors;
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.blueprint = Some(blueprint);
            chunk.lifecycle = ChunkLifecycle::Weaving { progress: 0.0 };
            chunk.dirty_render = true;
            self.door_memory.insert(coord, doors);
            log_event(
                LogLevel::Debug,
                "director",
                format!("chunk ({}, {}) entered Weaving phase", coord.x, coord.z),
            );
        }
    }

    pub fn fail_chunk_generation_with_fallback(&mut self, coord: ChunkCoord, reason: &str) {
        log_event(
            LogLevel::Warn,
            "director",
            format!(
                "AI chunk ({}, {}) failed ({reason}); falling back to procedural dream engine",
                coord.x, coord.z
            ),
        );
        let fallback = generate_procedural_chunk(
            coord,
            self.seed,
            self.difficulty,
            self.act,
            self.language,
            &self.archive,
        );
        self.complete_chunk_generation(coord, fallback);
    }

    pub fn neighbor_context_summary(&self, coord: ChunkCoord) -> String {
        let mut parts = Vec::new();
        for n in coord.neighbors() {
            if let Some(chunk) = self.chunks.get(&n) {
                if let Some(bp) = &chunk.blueprint {
                    parts.push(format!("({},{}):{}", n.x, n.z, bp.theme.label()));
                }
            }
        }
        if parts.is_empty() {
            "adjacent to SOMNA-LABS origin poolroom".to_string()
        } else {
            parts.join(", ")
        }
    }

    pub fn force_backlash_mutation(
        &mut self,
        player_pos: [f32; 2],
        player_forward_xz: [f32; 2],
    ) -> Option<(ChunkCoord, String)> {
        self.try_mutate_behind_player(player_pos, player_forward_xz)
    }

    pub fn tick(
        &mut self,
        dt: f32,
        player_pos: [f32; 2],
        player_forward_xz: [f32; 2],
        is_sprinting: bool,
    ) -> DirectorTickOutput {
        let dt = dt.clamp(0.0, 0.25);
        self.elapsed_secs += dt;
        let mut out = DirectorTickOutput::default();

        let weave_secs = self.difficulty.weaving_duration_secs().max(0.4);
        let mut timed_out_pending = Vec::new();
        for chunk in self.chunks.values_mut() {
            match &mut chunk.lifecycle {
                ChunkLifecycle::Weaving { progress } => {
                    *progress = (*progress + dt / weave_secs).min(1.0);
                    if *progress >= 1.0 {
                        chunk.lifecycle = ChunkLifecycle::Settled;
                    }
                }
                ChunkLifecycle::Pending => {
                    if self.elapsed_secs - chunk.requested_at_secs > PENDING_CHUNK_TIMEOUT_SECS {
                        timed_out_pending.push(chunk.coord);
                    }
                }
                ChunkLifecycle::Settled => {}
            }
        }
        for coord in timed_out_pending {
            self.fail_chunk_generation_with_fallback(coord, "pending chunk watchdog timeout");
        }

        let player_chunk = ChunkCoord::from_world(player_pos[0], player_pos[1]);
        // Prune far settled blueprints (> 12 chunks away) to keep RAM & per-frame scans bounded,
        // retaining only their compact DoorMask in `door_memory` and always keeping origin (0,0).
        if self.chunks.len() > 64 {
            let door_memory = &mut self.door_memory;
            self.chunks.retain(|&coord, chunk| {
                if coord == ChunkCoord::new(0, 0)
                    || !matches!(chunk.lifecycle, ChunkLifecycle::Settled)
                    || coord.chebyshev_distance(player_chunk) <= CHUNK_MEMORY_PRUNE_RADIUS
                {
                    true
                } else {
                    if let Some(bp) = &chunk.blueprint {
                        door_memory.insert(coord, bp.doors);
                    }
                    false
                }
            });
        }
        let radius = self.difficulty.prefetch_radius_chunks();
        let mut candidates = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let c = ChunkCoord::new(player_chunk.x + dx, player_chunk.z + dz);
                if !self.chunks.contains_key(&c) {
                    let center = c.world_center();
                    let vx = center[0] - player_pos[0];
                    let vz = center[1] - player_pos[1];
                    let dist_sq = vx * vx + vz * vz;
                    let forward_dot = vx * player_forward_xz[0] + vz * player_forward_xz[1];
                    let score = dist_sq - forward_dot * 4.0;
                    candidates.push((score, c));
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

        let available = self.max_in_flight.saturating_sub(self.in_flight_count());
        for (_, coord) in candidates.into_iter().take(available) {
            self.chunks.insert(
                coord,
                ManagedChunk {
                    coord,
                    lifecycle: ChunkLifecycle::Pending,
                    blueprint: None,
                    mutated_count: 0,
                    last_mutation_note: None,
                    dirty_render: true,
                    requested_at_secs: self.elapsed_secs,
                },
            );
            out.chunks_to_generate.push(coord);
        }

        // Behind-the-back Non-Euclidean mutation accelerates slightly in Acts 2..4!
        let act_accel = 1.0 + (self.act as f32 * 0.14);
        self.mutation_cooldown -= dt * act_accel;
        if self.mutation_cooldown <= 0.0 {
            self.mutation_cooldown = self.difficulty.mutation_interval_secs();
            if let Some(mutated) = self.try_mutate_behind_player(player_pos, player_forward_xz) {
                out.mutated_chunks.push(mutated);
            }
        }

        let in_void = match self.chunks.get(&player_chunk) {
            None => true,
            Some(c) => matches!(c.lifecycle, ChunkLifecycle::Pending),
        };
        out.in_pending_frontier = in_void;
        if in_void && is_sprinting {
            self.void_breach_exposure_secs += dt;
            let threshold = match self.difficulty {
                Difficulty::Lucid => 0.85,
                Difficulty::Liminal => 1.15,
                Difficulty::Abyss => 1.45,
            };
            if self.void_breach_exposure_secs >= threshold {
                out.void_breach_triggered = true;
                log_event(
                    LogLevel::Info,
                    "director",
                    format!(
                        "void breach triggered at ({}, {}) after {:.2}s!",
                        player_chunk.x, player_chunk.z, self.elapsed_secs
                    ),
                );
            }
        } else if in_void {
            // Walking slowly into a slow-AI Pending chunk waits peacefully instead of killing the run!
            self.void_breach_exposure_secs = (self.void_breach_exposure_secs - dt * 0.5).max(0.0);
        } else {
            self.void_breach_exposure_secs = (self.void_breach_exposure_secs - dt * 1.5).max(0.0);
        }

        out
    }

    fn try_mutate_behind_player(
        &mut self,
        player_pos: [f32; 2],
        player_forward_xz: [f32; 2],
    ) -> Option<(ChunkCoord, String)> {
        let player_chunk = ChunkCoord::from_world(player_pos[0], player_pos[1]);
        let [fx_raw, fz_raw] = player_forward_xz;
        let fwd_len = (fx_raw * fx_raw + fz_raw * fz_raw).sqrt().max(0.001);
        let fx = fx_raw / fwd_len;
        let fz = fz_raw / fwd_len;

        let target_coord = self
            .chunks
            .values()
            .filter(|c| {
                c.coord != player_chunk
                    && c.coord != ChunkCoord::new(0, 0)
                    && matches!(c.lifecycle, ChunkLifecycle::Settled)
                    && c.mutated_count < 2
            })
            .filter_map(|c| {
                let center = c.coord.world_center();
                let dx = center[0] - player_pos[0];
                let dz = center[1] - player_pos[1];
                let dist = (dx * dx + dz * dz).sqrt();
                if dist < CHUNK_SIZE * 0.85 || dist > CHUNK_SIZE * 3.0 {
                    return None;
                }
                let dot = (dx * fx + dz * fz) / dist;
                if dot < -0.25 {
                    Some((dist, c.coord))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, coord)| coord)?;

        let seed = self.seed;
        let act = self.act;
        let lang = self.language;
        let archive = self.archive.clone();
        let (mut rewritten, note, next_idx) = {
            let chunk = self.chunks.get(&target_coord)?;
            let bp = chunk.blueprint.as_ref()?;
            let idx = chunk.mutated_count + 1;
            let (r, n) = mutate_chunk_behind_back(bp, target_coord, idx, seed, act, lang, &archive);
            (r, n, idx)
        };
        self.reconcile_doors(target_coord, &mut rewritten);

        let doors = rewritten.doors;
        let chunk = self.chunks.get_mut(&target_coord)?;
        chunk.blueprint = Some(rewritten);
        chunk.mutated_count = next_idx;
        chunk.last_mutation_note = Some(note.clone());
        chunk.dirty_render = true;
        self.door_memory.insert(target_coord, doors);

        log_event(
            LogLevel::Info,
            "director",
            format!(
                "non-Euclidean behind-the-back mutation at ({}, {}): {note}",
                target_coord.x, target_coord.z
            ),
        );
        Some((target_coord, note))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconciles_doorways_with_origin_so_no_wall_blocks_open_door() {
        let arch = SubjectArchive::default();
        let mut director =
            DreamDirector::new(123, Difficulty::Lucid, Language::English, arch.clone());
        let out = director.tick(0.1, [0.0, 0.0], [0.0, -1.0], false);
        assert!(!out.chunks_to_generate.is_empty());

        let north = ChunkCoord::new(0, -1);
        director.chunks.entry(north).or_insert(ManagedChunk {
            coord: north,
            lifecycle: ChunkLifecycle::Pending,
            blueprint: None,
            mutated_count: 0,
            last_mutation_note: None,
            dirty_render: true,
            requested_at_secs: 0.0,
        });
        let mut bp =
            generate_procedural_chunk(north, 123, Difficulty::Lucid, 0, Language::English, &arch);
        bp.doors.south = false;
        director.complete_chunk_generation(north, bp);
        // Origin (0,0) has doors.north == true, so (0,-1).doors.south MUST be forced true!
        assert!(
            director.chunks[&north]
                .blueprint
                .as_ref()
                .unwrap()
                .doors
                .south
        );
    }

    #[test]
    fn sprinting_into_ungenerated_chunk_triggers_void_breach() {
        let mut director = DreamDirector::new(
            99,
            Difficulty::Lucid,
            Language::Chinese,
            SubjectArchive::default(),
        );
        let mut breached = false;
        for _ in 0..16 {
            let out = director.tick(0.1, [0.0, -36.0], [0.0, -1.0], true);
            if out.void_breach_triggered {
                breached = true;
                break;
            }
        }
        assert!(breached);
    }

    #[test]
    fn walking_into_pending_chunk_does_not_trigger_void_breach() {
        let mut director = DreamDirector::new(
            99,
            Difficulty::Lucid,
            Language::Chinese,
            SubjectArchive::default(),
        );
        for _ in 0..30 {
            let out = director.tick(0.1, [0.0, -36.0], [0.0, -1.0], false);
            assert!(!out.void_breach_triggered);
            assert!(out.in_pending_frontier);
        }
    }

    #[test]
    fn reconcile_doors_keeps_ungenerated_sides_open_to_avoid_dead_ends() {
        let arch = SubjectArchive::default();
        let mut director =
            DreamDirector::new(12, Difficulty::Liminal, Language::English, arch.clone());
        let west_nb = ChunkCoord::new(1, 0);
        let mut west_bp = generate_procedural_chunk(
            west_nb,
            12,
            Difficulty::Liminal,
            0,
            Language::English,
            &arch,
        );
        west_bp.doors.east = false;
        director.chunks.insert(
            west_nb,
            ManagedChunk {
                coord: west_nb,
                lifecycle: ChunkLifecycle::Settled,
                blueprint: Some(west_bp),
                mutated_count: 0,
                last_mutation_note: None,
                dirty_render: false,
                requested_at_secs: 0.0,
            },
        );
        let target = ChunkCoord::new(2, 0);
        director.chunks.insert(
            target,
            ManagedChunk {
                coord: target,
                lifecycle: ChunkLifecycle::Pending,
                blueprint: None,
                mutated_count: 0,
                last_mutation_note: None,
                dirty_render: true,
                requested_at_secs: 0.0,
            },
        );
        let mut bp =
            generate_procedural_chunk(target, 12, Difficulty::Liminal, 0, Language::English, &arch);
        bp.doors.north = false;
        bp.doors.south = false;
        bp.doors.east = false;
        bp.doors.west = true;
        director.complete_chunk_generation(target, bp);
        let doors = director.chunks[&target].blueprint.as_ref().unwrap().doors;
        assert!(!doors.west);
        let open = [doors.north, doors.south, doors.east, doors.west]
            .into_iter()
            .filter(|&o| o)
            .count();
        assert!(open >= 2);
    }

    #[test]
    fn mutates_settled_chunk_behind_player_view() {
        let arch = SubjectArchive::default();
        let mut director =
            DreamDirector::new(55, Difficulty::Liminal, Language::English, arch.clone());
        let back_coord = ChunkCoord::new(0, 1);
        let bp = generate_procedural_chunk(
            back_coord,
            55,
            Difficulty::Liminal,
            2,
            Language::English,
            &arch,
        );
        director.chunks.insert(
            back_coord,
            ManagedChunk {
                coord: back_coord,
                lifecycle: ChunkLifecycle::Settled,
                blueprint: Some(bp),
                mutated_count: 0,
                last_mutation_note: None,
                dirty_render: false,
                requested_at_secs: 0.0,
            },
        );
        let mutated = director.force_backlash_mutation([0.0, 0.0], [0.0, -1.0]);
        assert!(mutated.is_some());
        assert_eq!(director.chunks[&back_coord].mutated_count, 1);
    }
}
