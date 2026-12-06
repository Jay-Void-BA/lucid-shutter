use std::f32::consts::FRAC_PI_2;

use bevy::input::mouse::MouseMotion;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use dream_core::auth::TouchControlScheme;
use dream_core::blueprint::{ChunkCoord, NonEuclideanEffect};
use dream_core::logging::{log_event, LogLevel};
use dream_core::narrative::{
    offline_non_euclidean_taunt, offline_stamina_taunt, offline_void_breach_line, EndingKind,
    Language,
};
use dream_core::stamina::MovementEffort;

use crate::app_state::{
    CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls, TouchRole, TouchZoneKind,
};
use crate::audio::{play_sfx, ProceduralSfx};
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::{WallCollider, WeepingProp};

const MAX_ROT_DELTA_PER_FRAME: f32 = 0.35;

#[derive(Component)]
pub struct PlayerRig {
    pub yaw: f32,
    pub pitch: f32,
    pub bob_phase: f32,
    pub camera_roll_tilt: f32,
}

#[derive(Component)]
pub struct MainCamera;

/// Marker placed on every mobile Touch HUD zone so multi-touch hit-testing is pixel-exact.
#[derive(Component, Clone, Copy)]
pub struct TouchZoneMarker(pub TouchZoneKind);

pub fn setup_player_and_camera(mut commands: Commands) {
    commands
        .spawn((
            PlayerRig {
                yaw: 0.0,
                pitch: -0.04,
                bob_phase: 0.0,
                camera_roll_tilt: 0.0,
            },
            Transform::from_xyz(0.0, 1.68, 2.2),
            Visibility::default(),
        ))
        .with_children(|parent| {
            let mut cam = parent.spawn((
                MainCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 72.0_f32.to_radians(),
                    ..default()
                }),
                DistanceFog {
                    color: Color::srgba(0.84, 0.88, 0.90, 1.0),
                    falloff: FogFalloff::Exponential { density: 0.044 },
                    ..default()
                },
            ));
            // Mobile tile-based GPUs (PowerVR/Adreno/Mali) exhibit Vulkan MSAA4 resolve flicker
            // when mixing blended transparencies + UI; disabling MSAA eliminates it and boosts FPS!
            #[cfg(any(target_os = "android", target_os = "ios"))]
            cam.insert(Msaa::Off);
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let _ = &mut cam;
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
        rig.camera_roll_tilt = 0.0;
    }
}

/// Manage desktop cursor pointer lock cleanly across game states, focus loss, comms, and overlays.
#[allow(clippy::too_many_arguments)]
pub fn sync_cursor_lock(
    state: Res<State<GameState>>,
    log_panel: Res<LogPanelState>,
    comms: Res<CommsOverlayState>,
    touch: Res<TouchControls>,
    cam_state: Res<LucidCameraState>,
    mut session: ResMut<GameSession>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    ui_interactions: Query<&Interaction, With<Button>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Ok(mut window) = windows.get_single_mut() else {
        return;
    };
    let in_playable_3d = window.focused
        && matches!(*state.get(), GameState::Playing | GameState::Bedroom)
        && !log_panel.visible
        && !comms.open
        && !cfg!(any(target_os = "android", target_os = "ios"))
        && touch.active_fingers.is_empty()
        && !session.progress.sixth_flaw_found
        && !cam_state.waiting_for_clean_screenshot;

    if !in_playable_3d {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
        session.just_locked_cursor = false;
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
        session.just_locked_cursor = false;
        return;
    }

    let clicked_ui = ui_interactions
        .iter()
        .any(|i| matches!(i, Interaction::Pressed | Interaction::Hovered));

    if mouse_buttons.just_pressed(MouseButton::Left)
        && !clicked_ui
        && window.cursor_options.grab_mode == CursorGrabMode::None
    {
        // winit 0.30 does not support CursorGrabMode::Locked on Windows (returns NotSupported);
        // Confined + hidden works reliably with Win32 raw MouseMotion events.
        #[cfg(target_os = "windows")]
        {
            window.cursor_options.grab_mode = CursorGrabMode::Confined;
        }
        #[cfg(not(target_os = "windows"))]
        {
            window.cursor_options.grab_mode = CursorGrabMode::Locked;
        }
        window.cursor_options.visible = false;
        session.just_locked_cursor = true;
    }
}

