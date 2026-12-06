use serde::{Deserialize, Serialize};

use crate::Difficulty;

/// Player locomotion state feeding the realistic human physiology stamina model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementEffort {
    Idle,
    Walking,
    Sprinting,
}

/// Realistic human stamina, heart-rate (BPM), oxygen-debt delay, and exhaustion tracker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanStamina {
    /// Current energy level in 0.0..=100.0.
    pub current: f32,
    /// Maximum energy capacity (100.0).
    pub max: f32,
    /// Estimated heart rate in beats per minute (resting ~68 BPM, peak ~178 BPM).
    pub heart_rate_bpm: f32,
    /// True once stamina hits 0; stays true until stamina recovers above the exhaustion threshold.
    pub exhausted: bool,
    /// Remaining oxygen-debt delay (seconds) right after stopping a sprint.
    pub recovery_delay: f32,
    /// Running breath-cycle phase in radians for handheld camera sway and audio pulse.
    pub breath_phase: f32,
}

impl Default for HumanStamina {
    fn default() -> Self {
        Self::new()
    }
}

impl HumanStamina {
    pub fn new() -> Self {
        Self {
            current: 100.0,
            max: 100.0,
            heart_rate_bpm: 68.0,
            exhausted: false,
            recovery_delay: 0.0,
            breath_phase: 0.0,
        }
    }

    /// Whether the player is physiologically allowed to sprint right now.
    pub fn can_sprint(&self) -> bool {
        !self.exhausted && self.current > 0.5
    }

    /// Normalized stamina fraction in 0.0..=1.0.
    pub fn ratio(&self) -> f32 {
        (self.current / self.max).clamp(0.0, 1.0)
    }

    /// Effective speed multiplier combining difficulty, lactic fatigue (<25%), and exhaustion.
    pub fn effective_speed_multiplier(&self, difficulty: Difficulty, wants_sprint: bool) -> f32 {
        if wants_sprint && self.can_sprint() {
            let base = difficulty.sprint_multiplier();
            if self.current < 25.0 {
                // Smooth lactic-acid slowdown when energy drops below 25%.
                let t = (self.current / 25.0).clamp(0.0, 1.0);
                1.0 + (base - 1.0) * (0.45 + 0.55 * t)
            } else {
                base
            }
        } else if self.exhausted {
            // Heavy-legged recovery pace while catching breath.
            0.86
        } else {
            1.0
        }
    }

    /// Camera breathing sway amplitude (radians) driven by elevated heart rate and fatigue.
    pub fn camera_sway_amplitude(&self) -> f32 {
        let exertion = ((self.heart_rate_bpm - 72.0) / 106.0).clamp(0.0, 1.0);
        let exhaustion_bonus = if self.exhausted { 0.008 } else { 0.0 };
        0.0015 + exertion * exertion * 0.014 + exhaustion_bonus
    }

