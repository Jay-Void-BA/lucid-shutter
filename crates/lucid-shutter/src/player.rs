use std::f32::consts::FRAC_PI_2;

use bevy::input::mouse::MouseMotion;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use dream_core::blueprint::ChunkCoord;
use dream_core::flaw::AwakeningKind;
use dream_core::logging::{log_event, LogLevel};
use dream_core::stamina::MovementEffort;

use crate::app_state::{
    GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice, TouchControls,
};
use crate::audio::{play_sfx, ProceduralSfx};
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::WallCollider;

#[derive(Component)]
pub struct PlayerRig {
    pub yaw: f32,
    pub pitch: f32,
    pub bob_phase: f32,
}

#[derive(Component)]
pub struct MainCamera;

pub fn setup_player_and_camera(mut commands: Commands) {
    commands
        .spawn((
            PlayerRig {
                yaw: 0.0,
                pitch: -0.04,
                bob_phase: 0.0,
            },
            Transform::from_xyz(0.0, 1.68, 2.2),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                MainCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 72.0_f32.to_radians(),
                    ..default()
                }),
                DistanceFog {
                    color: Color::srgba(0.84, 0.88, 0.90, 1.0),
                    falloff: FogFalloff::Exponential { density: 0.042 },
                    ..default()
                },
            ));
        });
}

pub fn reset_player_transform(
    query: &mut Query<(&mut PlayerRig, &mut Transform)>,
    pos: Vec3,
    yaw: f32,
) {
    for (mut rig, mut tf) in query.iter_mut() {
        tf.translation = pos;
        tf.rotation = Quat::from_rotation_y(yaw);
        rig.yaw = yaw;
        rig.pitch = -0.02;
        rig.bob_phase = 0.0;
    }
}

/// Manage desktop cursor pointer lock cleanly across game states and modal overlays.
pub fn sync_cursor_lock(
    state: Res<State<GameState>>,
    log_panel: Res<LogPanelState>,
    touch: Res<TouchControls>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Ok(mut window) = windows.get_single_mut() else {
        return;
    };
    let in_playable_3d = matches!(*state.get(), GameState::Playing | GameState::Bedroom)
        && !log_panel.visible
        && !touch.show_touch_hud;

    if !in_playable_3d {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    } else if mouse_buttons.just_pressed(MouseButton::Left)
        && window.cursor_options.grab_mode == CursorGrabMode::None
    {
        #[cfg(target_os = "windows")]
        {
            window.cursor_options.grab_mode = CursorGrabMode::Confined;
        }
        #[cfg(not(target_os = "windows"))]
        {
            window.cursor_options.grab_mode = CursorGrabMode::Locked;
        }
        window.cursor_options.visible = false;
    }
}

/// Capture touch gestures for Android / iOS virtual left joystick and right-side look pad.
pub fn read_mobile_touch_input(
    state: Res<State<GameState>>,
    mut touch_events: EventReader<TouchInput>,
    mut touch: ResMut<TouchControls>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    touch.look_delta = Vec2::ZERO;
    if !matches!(*state.get(), GameState::Playing | GameState::Bedroom) {
        touch.move_axis = Vec2::ZERO;
        touch.move_touch_id = None;
        touch.look_touch_id = None;
        return;
    }

    let width = windows.get_single().map(|w| w.width()).unwrap_or(1280.0);
    let height = windows.get_single().map(|w| w.height()).unwrap_or(720.0);

    for ev in touch_events.read() {
        touch.show_touch_hud = true;
        // Ignore touches on the bottom-right touch button cluster or top HUD bar.
        let in_top_bar = ev.position.y < 84.0;
        let in_right_buttons = ev.position.x > width * 0.74 && ev.position.y > height * 0.56;

        match ev.phase {
            TouchPhase::Started => {
                if in_top_bar || in_right_buttons {
                    continue;
                }
                if ev.position.x < width * 0.45 && touch.move_touch_id.is_none() {
                    touch.move_touch_id = Some(ev.id);
                    touch.move_origin = ev.position;
                    touch.move_axis = Vec2::ZERO;
                } else if ev.position.x >= width * 0.45 && touch.look_touch_id.is_none() {
                    touch.look_touch_id = Some(ev.id);
                    touch.look_last = ev.position;
                }
            }
            TouchPhase::Moved => {
                if touch.move_touch_id == Some(ev.id) {
                    let delta = (ev.position - touch.move_origin) / 72.0;
                    touch.move_axis = delta.clamp_length_max(1.0);
                } else if touch.look_touch_id == Some(ev.id) {
                    let last = touch.look_last;
                    touch.look_delta += ev.position - last;
                    touch.look_last = ev.position;
                }
            }
            TouchPhase::Ended | TouchPhase::Canceled => {
                if touch.move_touch_id == Some(ev.id) {
                    touch.move_touch_id = None;
                    touch.move_axis = Vec2::ZERO;
                }
                if touch.look_touch_id == Some(ev.id) {
                    touch.look_touch_id = None;
                }
            }
        }
    }
}

