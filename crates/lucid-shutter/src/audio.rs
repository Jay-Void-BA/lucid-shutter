use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::prelude::*;

/// Procedurally synthesized one-shot WAV sound effects (zero binary audio files in repo).
#[derive(Resource)]
pub struct ProceduralSfx {
    pub shutter: Handle<AudioSource>,
    pub confirm: Handle<AudioSource>,
    pub backlash: Handle<AudioSource>,
    pub heartbeat: Handle<AudioSource>,
    pub awaken: Handle<AudioSource>,
    pub intercom: Handle<AudioSource>,
    pub spatial_fold: Handle<AudioSource>,
    pub heartbeat_timer: f32,
    pub intercom_cooldown: f32,
}

impl FromWorld for ProceduralSfx {
    fn from_world(world: &mut World) -> Self {
        let mut sources = world.resource_mut::<Assets<AudioSource>>();
        let shutter = sources.add(AudioSource {
            bytes: Arc::from(build_shutter_wav()),
        });
        let confirm = sources.add(AudioSource {
            bytes: Arc::from(build_confirm_wav()),
        });
        let backlash = sources.add(AudioSource {
            bytes: Arc::from(build_backlash_wav()),
        });
        let heartbeat = sources.add(AudioSource {
            bytes: Arc::from(build_heartbeat_wav()),
        });
        let awaken = sources.add(AudioSource {
            bytes: Arc::from(build_awaken_wav()),
        });
        let intercom = sources.add(AudioSource {
            bytes: Arc::from(build_intercom_wav()),
        });
        let spatial_fold = sources.add(AudioSource {
            bytes: Arc::from(build_spatial_fold_wav()),
        });

        Self {
            shutter,
            confirm,
            backlash,
            heartbeat,
            awaken,
            intercom,
            spatial_fold,
            heartbeat_timer: 0.0,
            intercom_cooldown: 0.0,
        }
    }
}

impl ProceduralSfx {
    pub fn play_intercom_throttled(&mut self, commands: &mut Commands) {
        if self.intercom_cooldown <= 0.0 {
            self.intercom_cooldown = 1.2;
            play_sfx(commands, self.intercom.clone());
        }
    }
}

pub fn play_sfx(commands: &mut Commands, handle: Handle<AudioSource>) {
    commands.spawn((AudioPlayer::new(handle), PlaybackSettings::DESPAWN));
}

fn encode_mono_wav(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        wav.extend_from_slice(&clamped.to_le_bytes());
    }
    wav
}

fn build_shutter_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.11) as usize;
    let mut out = Vec::with_capacity(n);
    let mut noise: u32 = 0x1234_5678;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = ((noise >> 16) as f32 / 32768.0) - 1.0;
        let click1 = (-t * 95.0).exp() * (white * 0.65 + (TAU * 1150.0 * t).sin() * 0.35);
        let t2 = (t - 0.042).max(0.0);
        let click2 = if t >= 0.042 {
            (-t2 * 110.0).exp() * (white * 0.45 + (TAU * 1750.0 * t2).sin() * 0.25)
        } else {
            0.0
        };
        out.push((click1 + click2) * 0.55);
    }
    encode_mono_wav(sr, &out)
}

fn build_confirm_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.34) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let env = (-t * 8.5).exp();
        let tone1 = (TAU * 587.33 * t).sin();
        let tone2 = if t > 0.09 {
            (TAU * 880.0 * (t - 0.09)).sin()
        } else {
            0.0
        };
        out.push((tone1 * 0.32 + tone2 * 0.35) * env);
    }
    encode_mono_wav(sr, &out)
}

fn build_backlash_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.42) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let env = (-t * 5.2).exp();
        let freq = 140.0 - t * 90.0;
        let sub = (TAU * freq * t).sin();
        let buzz = (TAU * (freq * 1.49) * t).sin() * 0.4;
        out.push((sub + buzz) * env * 0.45);
    }
    encode_mono_wav(sr, &out)
}

fn build_heartbeat_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.28) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let lub = (-t * 36.0).exp() * (TAU * 62.0 * t).sin();
        let t2 = (t - 0.11).max(0.0);
        let dub = if t >= 0.11 {
            (-t2 * 44.0).exp() * (TAU * 52.0 * t2).sin() * 0.72
        } else {
            0.0
        };
        out.push((lub + dub) * 0.42);
    }
    encode_mono_wav(sr, &out)
}

fn build_awaken_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.85) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let attack = (t / 0.12).min(1.0);
        let decay = (-(t - 0.12).max(0.0) * 3.2).exp();
        let chord = (TAU * 440.0 * t).sin()
            + (TAU * 554.37 * t).sin() * 0.8
            + (TAU * 659.25 * t).sin() * 0.7;
        out.push(chord * 0.18 * attack * decay);
    }
    encode_mono_wav(sr, &out)
}

/// Clinical Aperture/SOMNA-LABS two-tone intercom chime + faint robotic voice cadence.
fn build_intercom_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.46) as usize;
    let mut out = Vec::with_capacity(n);
    let mut noise: u32 = 0x9E37_79B9;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let static_crackle = (((noise >> 16) as f32 / 32768.0) - 1.0) * 0.06;
        let tone = if t < 0.14 {
            (TAU * 740.0 * t).sin() * (-t * 14.0).exp()
        } else if t < 0.28 {
            let t2 = t - 0.14;
            (TAU * 554.37 * t2).sin() * (-t2 * 12.0).exp()
        } else {
            // Subtle synthetic formant bleep evoking A.R.I.A.'s intercom vocal cue.
            let t3 = t - 0.28;
            let mod_f = 240.0 + (t3 * 45.0).sin() * 45.0;
            (TAU * mod_f * t3).sin() * (-t3 * 9.0).exp() * 0.55
        };
        out.push((tone * 0.34 + static_crackle * (-t * 4.0).exp()).clamp(-0.9, 0.9));
    }
    encode_mono_wav(sr, &out)
}

/// Uncanny low-frequency phase-shift whoosh when Non-Euclidean spatial folding occurs.
fn build_spatial_fold_wav() -> Vec<u8> {
    let sr = 22_050;
    let n = (sr as f32 * 0.52) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let env = (t / 0.08).min(1.0) * (-t * 4.8).exp();
        let sweep = 180.0 - t * 140.0;
        let s1 = (TAU * sweep * t).sin();
        let s2 = (TAU * (sweep * 1.503) * t).sin() * 0.55;
        out.push((s1 + s2) * env * 0.36);
    }
    encode_mono_wav(sr, &out)
}