/// True 3+ finger multi-touch handler (Minecraft Bedrock-inspired):
/// - Supports simultaneous Movement (single-finger Joystick w/ push-sprint OR 8-way slide D-Pad)
///   + Look Drag (spike-clamped) + Action buttons on independent finger IDs!
#[allow(clippy::too_many_arguments)]
pub fn read_mobile_touch_input(
    time: Res<Time>,
    state: Res<State<GameState>>,
    log_panel: Res<LogPanelState>,
    comms: Res<CommsOverlayState>,
    session: Res<GameSession>,
    ui_scale: Res<UiScale>,
    mut cam_state: ResMut<LucidCameraState>,
    mut touch_events: EventReader<TouchInput>,
    touch: ResMut<TouchControls>,
    windows: Query<&Window, With<PrimaryWindow>>,
    zones: Query<(
        &TouchZoneMarker,
        &GlobalTransform,
        &ComputedNode,
        &ViewVisibility,
    )>,
) {
    let touch = touch.into_inner();
    touch.look_delta = Vec2::ZERO;
    if touch.hud_touch_debounce > 0.0 {
        touch.hud_touch_debounce = (touch.hud_touch_debounce - time.delta_secs()).max(0.0);
    }
    touch.show_touch_hud = cfg!(any(target_os = "android", target_os = "ios"))
        || touch.hardware_touch_detected
        || session.config.touch.force_show_touch_hud;

    let (win_w, scale_factor, window_focused) = windows
        .get_single()
        .map(|w| (w.width(), w.scale_factor(), w.focused))
        .unwrap_or((1280.0, 1.0, true));

    if !window_focused
        || !matches!(*state.get(), GameState::Playing | GameState::Bedroom)
        || log_panel.visible
        || comms.open
        || session.progress.sixth_flaw_found
        || cam_state.waiting_for_clean_screenshot
    {
        touch.active_fingers.clear();
        touch.move_axis = Vec2::ZERO;
        touch.joystick_visual_offset = Vec2::ZERO;
        touch.joystick_auto_sprint = false;
        touch_events.clear();
        return;
    }

    let hit_zone = |logical_pos: Vec2| -> Option<TouchZoneKind> {
        let phys = logical_pos * scale_factor;
        for (marker, gtf, computed, vis) in &zones {
            if !vis.get() {
                continue;
            }
            let size = computed.size();
            if size.x <= 1.0 || size.y <= 1.0 {
                continue;
            }
            let rect = Rect::from_center_size(gtf.translation().xy(), size);
            if rect.contains(phys) {
                return Some(marker.0);
            }
        }
        None
    };

    let diag = std::f32::consts::FRAC_1_SQRT_2;
    let dpad_dir_for = |zone: TouchZoneKind| -> Option<(Vec2, bool)> {
        match zone {
            TouchZoneKind::DPadUp => Some((Vec2::new(0.0, -1.0), false)),
            TouchZoneKind::DPadDown => Some((Vec2::new(0.0, 1.0), false)),
            TouchZoneKind::DPadLeft => Some((Vec2::new(-1.0, 0.0), false)),
            TouchZoneKind::DPadRight => Some((Vec2::new(1.0, 0.0), false)),
            TouchZoneKind::DPadUpLeft => Some((Vec2::new(-diag, -diag), false)),
            TouchZoneKind::DPadUpRight => Some((Vec2::new(diag, -diag), false)),
            TouchZoneKind::DPadDownLeft => Some((Vec2::new(-diag, diag), false)),
            TouchZoneKind::DPadDownRight => Some((Vec2::new(diag, diag), false)),
            TouchZoneKind::DPadSprint => Some((Vec2::new(0.0, -1.0), true)),
            _ => None,
        }
    };

    let left_handed = session.config.touch.left_handed;
    let scheme = session.config.touch.scheme;
    let effective_ui_scale = ui_scale.0.max(0.32);

    for ev in touch_events.read() {
        touch.hardware_touch_detected = true;
        touch.show_touch_hud = true;
        match ev.phase {
            TouchPhase::Started => {
                let has_move_finger = touch
                    .active_fingers
                    .values()
                    .any(|r| matches!(r, TouchRole::Joystick { .. } | TouchRole::DPad { .. }));

                if let Some(zone) = hit_zone(ev.position) {
                    if let Some((dir, sprint)) = dpad_dir_for(zone) {
                        if !has_move_finger {
                            touch
                                .active_fingers
                                .insert(ev.id, TouchRole::DPad { dir, sprint });
                        } else {
                            touch.active_fingers.insert(ev.id, TouchRole::Action);
                        }
                    } else if zone == TouchZoneKind::JoystickPad {
                        if !has_move_finger {
                            touch.active_fingers.insert(
                                ev.id,
                                TouchRole::Joystick {
                                    origin: ev.position,
                                },
                            );
                        } else {
                            touch.active_fingers.insert(ev.id, TouchRole::Action);
                        }
                    } else {
                        match zone {
                            TouchZoneKind::BtnSprint => {
                                touch.sprint_toggled = !touch.sprint_toggled;
                            }
                            TouchZoneKind::BtnCamera => {
                                cam_state.raised = !cam_state.raised;
                            }
                            TouchZoneKind::BtnShutter => {
                                touch.pending_shutter_tap = true;
                            }
                            TouchZoneKind::BtnComms => {
                                touch.pending_comms_tap = true;
                                touch.hud_touch_debounce = 0.28;
                            }
                            TouchZoneKind::BtnMenu => {
                                touch.pending_menu_tap = true;
                                touch.hud_touch_debounce = 0.28;
                            }
                            TouchZoneKind::BtnLog => {
                                touch.pending_log_tap = true;
                                touch.hud_touch_debounce = 0.28;
                            }
                            _ => {}
                        }
                        touch.active_fingers.insert(ev.id, TouchRole::Action);
                    }
                } else {
                    let in_move_half = if left_handed {
                        ev.position.x > win_w * 0.58
                    } else {
                        ev.position.x < win_w * 0.42
                    };
                    if scheme == TouchControlScheme::Joystick && in_move_half && !has_move_finger {
                        touch.active_fingers.insert(
                            ev.id,
                            TouchRole::Joystick {
                                origin: ev.position,
                            },
                        );
                    } else {
                        touch
                            .active_fingers
                            .insert(ev.id, TouchRole::Look { last: ev.position });
                    }
                }
            }
            TouchPhase::Moved => {
                if let Some(role) = touch.active_fingers.get_mut(&ev.id) {
                    match role {
                        TouchRole::Joystick { origin } => {
                            let btn_scale = session.config.touch.button_scale.clamp(0.75, 1.35);
                            let radius = (64.0 * btn_scale * effective_ui_scale).max(24.0);
                            let delta = (ev.position - *origin) / radius;
                            let clamped = delta.clamp_length_max(1.0);
                            touch.move_axis = clamped;
                            touch.joystick_visual_offset = clamped * (36.0 * btn_scale);
                            // Bedrock-style push-forward auto-sprint!
                            touch.joystick_auto_sprint = clamped.y < -0.82;
                        }
                        TouchRole::DPad { dir, sprint } => {
                            // Bedrock-style finger slide seamlessly switches 8-way D-Pad direction!
                            if let Some(zone) = hit_zone(ev.position) {
                                if let Some((new_dir, new_sprint)) = dpad_dir_for(zone) {
                                    *dir = new_dir;
                                    *sprint = new_sprint;
                                }
                            }
                        }
                        TouchRole::Look { last } => {
                            let prev = *last;
                            let step = (ev.position - prev).clamp_length_max(120.0);
                            touch.look_delta += step;
                            *last = ev.position;
                        }
                        TouchRole::Action => {}
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Canceled => {
                if let Some(removed) = touch.active_fingers.remove(&ev.id) {
                    if matches!(removed, TouchRole::Joystick { .. }) {
                        touch.move_axis = Vec2::ZERO;
                        touch.joystick_visual_offset = Vec2::ZERO;
                        touch.joystick_auto_sprint = false;
                    }
                }
            }
        }
    }

    // Aggregate active D-Pad finger if present
    let mut dpad_axis = Vec2::ZERO;
    let mut dpad_sprint = false;
    let mut has_joystick = false;
    for role in touch.active_fingers.values() {
        match *role {
            TouchRole::DPad { dir, sprint } => {
                dpad_axis += dir;
                dpad_sprint |= sprint;
            }
            TouchRole::Joystick { .. } => {
                has_joystick = true;
            }
            _ => {}
        }
    }
    if !has_joystick {
        touch.move_axis = dpad_axis.clamp_length_max(1.0);
        touch.joystick_auto_sprint = dpad_sprint;
    }
}

fn overlaps_any_wall(x: f32, z: f32, radius: f32, colliders: &Query<&WallCollider>) -> bool {
    colliders.iter().any(|wall| {
        x + radius > wall.min.x
            && x - radius < wall.max.x
            && z + radius > wall.min.y
            && z - radius < wall.max.y
    })
}

/// First-person locomotion, 2-pass wall collision + depenetration, realistic human stamina,
/// Non-Euclidean spatial loops, smooth Escher tilt, dream streaming, and Void Breach awakening.
#[allow(clippy::too_many_arguments)]
pub fn update_player_and_dream(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse_motion: EventReader<MouseMotion>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (touch, cam_state, log_panel, comms): (
        Res<TouchControls>,
        Res<LucidCameraState>,
        Res<LogPanelState>,
        Res<CommsOverlayState>,
    ),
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
    if session.narrative.broadcast_timer > 0.0 {
        session.narrative.broadcast_timer = (session.narrative.broadcast_timer - dt).max(0.0);
    }
    if session.narrative.stamina_taunt_cooldown > 0.0 {
        session.narrative.stamina_taunt_cooldown =
            (session.narrative.stamina_taunt_cooldown - dt).max(0.0);
    }
    if session.spatial_loop_cooldown > 0.0 {
        session.spatial_loop_cooldown = (session.spatial_loop_cooldown - dt).max(0.0);
    }
    if session.void_frontier_notice_cooldown > 0.0 {
        session.void_frontier_notice_cooldown =
            (session.void_frontier_notice_cooldown - dt).max(0.0);
    }

    if matches!(current_state, GameState::Title | GameState::Settings) {
        mouse_motion.clear();
        let t = time.elapsed_secs();
        if let Ok((_, mut rig_tf)) = rig_q.get_single_mut() {
            rig_tf.translation = Vec3::new((t * 0.25).sin() * 1.4, 1.68, 2.2);
            rig_tf.rotation = Quat::from_rotation_y((t * 0.18).sin() * 0.35);
        }
        if let Ok((mut cam_tf, mut proj, _)) = cam_q.get_single_mut() {
            cam_tf.rotation = Quat::IDENTITY;
            if let Projection::Perspective(ref mut persp) = *proj {
                persp.fov = 72.0_f32.to_radians();
            }
        }
        return;
    }

    if current_state == GameState::Awakening {
        mouse_motion.clear();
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
                density: 0.044 + whiteout * 0.14,
            };
        }
        return;
    }

    if !matches!(current_state, GameState::Playing | GameState::Bedroom)
        || log_panel.visible
        || comms.open
        || session.progress.sixth_flaw_found
        || cam_state.waiting_for_clean_screenshot
    {
        mouse_motion.clear();
        return;
    }

    let Ok((mut rig, mut rig_tf)) = rig_q.get_single_mut() else {
        return;
    };

    // 1) Look rotation (desktop locked mouse + multi-touch look finger, spike-clamped!)
    let locked = windows
        .get_single()
        .map(|w| w.cursor_options.grab_mode != CursorGrabMode::None)
        .unwrap_or(false);
    let sens = session.config.mouse_sensitivity;
    let mut yaw_delta = 0.0_f32;
    let mut pitch_delta = 0.0_f32;

    if locked {
        if session.just_locked_cursor {
            // Discard the initial OS warp jump right after locking the pointer!
            session.just_locked_cursor = false;
            mouse_motion.clear();
        } else {
            for ev in mouse_motion.read() {
                yaw_delta -= ev.delta.x * sens;
                pitch_delta -= ev.delta.y * sens;
            }
        }
    } else {
        mouse_motion.clear();
    }

    if touch.look_delta.length_squared() > 0.0 {
        let ts = session.config.touch.look_sensitivity;
        yaw_delta -= touch.look_delta.x * ts;
        pitch_delta -= touch.look_delta.y * ts;
    }

    rig.yaw += yaw_delta.clamp(-MAX_ROT_DELTA_PER_FRAME, MAX_ROT_DELTA_PER_FRAME);
    rig.pitch = (rig.pitch + pitch_delta.clamp(-MAX_ROT_DELTA_PER_FRAME, MAX_ROT_DELTA_PER_FRAME))
        .clamp(-FRAC_PI_2 + 0.12, FRAC_PI_2 - 0.12);

    // 2) Movement intent (WASD + analog multi-touch joystick / 8-way D-Pad)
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

    let wish_mag = wish.length().min(1.0);
    let is_moving = wish_mag > 0.12;
    let wants_sprint = is_moving
        && !cam_state.raised
        && (keys.pressed(KeyCode::ShiftLeft)
            || keys.pressed(KeyCode::ShiftRight)
            || touch.sprint_toggled
            || touch.joystick_auto_sprint);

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
    let lang = session.config.language;
    let zh = lang == Language::Chinese;
    let actual_effort = session.stamina.tick(dt, requested_effort, diff, assim);
    if !was_exhausted && session.stamina.exhausted {
        let line = offline_stamina_taunt(session.stamina.heart_rate_bpm, true, lang);
        if session.narrative.stamina_taunt_cooldown <= 0.0 {
            session.narrative.push_broadcast(line, 6.5);
            session.narrative.stamina_taunt_cooldown = 18.0;
            sfx.play_intercom_throttled(&mut commands);
        }
        toast.show(
            if zh {
                "体力力竭 —— 原地站立可最快恢复呼吸"
            } else {
                "EXHAUSTED — Stand still to recover breath fastest"
            },
            Color::srgb(1.0, 0.45, 0.35),
            2.6,
        );
    }

    if session.stamina.exhausted || session.stamina.heart_rate_bpm > 138.0 {
        sfx.heartbeat_timer -= dt;
        if sfx.heartbeat_timer <= 0.0 {
            let interval = (60.0 / session.stamina.heart_rate_bpm.clamp(90.0, 185.0)).max(0.34);
            sfx.heartbeat_timer = interval;
            play_sfx(&mut commands, sfx.heartbeat.clone());
        }
    }

    // 4) Locomotion & 2-pass X->Z slide-friendly wall collision + depenetration safety!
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
        let dir = (forward * wish.y + right * wish.x).normalize_or_zero() * wish_mag;
        delta_xz = Vec2::new(dir.x, dir.z) * move_speed * dt;
        rig.bob_phase += dt * (7.5 * speed_mult * wish_mag);
    }

    let radius = 0.36;
    let mut cur_x = rig_tf.translation.x;
    let mut cur_z = rig_tf.translation.z;

    // Gentle minimal depenetration if a newly solidified wall materialized overlapping the player
    for wall in &colliders {
        if cur_x + radius > wall.min.x
            && cur_x - radius < wall.max.x
            && cur_z + radius > wall.min.y
            && cur_z - radius < wall.max.y
        {
            let push_left = (cur_x + radius) - wall.min.x;
            let push_right = wall.max.x - (cur_x - radius);
            let push_up = (cur_z + radius) - wall.min.y;
            let push_down = wall.max.y - (cur_z - radius);
            let min_push = push_left.min(push_right).min(push_up).min(push_down);
            if min_push == push_left {
                cur_x -= push_left + 0.01;
            } else if min_push == push_right {
                cur_x += push_right + 0.01;
            } else if min_push == push_up {
                cur_z -= push_up + 0.01;
            } else {
                cur_z += push_down + 0.01;
            }
        }
    }

    // Pass 1: resolve X across ALL walls
    let mut next_x = cur_x + delta_xz.x;
    if overlaps_any_wall(next_x, cur_z, radius, &colliders) {
        next_x = cur_x;
    }
    // Pass 2: resolve Z across ALL walls using finalized next_x
    let mut next_z = cur_z + delta_xz.y;
    if overlaps_any_wall(next_x, next_z, radius, &colliders) {
        next_z = cur_z;
    }

    if current_state == GameState::Bedroom {
        next_x = next_x.clamp(-3.4, 3.4);
        next_z = next_z.clamp(-3.4, 3.4);
    }

    rig_tf.translation.x = next_x;
    rig_tf.translation.z = next_z;
    rig_tf.translation.y = 1.68
        + if is_moving {
            rig.bob_phase.sin() * 0.045 * wish_mag
        } else {
            0.0
        };
    rig_tf.rotation = Quat::from_rotation_y(rig.yaw);

    // 5) Non-Euclidean Spatial Loop Trap (collision-checked seamless hallway folding!)
    if current_state == GameState::Playing && session.spatial_loop_cooldown <= 0.0 {
        let cur_chunk = ChunkCoord::from_world(rig_tf.translation.x, rig_tf.translation.z);
        let is_loop = session
            .director
            .chunks
            .get(&cur_chunk)
            .and_then(|c| c.blueprint.as_ref())
            .is_some_and(|b| b.non_euclidean == NonEuclideanEffect::LoopCorridor);
        if is_loop {
            let [cx, cz] = cur_chunk.world_center();
            let fwd_z = -rig.yaw.cos();
            if rig_tf.translation.z < cz - 2.6 && fwd_z < -0.5 {
                let candidates = [
                    (rig_tf.translation.x, rig_tf.translation.z + 5.0),
                    (rig_tf.translation.x, rig_tf.translation.z + 3.6),
                    (cx, cz + 2.4),
                ];
                if let Some((tx, tz)) = candidates.into_iter().find(|&(cand_x, cand_z)| {
                    !overlaps_any_wall(cand_x, cand_z, radius, &colliders)
                }) {
                    rig_tf.translation.x = tx;
                    rig_tf.translation.z = tz;
                    session.spatial_loop_cooldown = 4.0;
                    play_sfx(&mut commands, sfx.spatial_fold.clone());
                    let line = offline_non_euclidean_taunt(lang);
                    session.narrative.push_broadcast(line, 5.5);
                    log_event(
                        LogLevel::Info,
                        "non_euclidean",
                        format!(
                            "spatial loop folded player inside ({}, {})",
                            cur_chunk.x, cur_chunk.z
                        ),
                    );
                }
            }
        }
    }

    // 6) Camera pitch + smooth Escher horizon roll + breathing sway + FOV & fog
    let current_ne = if current_state == GameState::Playing {
        let cur_chunk = ChunkCoord::from_world(rig_tf.translation.x, rig_tf.translation.z);
        session
            .director
            .chunks
            .get(&cur_chunk)
            .and_then(|c| c.blueprint.as_ref())
            .map(|b| b.non_euclidean)
            .unwrap_or(NonEuclideanEffect::None)
    } else {
        NonEuclideanEffect::None
    };

    let target_escher_roll = if current_ne == NonEuclideanEffect::EscherTilt {
        6.0_f32.to_radians()
    } else {
        0.0
    };
    rig.camera_roll_tilt += (target_escher_roll - rig.camera_roll_tilt) * (dt * 3.5).min(1.0);

    let sway_amp = session.stamina.camera_sway_amplitude();
    let breath = session.stamina.breath_phase;
    let sway_pitch = breath.sin() * sway_amp;
    let sway_roll = (breath * 0.5).cos() * sway_amp * 0.75;

    if session.progress.backlash_timer > 0.0 {
        session.progress.backlash_timer = (session.progress.backlash_timer - dt).max(0.0);
    }
    let backlash_pulse = (session.progress.backlash_timer / 2.6).clamp(0.0, 1.0);
    let backlash_roll = (time.elapsed_secs() * 14.0).sin() * 0.045 * backlash_pulse;

    let breathing_fov_pulse = if current_ne == NonEuclideanEffect::BreathingStretch {
        (time.elapsed_secs() * 0.95).sin() * 2.8
    } else {
        0.0
    };

    if let Ok((mut cam_tf, mut proj, mut fog)) = cam_q.get_single_mut() {
        cam_tf.rotation = Quat::from_rotation_x(rig.pitch + sway_pitch)
            * Quat::from_rotation_z(sway_roll + backlash_roll + rig.camera_roll_tilt);

        let target_fov = if cam_state.raised {
            52.0_f32
        } else if actual_effort == MovementEffort::Sprinting {
            78.0_f32
        } else {
            72.0_f32
        } + backlash_pulse * 8.0
            + breathing_fov_pulse;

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
                .unwrap_or(0.044);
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

    // 7) DreamDirector streaming, behind-the-back Non-Euclidean rewrites, and Void Breach!
    if current_state == GameState::Playing {
        session.progress.elapsed_secs += dt;
        session.director.act = session.narrative.act;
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
                session.run_id,
                session.config.clone(),
                coord,
                neighbors,
                session.seed,
                session.config.difficulty,
                session.narrative.act,
                session.narrative.subject_number,
                session.archive.clone(),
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

        if tick_out.in_pending_frontier
            && !tick_out.void_breach_triggered
            && session.void_frontier_notice_cooldown <= 0.0
        {
            session.void_frontier_notice_cooldown = 3.5;
            toast.show(
                if zh {
                    "前方梦境区块仍在编织……持续冲刺可触发越界强醒，或举起相机抓拍穿帮！"
                } else {
                    "Frontier still weaving... sprint through to breach, or raise camera to capture!"
                },
                Color::srgb(0.55, 0.94, 1.0),
                2.8,
            );
        }

        if tick_out.void_breach_triggered {
            session.progress.ending = Some(EndingKind::VoidBreach);
            session.awakening_timer = 0.0;
            let panic_line = offline_void_breach_line(session.narrative.subject_number, lang);
            session.narrative.push_broadcast(panic_line, 12.0);
            play_sfx(&mut commands, sfx.awaken.clone());
            next_state.set(GameState::Awakening);
        }
    }
}

/// Gaze-locked Non-Euclidean "Weeping" props: silently creep closer ONLY inside the player's
/// current room while strictly outside the player's FOV!
pub fn update_weeping_props(
    time: Res<Time>,
    state: Res<State<GameState>>,
    rig_q: Query<(&PlayerRig, &Transform), Without<WeepingProp>>,
    mut weeping_q: Query<(&mut WeepingProp, &mut Transform, &GlobalTransform)>,
) {
    if *state.get() != GameState::Playing {
        return;
    }
    let Ok((rig, rig_tf)) = rig_q.get_single() else {
        return;
    };
    let dt = time.delta_secs();
    let player_xz = Vec2::new(rig_tf.translation.x, rig_tf.translation.z);
    let player_chunk = ChunkCoord::from_world(player_xz.x, player_xz.y);
    let fwd = Vec2::new(-rig.yaw.sin(), -rig.yaw.cos());

    for (mut weep, mut local_tf, gtf) in &mut weeping_q {
        weep.cooldown -= dt;
        if weep.cooldown > 0.0 {
            continue;
        }
        let world_pos = gtf.translation();
        if ChunkCoord::from_world(world_pos.x, world_pos.z) != player_chunk {
            continue;
        }
        let to_prop = Vec2::new(world_pos.x, world_pos.z) - player_xz;
        let dist = to_prop.length();
        if dist < 2.1 || dist > 11.5 {
            continue;
        }
        let dot = to_prop.normalize_or_zero().dot(fwd);
        // Strictly behind the player's camera view -> silently slide closer OR distort scale!
        if dot < -0.22 {
            weep.cooldown = 0.95;
            if weep.scale_warp {
                let next_scale = if local_tf.scale.x < 1.55 { 1.85 } else { 0.52 };
                local_tf.scale = Vec3::splat(next_scale);
            } else {
                let step = (-to_prop.normalize_or_zero()) * 0.72;
                local_tf.translation.x = (local_tf.translation.x + step.x).clamp(-4.4, 4.4);
                local_tf.translation.z = (local_tf.translation.z + step.y).clamp(-4.4, 4.4);
                let look_yaw = (-to_prop.x).atan2(-to_prop.y);
                local_tf.rotation = Quat::from_rotation_y(look_yaw);
            }
        }
    }
}