    /// Advance human stamina and heart-rate physiology by `dt` seconds.
    ///
    /// - `assimilation`: 0.0..=100.0 dream pressure, slightly suppressing recovery and raising pulse.
    /// - Returns the actual `MovementEffort` achieved after exhaustion gating.
    pub fn tick(
        &mut self,
        dt: f32,
        requested: MovementEffort,
        difficulty: Difficulty,
        assimilation: f32,
    ) -> MovementEffort {
        let dt = dt.clamp(0.0, 0.25);
        let (drain_rate, walk_regen, idle_regen, re_sprint_threshold) = match difficulty {
            Difficulty::Lucid => (13.0_f32, 11.0_f32, 24.0_f32, 20.0_f32),
            Difficulty::Liminal => (16.0_f32, 8.5_f32, 20.0_f32, 25.0_f32),
            Difficulty::Abyss => (20.0_f32, 6.5_f32, 17.0_f32, 30.0_f32),
        };

        let pressure = (assimilation / 100.0).clamp(0.0, 1.0);
        let regen_factor = 1.0 - pressure * 0.28;

        let actual = match requested {
            MovementEffort::Sprinting if self.can_sprint() => MovementEffort::Sprinting,
            MovementEffort::Sprinting => MovementEffort::Walking,
            other => other,
        };

        match actual {
            MovementEffort::Sprinting => {
                // Slight anaerobic drain increase when pushing near exhaustion.
                let fatigue_cost = if self.current < 25.0 { 1.15 } else { 1.0 };
                self.current = (self.current - drain_rate * fatigue_cost * dt).max(0.0);
                self.recovery_delay = 0.70;
                if self.current <= 0.01 {
                    self.current = 0.0;
                    self.exhausted = true;
                }
            }
            MovementEffort::Walking => {
                self.apply_recovery(dt, walk_regen * regen_factor);
            }
            MovementEffort::Idle => {
                self.apply_recovery(dt, idle_regen * regen_factor);
            }
        }

        if self.exhausted && self.current >= re_sprint_threshold {
            self.exhausted = false;
        }

        // Update physiological heart rate (fast rise under sprint, slower aerobic cooldown,
        // and elevated lingering pulse while exhausted).
        let resting_bpm = 68.0 + pressure * 18.0;
        let exhausted_floor = if self.exhausted { 34.0 } else { 0.0 };
        let target_bpm = match actual {
            MovementEffort::Sprinting => 168.0 + (1.0 - self.ratio()) * 14.0,
            MovementEffort::Walking => {
                resting_bpm + 22.0 + (1.0 - self.ratio()) * 20.0 + exhausted_floor
            }
            MovementEffort::Idle => resting_bpm + (1.0 - self.ratio()) * 18.0 + exhausted_floor,
        };
        let bpm_rate = if target_bpm > self.heart_rate_bpm {
            1.65
        } else if self.exhausted {
            0.25
        } else {
            0.55
        };
        self.heart_rate_bpm += (target_bpm - self.heart_rate_bpm) * (1.0 - (-bpm_rate * dt).exp());

        // Breathing cycle speeds up with heart rate (0.28 Hz resting -> ~0.85 Hz sprinting).
        let breaths_per_sec = 0.28 + ((self.heart_rate_bpm - 68.0) / 110.0).clamp(0.0, 1.0) * 0.58;
        let tau = std::f32::consts::TAU;
        self.breath_phase = (self.breath_phase + dt * breaths_per_sec * tau) % tau;

        actual
    }

    fn apply_recovery(&mut self, dt: f32, full_rate: f32) {
        if self.recovery_delay > 0.0 {
            self.recovery_delay = (self.recovery_delay - dt).max(0.0);
            // Oxygen-debt phase recovers at only 25% of normal aerobic speed.
            self.current = (self.current + full_rate * 0.25 * dt).min(self.max);
        } else {
            self.current = (self.current + full_rate * dt).min(self.max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_recovers_faster_than_walking() {
        let mut idle_state = HumanStamina {
            current: 40.0,
            recovery_delay: 0.0,
            ..HumanStamina::new()
        };
        let mut walk_state = idle_state.clone();

        for _ in 0..20 {
            idle_state.tick(0.1, MovementEffort::Idle, Difficulty::Liminal, 0.0);
            walk_state.tick(0.1, MovementEffort::Walking, Difficulty::Liminal, 0.0);
        }

        assert!(idle_state.current > walk_state.current);
        assert!(walk_state.current > 40.0);
    }

    #[test]
    fn sprinting_drains_to_exhaustion_and_requires_threshold() {
        let mut stamina = HumanStamina::new();
        for _ in 0..80 {
            stamina.tick(0.1, MovementEffort::Sprinting, Difficulty::Liminal, 0.0);
        }
        assert!(stamina.exhausted);
        assert!(!stamina.can_sprint());
        assert!(stamina.heart_rate_bpm > 140.0);

        // Recover only briefly: still exhausted below threshold.
        stamina.tick(0.5, MovementEffort::Idle, Difficulty::Liminal, 0.0);
        assert!(stamina.exhausted);

        // Rest long enough to clear oxygen debt and pass the 25% threshold.
        for _ in 0..30 {
            stamina.tick(0.1, MovementEffort::Idle, Difficulty::Liminal, 0.0);
        }
        assert!(!stamina.exhausted);
        assert!(stamina.can_sprint());
    }

    #[test]
    fn high_assimilation_slows_recovery() {
        let mut calm = HumanStamina {
            current: 30.0,
            ..HumanStamina::new()
        };
        let mut pressured = calm.clone();

        for _ in 0..20 {
            calm.tick(0.1, MovementEffort::Idle, Difficulty::Liminal, 0.0);
            pressured.tick(0.1, MovementEffort::Idle, Difficulty::Liminal, 90.0);
        }

        assert!(calm.current > pressured.current);
    }
}