/// First-person locomotion, collision, realistic human stamina physiology, camera breathing sway,
/// dream streaming, and Void Breach awakening detection.
#[allow(clippy::too_many_arguments)]
pub fn update_player_and_dream(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse_motion: EventReader<MouseMotion>,
    windows: Query<&Window, With<PrimaryWindow>>,
    touch: Res<TouchControls>,
    cam_state: Res<LucidCameraState>,
    log_panel: Res<LogPanelState>,
    mut session: ResMut<GameSession>,
    (mut toast, mut sfx): (ResMut<ToastNotice>, ResMut<ProceduralSfx>),
    bridge: Res<RuntimeBridge>,
    colliders: Query<&WallCollider>,
    mut rig_q: Query<(&mut PlayerRig, &mut Transform), Without<MainCamera>>,
    mut cam_q: Query<(&mut Transform, &mut Projection, &mut DistanceFog), With<MainCamera>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let current_state = *state.get();

    if toast.timer > 0.0 {
        toast.timer = (toast.timer - dt).max(0.0);
    }

    // Gentle title/settings background drift.
    if matches!(current_state, GameState::Title | GameState::Settings) {
        let t = time.elapsed_secs();
        if let Ok((_, mut rig_tf)) = rig_q.get_single_mut() {
            rig_tf.translation = Vec3::new((t * 0.25).sin() * 1.4, 1.68, 2.2);
            rig_tf.rotation = Quat::from_rotation_y((t * 0.18).sin() * 0.35);
        }
        return;
    }

    if current_state == GameState::Awakening {
        session.awakening_timer += dt;
        if let Ok((_, _, mut fog)) = cam_q.get_single_mut() {
            let whiteout = (session.awakening_timer * 0.35).clamp(0.0, 1.0);
            fog.color = Color::srgba(
                0.84 + 0.16 * whiteout,
                0.88 + 0.12 * whiteout,
                0.90 + 0.10 * whiteout,
                1.0,
            );
            fog.falloff = FogFalloff::Exponential {
                density: 0.042 + whiteout * 0.14,
            };
        }
        return;
    }

    if !matches!(current_state, GameState::Playing | GameState::Bedroom) || log_panel.visible {
        return;
    }

    let Ok((mut rig, mut rig_tf)) = rig_q.get_single_mut() else {
        return;
    };

    // 1) Look rotation (desktop locked mouse + mobile right-pad drag)
    let locked = windows
        .get_single()
        .map(|w| w.cursor_options.grab_mode != CursorGrabMode::None)
        .unwrap_or(false);
    let sens = session.config.mouse_sensitivity;
    if locked {
        for ev in mouse_motion.read() {
            rig.yaw -= ev.delta.x * sens;
            rig.pitch = (rig.pitch - ev.delta.y * sens).clamp(-FRAC_PI_2 + 0.12, FRAC_PI_2 - 0.12);
        }
    } else {
        mouse_motion.clear();
    }
    if touch.look_delta.length_squared() > 0.0 {
        rig.yaw -= touch.look_delta.x * 0.0045;
        rig.pitch =
            (rig.pitch - touch.look_delta.y * 0.0045).clamp(-FRAC_PI_2 + 0.12, FRAC_PI_2 - 0.12);
    }

    // 2) Movement intent (WASD + mobile virtual joystick)
    let mut wish = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        wish.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        wish.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        wish.x += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        wish.x -= 1.0;
    }
    if touch.move_axis.length_squared() > 0.01 {
        wish.x += touch.move_axis.x;
        wish.y -= touch.move_axis.y;
    }

    let is_moving = wish.length_squared() > 0.02;
    let wants_sprint = is_moving
        && !cam_state.raised
        && (keys.pressed(KeyCode::ShiftLeft)
            || keys.pressed(KeyCode::ShiftRight)
            || touch.sprint_toggled);

    let requested_effort = if !is_moving {
        MovementEffort::Idle
    } else if wants_sprint {
        MovementEffort::Sprinting
    } else {
        MovementEffort::Walking
    };

    // 3) Advance realistic human stamina & heart rate physiology
    let was_exhausted = session.stamina.exhausted;
    let diff = session.config.difficulty;
    let assim = session.progress.assimilation;
    let actual_effort = session.stamina.tick(dt, requested_effort, diff, assim);
    if !was_exhausted && session.stamina.exhausted {
        toast.show(
            "EXHAUSTED — Catch your breath (stand still to recover fastest)",
            Color::srgb(1.0, 0.45, 0.35),
            2.6,
        );
        log_event(
            LogLevel::Debug,
            "stamina",
            format!(
                "player exhausted (hr={:.0} BPM)",
                session.stamina.heart_rate_bpm
            ),
        );
    }

    // Heartbeat audio cue when fatigued or heart rate exceeds ~138 BPM
    if session.stamina.exhausted || session.stamina.heart_rate_bpm > 138.0 {
        sfx.heartbeat_timer -= dt;
        if sfx.heartbeat_timer <= 0.0 {
            let interval = (60.0 / session.stamina.heart_rate_bpm.clamp(90.0, 185.0)).max(0.34);
            sfx.heartbeat_timer = interval;
            play_sfx(&mut commands, sfx.heartbeat.clone());
        }
    }

    // 4) Move player with backlash drag & wall AABB slide collision
    let base_walk_speed = 4.4;
    let speed_mult = session
        .stamina
        .effective_speed_multiplier(diff, actual_effort == MovementEffort::Sprinting);
    let backlash_slow = if session.progress.backlash_timer > 0.0 {
        0.65
    } else {
        1.0
    };
    let move_speed = base_walk_speed * speed_mult * backlash_slow;

    let forward = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
    let right = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
    let mut delta_xz = Vec2::ZERO;
    if is_moving {
        let dir = (forward * wish.y + right * wish.x).normalize_or_zero();
        delta_xz = Vec2::new(dir.x, dir.z) * move_speed * dt;
        rig.bob_phase += dt * (7.5 * speed_mult);
    }

    let radius = 0.38;
    let mut next_x = rig_tf.translation.x + delta_xz.x;
    let mut next_z = rig_tf.translation.z + delta_xz.y;

    for wall in &colliders {
        // Test X axis
        if next_x + radius > wall.min.x
            && next_x - radius < wall.max.x
            && rig_tf.translation.z + radius > wall.min.y
            && rig_tf.translation.z - radius < wall.max.y
        {
            next_x = rig_tf.translation.x;
        }
        // Test Z axis
        if next_x + radius > wall.min.x
            && next_x - radius < wall.max.x
            && next_z + radius > wall.min.y
            && next_z - radius < wall.max.y
        {
            next_z = rig_tf.translation.z;
        }
    }

    if current_state == GameState::Bedroom {
        next_x = next_x.clamp(-3.4, 3.4);
        next_z = next_z.clamp(-3.4, 3.4);
    }

    rig_tf.translation.x = next_x;
    rig_tf.translation.z = next_z;
    rig_tf.translation.y = 1.68
        + if is_moving {
            rig.bob_phase.sin() * 0.045
        } else {
            0.0
        };
    rig_tf.rotation = Quat::from_rotation_y(rig.yaw);

    // 5) Camera pitch + physiological breathing sway + zoom/backlash FOV & fog
    let sway_amp = session.stamina.camera_sway_amplitude();
    let breath = session.stamina.breath_phase;
    let sway_pitch = breath.sin() * sway_amp;
    let sway_roll = (breath * 0.5).cos() * sway_amp * 0.75;

    if session.progress.backlash_timer > 0.0 {
        session.progress.backlash_timer = (session.progress.backlash_timer - dt).max(0.0);
    }
    let backlash_pulse = (session.progress.backlash_timer / 2.6).clamp(0.0, 1.0);
    let backlash_roll = (time.elapsed_secs() * 14.0).sin() * 0.045 * backlash_pulse;

    if let Ok((mut cam_tf, mut proj, mut fog)) = cam_q.get_single_mut() {
        cam_tf.rotation = Quat::from_rotation_x(rig.pitch + sway_pitch)
            * Quat::from_rotation_z(sway_roll + backlash_roll);

        let target_fov = if cam_state.raised {
            52.0_f32
        } else if actual_effort == MovementEffort::Sprinting {
            78.0_f32
        } else {
            72.0_f32
        } + backlash_pulse * 8.0;

        if let Projection::Perspective(ref mut persp) = *proj {
            let desired = target_fov.to_radians();
            persp.fov += (desired - persp.fov) * (dt * 9.0).min(1.0);
        }

        if current_state == GameState::Playing {
            let base_fog = session
                .director
                .chunks
                .get(&session.current_chunk)
                .and_then(|c| c.blueprint.as_ref())
                .map(|b| b.fog_density)
                .unwrap_or(0.042);
            let density = base_fog + backlash_pulse * 0.05 + (assim / 100.0) * 0.02;
            fog.falloff = FogFalloff::Exponential { density };
            fog.color = Color::srgba(
                0.84 + backlash_pulse * 0.10,
                0.88 - backlash_pulse * 0.14,
                0.90 - backlash_pulse * 0.14,
                1.0,
            );
        }
    }

    // 6) In Dream Playing mode, tick DreamDirector for streaming, behind-the-back rewrites,
    //    and Void Breach awakening when outrunning the AI!
    if current_state == GameState::Playing {
        session.progress.elapsed_secs += dt;
        let player_xz = [rig_tf.translation.x, rig_tf.translation.z];
        let fwd_xz = [-rig.yaw.sin(), -rig.yaw.cos()];
        session.current_chunk = ChunkCoord::from_world(player_xz[0], player_xz[1]);
        if let Some(note) = session
            .director
            .chunks
            .get(&session.current_chunk)
            .and_then(|c| c.blueprint.as_ref())
            .map(|b| b.ambient_note.clone())
        {
            session.current_ambient = note;
        }

        let tick_out = session.director.tick(
            dt,
            player_xz,
            fwd_xz,
            actual_effort == MovementEffort::Sprinting,
        );

        for coord in tick_out.chunks_to_generate {
            let neighbors = session.director.neighbor_context_summary(coord);
            bridge.spawn_chunk_generation(
                session.config.clone(),
                coord,
                neighbors,
                session.seed,
                session.config.difficulty,
            );
        }

        for (coord, _note) in tick_out.mutated_chunks {
            log_event(
                LogLevel::Info,
                "world",
                format!(
                    "something shifted behind you in room ({}, {})",
                    coord.x, coord.z
                ),
            );
        }

        if tick_out.void_breach_triggered {
            session.progress.awakening = Some(AwakeningKind::VoidBreach);
            session.awakening_timer = 0.0;
            play_sfx(&mut commands, sfx.awaken.clone());
            next_state.set(GameState::Awakening);
        }
    }
}
