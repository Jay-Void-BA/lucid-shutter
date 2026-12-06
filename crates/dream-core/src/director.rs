use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::blueprint::{ChunkBlueprint, ChunkCoord};
use crate::logging::{log_event, LogLevel};
use crate::procedural::{generate_procedural_chunk, mutate_chunk_behind_back};
use crate::{Difficulty, CHUNK_SIZE};

/// Visual & logical lifecycle state of a single dream chunk.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ChunkLifecycle {
    /// Request dispatched; terrain has not arrived yet (exposed ungenerated void).
    Pending,
    /// Blueprint arrived; geometry is visibly materializing from wireframe to solid.
    Weaving { progress: f32 },
    /// Fully materialized liminal room.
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
}

/// Orchestrates streaming AI chunk generation, visible weaving phases, out-of-sight
/// Non-Euclidean mutations, and Void Breach detection when the player outruns the AI.
pub struct DreamDirector {
    pub seed: u64,
    pub difficulty: Difficulty,
    pub chunks: HashMap<ChunkCoord, ManagedChunk>,
    pub elapsed_secs: f32,
    mutation_cooldown: f32,
    max_in_flight: usize,
    void_breach_exposure_secs: f32,
}

impl DreamDirector {
    pub fn new(seed: u64, difficulty: Difficulty) -> Self {
        let mut chunks = HashMap::new();
        let origin = ChunkCoord::new(0, 0);
        let origin_bp = generate_procedural_chunk(origin, seed, difficulty);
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
            chunks,
            elapsed_secs: 0.0,
            mutation_cooldown: difficulty.mutation_interval_secs(),
            max_in_flight: 3,
            void_breach_exposure_secs: 0.0,
        }
    }

    pub fn in_flight_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|c| matches!(c.lifecycle, ChunkLifecycle::Pending))
            .count()
    }

    /// Deliver an asynchronously generated chunk blueprint (from external AI or local engine).
    pub fn complete_chunk_generation(&mut self, coord: ChunkCoord, mut blueprint: ChunkBlueprint) {
        blueprint.sanitize();
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.blueprint = Some(blueprint);
            chunk.lifecycle = ChunkLifecycle::Weaving { progress: 0.0 };
            chunk.dirty_render = true;
            log_event(
                LogLevel::Debug,
                "director",
                format!("chunk ({}, {}) entered Weaving phase", coord.x, coord.z),
            );
        }
    }

    /// Fallback when an AI request errors or times out so the dream either weaves a fallback
    /// chunk or exposes a glitch.
    pub fn fail_chunk_generation_with_fallback(&mut self, coord: ChunkCoord, reason: &str) {
        log_event(
            LogLevel::Warn,
            "director",
            format!(
                "AI chunk ({}, {}) failed ({reason}); falling back to procedural dream engine",
                coord.x, coord.z
            ),
        );
        let fallback = generate_procedural_chunk(coord, self.seed, self.difficulty);
        self.complete_chunk_generation(coord, fallback);
    }

    /// Build a compact neighbor summary string for low-token AI generation context.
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
            "adjacent to origin tiled poolroom".to_string()
        } else {
            parts.join(", ")
        }
    }

    /// Force an immediate behind-the-back Non-Euclidean mutation (triggered on dream backlash).
    pub fn force_backlash_mutation(
        &mut self,
        player_pos: [f32; 2],
        player_forward_xz: [f32; 2],
    ) -> Option<(ChunkCoord, String)> {
        self.try_mutate_behind_player(player_pos, player_forward_xz)
    }

    /// Advance streaming, weaving progress, out-of-sight mutations, and void-breach detection.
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

        // 1) Advance weaving progress on arriving chunks.
        let weave_secs = self.difficulty.weaving_duration_secs().max(0.4);
        for chunk in self.chunks.values_mut() {
            if let ChunkLifecycle::Weaving { progress } = &mut chunk.lifecycle {
                *progress = (*progress + dt / weave_secs).min(1.0);
                if *progress >= 1.0 {
                    chunk.lifecycle = ChunkLifecycle::Settled;
                }
            }
        }

        // 2) Queue frontier chunks around the player's current position within prefetch radius.
        let player_chunk = ChunkCoord::from_world(player_pos[0], player_pos[1]);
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
                    // Slightly prioritize chunks in front of where the player is looking.
                    let forward_dot = vx * player_forward_xz[0] + vz * player_forward_xz[1];
                    let score = dist_sq - forward_dot * 4.0;
                    candidates.push((score, c));
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut in_flight = self.in_flight_count();
        for (_, coord) in candidates {
            if in_flight >= self.max_in_flight {
                break;
            }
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
            in_flight += 1;
        }

        // 3) Out-of-sight Non-Euclidean behind-the-back mutation timer.
        self.mutation_cooldown -= dt;
        if self.mutation_cooldown <= 0.0 {
            self.mutation_cooldown = self.difficulty.mutation_interval_secs();
            if let Some(mutated) = self.try_mutate_behind_player(player_pos, player_forward_xz) {
                out.mutated_chunks.push(mutated);
            }
        }

        // 4) Void Breach detection: player ran fast enough into an ungenerated (Pending) chunk!
        let in_void = match self.chunks.get(&player_chunk) {
            None => true,
            Some(c) => matches!(c.lifecycle, ChunkLifecycle::Pending),
        };
        if in_void {
            let rate = if is_sprinting { 1.45 } else { 0.85 };
            self.void_breach_exposure_secs += dt * rate;
            let threshold = match self.difficulty {
                Difficulty::Lucid => 0.45,
                Difficulty::Liminal => 0.70,
                Difficulty::Abyss => 0.95,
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
                // Strictly behind the player's field of view.
                if dot < -0.25 {
                    Some((dist, c.coord))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, coord)| coord)?;

        let chunk = self.chunks.get_mut(&target_coord)?;
        let bp = chunk.blueprint.as_ref()?;
        let next_idx = chunk.mutated_count + 1;
        let (rewritten, note) = mutate_chunk_behind_back(bp, target_coord, next_idx, self.seed);
        chunk.blueprint = Some(rewritten);
        chunk.mutated_count = next_idx;
        chunk.last_mutation_note = Some(note.clone());
        chunk.dirty_render = true;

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
    fn requests_frontier_chunks_and_weaves_to_settled() {
        let mut director = DreamDirector::new(123, Difficulty::Lucid);
        let out = director.tick(0.1, [0.0, 0.0], [0.0, -1.0], false);
        assert!(!out.chunks_to_generate.is_empty());

        let target = out.chunks_to_generate[0];
        let bp = generate_procedural_chunk(target, 123, Difficulty::Lucid);
        director.complete_chunk_generation(target, bp);
        assert!(matches!(
            director.chunks[&target].lifecycle,
            ChunkLifecycle::Weaving { .. }
        ));

        for _ in 0..40 {
            director.tick(0.1, [0.0, 0.0], [0.0, -1.0], false);
        }
        assert_eq!(director.chunks[&target].lifecycle, ChunkLifecycle::Settled);
    }

    #[test]
    fn sprinting_into_ungenerated_chunk_triggers_void_breach() {
        let mut director = DreamDirector::new(99, Difficulty::Lucid);
        // Sprint far ahead into an ungenerated coordinate before AI returns it.
        let mut breached = false;
        for _ in 0..10 {
            let out = director.tick(0.1, [0.0, -36.0], [0.0, -1.0], true);
            if out.void_breach_triggered {
                breached = true;
                break;
            }
        }
        assert!(breached);
    }

    #[test]
    fn mutates_settled_chunk_behind_player_view() {
        let mut director = DreamDirector::new(55, Difficulty::Liminal);
        let back_coord = ChunkCoord::new(0, 1);
        director.chunks.insert(
            back_coord,
            ManagedChunk {
                coord: back_coord,
                lifecycle: ChunkLifecycle::Settled,
                blueprint: Some(generate_procedural_chunk(
                    back_coord,
                    55,
                    Difficulty::Liminal,
                )),
                mutated_count: 0,
                last_mutation_note: None,
                dirty_render: false,
                requested_at_secs: 0.0,
            },
        );
        // Player at origin facing -Z (north); chunk (0, 1) is directly behind at +Z.
        let mutated = director.force_backlash_mutation([0.0, 0.0], [0.0, -1.0]);
        assert!(mutated.is_some());
        assert_eq!(director.chunks[&back_coord].mutated_count, 1);
    }
}
