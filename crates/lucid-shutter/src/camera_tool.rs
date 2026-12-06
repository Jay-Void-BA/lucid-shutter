use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use dream_core::blueprint::{AnomalyKind, NonEuclideanEffect, PropKind};
use dream_core::director::ChunkLifecycle;
use dream_core::flaw::{
    evaluate_capture_hybrid, CaptureTargetSnapshot, FlawCategory, FlawEvidence, JudgeOutcome,
};
use dream_core::logging::{log_event, LogLevel};
use dream_core::narrative::{offline_backlash_reaction, Language};

use crate::app_state::{
    CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls,
};
use crate::audio::{play_sfx, ProceduralSfx};
use crate::player::MainCamera;
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::{InspectableTarget, WallCollider};

/// Marker for the 3D handheld camera viewmodel attached to `MainCamera`.
#[derive(Component)]
pub struct HandheldCameraModel;

pub fn attach_handheld_camera(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cam_q: Query<Entity, Added<MainCamera>>,
) {
    let Ok(cam_entity) = cam_q.get_single() else {
        return;
    };

    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.15, 0.18),
        perceptual_roughness: 0.45,
        metallic: 0.3,
        ..default()
    });
    let lens_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.65, 0.70, 0.76),
        metallic: 0.85,
        perceptual_roughness: 0.2,
        ..default()
    });
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.24, 0.34),
        emissive: LinearRgba::new(0.05, 0.22, 0.32, 1.0),
        perceptual_roughness: 0.08,
        ..default()
    });
    let led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.22, 0.22),
        emissive: LinearRgba::new(1.8, 0.2, 0.2, 1.0),
        ..default()
    });

    // Compact viewmodel positioned safely inside the player's 0.36m wall-collision radius!
    commands.entity(cam_entity).with_children(|parent| {
        parent
            .spawn((
                HandheldCameraModel,
                Transform::from_xyz(0.19, -0.15, -0.28).with_scale(Vec3::splat(0.58)),
                Visibility::Hidden,
            ))
            .with_children(|cam| {
                cam.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.24, 0.14, 0.11))),
                    MeshMaterial3d(body_mat.clone()),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.10, 0.05, 0.08))),
                    MeshMaterial3d(body_mat),
                    Transform::from_xyz(0.0, 0.095, 0.0),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.055, 0.08))),
                    MeshMaterial3d(lens_mat),
                    Transform::from_xyz(0.0, 0.0, -0.095)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.044, 0.015))),
                    MeshMaterial3d(glass_mat),
                    Transform::from_xyz(0.0, 0.0, -0.142)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.011))),
                    MeshMaterial3d(led_mat),
                    Transform::from_xyz(0.09, 0.045, 0.062),
                ));
            });
    });
}

pub(crate) fn prop_kind_localized(kind: PropKind, lang: Language) -> &'static str {
    match (kind, lang) {
        (PropKind::Pillar, Language::Chinese) => "立柱",
        (PropKind::Chair, Language::Chinese) => "座椅",
        (PropKind::Desk, Language::Chinese) => "办公桌",
        (PropKind::PoolLadder, Language::Chinese) => "泳池扶梯",
        (PropKind::Staircase, Language::Chinese) => "楼梯",
        (PropKind::WallClock, Language::Chinese) => "挂钟",
        (PropKind::Plaque, Language::Chinese) => "墙面铭牌",
        (PropKind::DoorFrame, Language::Chinese) => "门框",
        (PropKind::CeilingLight, Language::Chinese) => "吸顶荧光灯",
        (PropKind::PlantPot, Language::Chinese) => "盆栽",
        (PropKind::ExitSign, Language::Chinese) => "安全出口灯",
        (PropKind::Terminal, Language::Chinese) => "SOMNA 诊断终端",
        (PropKind::Graffiti, Language::Chinese) => "受试者涂鸦",
        (PropKind::ServerRack, Language::Chinese) => "机柜",
        (_, Language::English) => kind.label(),
    }
}

/// Update handheld camera raising, breathing sway, wall-occluded OBB scanning, clean screenshot
/// capture sequencing, and desktop/multi-touch shutter firing.
#[allow(clippy::too_many_arguments)]
pub fn update_lucid_camera(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (log_panel, comms): (Res<LogPanelState>, Res<CommsOverlayState>),
    (mut touch, mut cam_state, mut session, mut toast): (
        ResMut<TouchControls>,
        ResMut<LucidCameraState>,
        ResMut<GameSession>,
        ResMut<ToastNotice>,
    ),
    sfx: Res<ProceduralSfx>,
    cam_q: Query<&GlobalTransform, With<MainCamera>>,
    mut model_q: Query<(&mut Transform, &mut Visibility), With<HandheldCameraModel>>,
    targets_q: Query<(&GlobalTransform, &InspectableTarget)>,
    walls_q: Query<&WallCollider>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    if cam_state.flash_timer > 0.0 {
        cam_state.flash_timer = (cam_state.flash_timer - dt).max(0.0);
    }

    // Complete clean screenshot capture (before flash & before Judging modal) with safe fallback timeout!
    if cam_state.waiting_for_clean_screenshot {
        if *state.get() != GameState::Playing {
            cam_state.waiting_for_clean_screenshot = false;
            cam_state.pending_capture = None;
            return;
        }
        cam_state.screenshot_wait_timer -= dt;
        if cam_state.screenshot_wait_timer <= 0.0 {
            cam_state.waiting_for_clean_screenshot = false;
            cam_state.flash_timer = 0.25;
            play_sfx(&mut commands, sfx.shutter.clone());
            next_state.set(GameState::Judging);
        }
        return;
    }

    let playable = matches!(*state.get(), GameState::Playing | GameState::Bedroom);
    if let Ok((mut model_tf, mut vis)) = model_q.get_single_mut() {
        *vis = if playable && !session.progress.sixth_flaw_found {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if playable {
            let target_blend = if cam_state.raised { 1.0 } else { 0.0 };
            cam_state.aim_blend += (target_blend - cam_state.aim_blend) * (dt * 10.0).min(1.0);
            let hip = Vec3::new(0.19, -0.15, -0.28);
            let raised = Vec3::new(0.0, -0.13, -0.20);
            let sway = session.stamina.camera_sway_amplitude() * 0.9;
            let phase = session.stamina.breath_phase;
            let offset = Vec3::new(phase.cos() * sway * 0.35, phase.sin() * sway * 0.5, 0.0);
            model_tf.translation = hip.lerp(raised, cam_state.aim_blend) + offset;
        }
    }

    if !playable || log_panel.visible || comms.open || session.progress.sixth_flaw_found {
        touch.pending_shutter_tap = false;
        return;
    }

    if keys.just_pressed(KeyCode::KeyQ) || mouse.just_pressed(MouseButton::Right) {
        cam_state.raised = !cam_state.raised;
    }

    let Ok(cam_gtf) = cam_q.get_single() else {
        return;
    };
    let ray_origin = cam_gtf.translation();
    let ray_dir = cam_gtf.forward().as_vec3();

    let lang = session.config.language;
    let zh = lang == Language::Chinese;
    let hit = raycast_inspectable(ray_origin, ray_dir, 16.0, &targets_q, &walls_q);
    if let Some(target) = &hit {
        let kind_label = target
            .prop_kind
            .map(|k| prop_kind_localized(k, lang))
            .unwrap_or(if zh {
                "梦境未编织边界"
            } else {
                "Dream Frontier Seam"
            });
        cam_state.scanned_label = if target.is_bedroom_sixth_flaw {
            if zh {
                format!("检视对象：{kind_label}")
            } else {
                format!("OBJECT: {kind_label}")
            }
        } else if let Some(chunk) = session.director.chunks.get(&target.chunk) {
            match chunk.lifecycle {
                ChunkLifecycle::Pending => {
                    if zh {
                        "警告：未编织 AI 虚空接缝".to_string()
                    } else {
                        "WARNING: UNWOVEN AI VOID SEAM".to_string()
                    }
                }
                ChunkLifecycle::Weaving { progress } => {
                    if zh {
                        format!("正在生成地形 ({:.0}%)", progress * 100.0)
                    } else {
                        format!("GENERATING TERRAIN ({:.0}%)", progress * 100.0)
                    }
                }
                ChunkLifecycle::Settled => {
                    if zh {
                        format!("目标：{kind_label}")
                    } else {
                        format!("TARGET: {kind_label}")
                    }
                }
            }
        } else if zh {
            format!("目标：{kind_label}")
        } else {
            format!("TARGET: {kind_label}")
        };
        cam_state.scanned_sign_text = target.sign_text.clone();
    } else {
        cam_state.scanned_label = if zh {
            "扫描中...".to_string()
        } else {
            "SCANNING...".to_string()
        };
        cam_state.scanned_sign_text = None;
    }

    // Consume multi-touch SHUTTER tap cleanly
    let touch_shutter = touch.pending_shutter_tap;
    touch.pending_shutter_tap = false;

    // Desktop shutter ONLY fires when cursor is ALREADY locked (prevents first-click misfire!)
    // or when pressing Space while camera is raised.
    let cursor_locked = windows
        .get_single()
        .map(|w| w.cursor_options.grab_mode != CursorGrabMode::None)
        .unwrap_or(false);
    let desktop_shutter = cam_state.raised
        && ((cursor_locked && mouse.just_pressed(MouseButton::Left))
            || keys.just_pressed(KeyCode::Space));

    if touch_shutter && !cam_state.raised {
        cam_state.raised = true;
    } else if desktop_shutter || touch_shutter {
        fire_lucid_shutter(
            &mut commands,
            *state.get(),
            &mut next_state,
            &mut cam_state,
            &mut session,
            &mut toast,
            &sfx,
            hit,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fire_lucid_shutter(
    commands: &mut Commands,
    current_state: GameState,
    next_state: &mut NextState<GameState>,
    cam_state: &mut LucidCameraState,
    session: &mut GameSession,
    toast: &mut ToastNotice,
    sfx: &ProceduralSfx,
    hit: Option<InspectableTarget>,
) {
    let zh = session.config.language == Language::Chinese;

    if current_state == GameState::Bedroom {
        cam_state.flash_timer = 0.25;
        play_sfx(commands, sfx.shutter.clone());
        if hit.as_ref().is_some_and(|t| t.is_bedroom_sixth_flaw) {
            session.progress.sixth_flaw_found = true;
            cam_state.raised = false;
            play_sfx(commands, sfx.confirm.clone());
            play_sfx(commands, sfx.intercom.clone());
            log_event(
                LogLevel::Info,
                "bedroom",
                "player captured the hidden 6th flaw in the morning bedroom!",
            );
        } else {
            toast.show(
                if zh {
                    "表面一切安详……再仔细看看挂历日期、挂钟方向或清晨光斑的角度。"
                } else {
                    "Everything looks calm... inspect the calendar, clock, or sunlight angle."
                },
                Color::srgb(0.88, 0.88, 0.92),
                3.0,
            );
        }
        return;
    }

    let chunk_coord = hit
        .as_ref()
        .map(|t| t.chunk)
        .unwrap_or(session.current_chunk);
    let managed = session.director.chunks.get(&chunk_coord);
    let chunk_state = managed
        .map(|c| c.lifecycle)
        .unwrap_or(ChunkLifecycle::Pending);
    let chunk_was_mutated = managed.map(|c| c.mutated_count > 0).unwrap_or(false);
    let chunk_has_non_euclidean = managed
        .and_then(|c| c.blueprint.as_ref())
        .is_some_and(|b| b.non_euclidean != NonEuclideanEffect::None);
    let ambient_note = managed
        .and_then(|c| c.blueprint.as_ref())
        .map(|b| b.ambient_note.clone())
        .unwrap_or_else(|| session.current_ambient.clone());

    let default_tag = if matches!(
        chunk_state,
        ChunkLifecycle::Pending | ChunkLifecycle::Weaving { .. }
    ) {
        FlawCategory::WeavingGlitch
    } else if let Some(ref t) = hit {
        match t.anomaly {
            AnomalyKind::WeavingGlitch => FlawCategory::WeavingGlitch,
            AnomalyKind::SemanticPlaque => FlawCategory::SemanticViolation,
            a if a.is_non_euclidean() => FlawCategory::NonEuclideanMutation,
            a if a.is_physical_anomaly() => FlawCategory::PhysicalAnomaly,
            _ if chunk_was_mutated || chunk_has_non_euclidean => FlawCategory::NonEuclideanMutation,
            _ => FlawCategory::PhysicalAnomaly,
        }
    } else {
        FlawCategory::PhysicalAnomaly
    };

    let snapshot = CaptureTargetSnapshot {
        chunk: chunk_coord,
        chunk_state,
        prop_id: hit.as_ref().and_then(|t| t.prop_id.clone()),
        prop_kind: hit.as_ref().and_then(|t| t.prop_kind),
        prop_anomaly: hit.as_ref().map(|t| t.anomaly).unwrap_or(AnomalyKind::None),
        prop_text: hit.as_ref().and_then(|t| t.sign_text.clone()),
        flaw_hint: hit.as_ref().and_then(|t| t.flaw_hint.clone()),
        chunk_was_mutated,
        chunk_has_non_euclidean,
        chunk_ambient_note: ambient_note,
        player_tag: default_tag,
        player_reason: String::new(),
        screenshot_png_base64: None,
    };

    cam_state.selected_tag = default_tag;
    cam_state.reason_input.clear();
    cam_state.pending_capture = Some(snapshot);
    cam_state.awaiting_ai_judge = false;
    cam_state.capture_nonce = cam_state.capture_nonce.wrapping_add(1);
    cam_state.judge_nonce = cam_state.judge_nonce.wrapping_add(1);

    // When Vision AI is active, capture a completely clean frame BEFORE firing the white flash
    // overlay or opening the dark Judging dialog, then encode PNG on a background thread!
    if session.config.is_external_ai_ready() && session.config.vision_enabled {
        cam_state.waiting_for_clean_screenshot = true;
        cam_state.screenshot_wait_timer = 0.65;
        commands
            .spawn(Screenshot::primary_window())
            .observe(on_screenshot_captured);
    } else {
        cam_state.waiting_for_clean_screenshot = false;
        cam_state.flash_timer = 0.25;
        play_sfx(commands, sfx.shutter.clone());
        next_state.set(GameState::Judging);
    }
}

fn on_screenshot_captured(
    trigger: Trigger<ScreenshotCaptured>,
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
    bridge: Res<RuntimeBridge>,
) {
    let img = trigger.event().0.clone();
    bridge.spawn_screenshot_encode(session.run_id, cam_state.capture_nonce, img);
    log_event(
        LogLevel::Debug,
        "camera",
        "dispatched clean 3D frame to background PNG encoder",
    );
}

#[allow(clippy::too_many_arguments)]
pub fn submit_pending_capture(
    commands: &mut Commands,
    next_state: &mut NextState<GameState>,
    cam_state: &mut LucidCameraState,
    session: &mut GameSession,
    toast: &mut ToastNotice,
    sfx: &ProceduralSfx,
    bridge: &RuntimeBridge,
    player_pose: Option<([f32; 2], [f32; 2])>,
) {
    let Some(mut snapshot) = cam_state.pending_capture.clone() else {
        next_state.set(GameState::Playing);
        return;
    };
    snapshot.player_tag = cam_state.selected_tag;
    snapshot.player_reason = cam_state.reason_input.clone();

    let outcome = evaluate_capture_hybrid(
        &snapshot,
        &session.progress.captured_keys,
        session.config.is_external_ai_ready(),
        session.config.difficulty,
        session.progress.elapsed_secs,
        session.progress.flaw_count() + 1,
        session.config.language,
    );

    match outcome {
        JudgeOutcome::InstantAccepted(evidence) => {
            apply_accepted_flaw(
                commands, next_state, cam_state, session, toast, sfx, bridge, evidence,
            );
        }
        JudgeOutcome::InstantRejected {
            assimilation_added,
            dream_comment,
        } => {
            apply_rejected_flaw(
                commands,
                next_state,
                cam_state,
                session,
                toast,
                sfx,
                assimilation_added,
                dream_comment,
                player_pose,
            );
        }
        JudgeOutcome::NeedsAiJudge(snap) => {
            cam_state.awaiting_ai_judge = true;
            cam_state.judge_nonce = cam_state.judge_nonce.wrapping_add(1);
            bridge.spawn_ai_judge(
                session.run_id,
                cam_state.judge_nonce,
                session.config.clone(),
                snap,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_accepted_flaw(
    commands: &mut Commands,
    next_state: &mut NextState<GameState>,
    cam_state: &mut LucidCameraState,
    session: &mut GameSession,
    toast: &mut ToastNotice,
    sfx: &ProceduralSfx,
    bridge: &RuntimeBridge,
    evidence: FlawEvidence,
) {
    let zh = session.config.language == Language::Chinese;
    session.active_field = None;
    session.show_virtual_kb = false;
    session.virtual_kb_shift = false;
    if session.progress.captured_keys.contains(&evidence.dedup_key) {
        cam_state.pending_capture = None;
        cam_state.awaiting_ai_judge = false;
        toast.show(
            if zh {
                "该处破绽已归档，请寻找其他异常点。"
            } else {
                "This flaw is already archived. Search for a new anomaly."
            },
            Color::srgb(0.95, 0.78, 0.36),
            3.0,
        );
        next_state.set(GameState::Playing);
        return;
    }

    let title = evidence.title.clone();
    let cat = evidence.category;
    let comment = evidence.dream_comment.clone();

    // Boost A.R.I.A. instability BEFORE resolving the 5th-flaw ending!
    session.narrative.add_instability(cat.instability_gain());
    let next_count = session.progress.flaw_count() + 1;
    session.narrative.set_act(next_count);
    session.director.act = session.narrative.act;

    let five_flaw_ending = session.narrative.resolve_five_flaw_ending();
    if !session.progress.record_accepted(evidence, five_flaw_ending) {
        cam_state.pending_capture = None;
        cam_state.awaiting_ai_judge = false;
        next_state.set(GameState::Playing);
        return;
    }
    cam_state.pending_capture = None;
    cam_state.awaiting_ai_judge = false;

    let count = session.progress.flaw_count();
    log_event(
        LogLevel::Info,
        "flaw",
        format!(
            "confirmed flaw {count}/5: {title} (instability={:.0}%)",
            session.narrative.instability
        ),
    );

    // Ask A.R.I.A. to broadcast a dynamic in-character reaction for this flaw & Act!
    bridge.spawn_overseer_flaw_reaction(
        session.run_id,
        session.config.clone(),
        session.narrative.subject_number,
        session.narrative.act,
        session.narrative.instability,
        cat,
        title.clone(),
    );

    if session.progress.ending.is_some() {
        session.awakening_timer = 0.0;
        play_sfx(commands, sfx.awaken.clone());
        next_state.set(GameState::Awakening);
    } else {
        play_sfx(commands, sfx.confirm.clone());
        toast.show(
            if zh {
                format!("已确认破绽 ({count}/5)：{title} —— {comment}")
            } else {
                format!("FLAW CONFIRMED ({count}/5): {title} — {comment}")
            },
            Color::srgb(0.45, 0.96, 0.72),
            4.2,
        );
        next_state.set(GameState::Playing);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_rejected_flaw(
    commands: &mut Commands,
    next_state: &mut NextState<GameState>,
    cam_state: &mut LucidCameraState,
    session: &mut GameSession,
    toast: &mut ToastNotice,
    sfx: &ProceduralSfx,
    assimilation_added: f32,
    dream_comment: String,
    player_pose: Option<([f32; 2], [f32; 2])>,
) {
    let zh = session.config.language == Language::Chinese;
    session.active_field = None;
    session.show_virtual_kb = false;
    session.virtual_kb_shift = false;
    cam_state.pending_capture = None;
    cam_state.awaiting_ai_judge = false;
    play_sfx(commands, sfx.backlash.clone());

    let consumed = session.progress.apply_backlash(assimilation_added);
    if let Some((pos, fwd)) = player_pose {
        let _ = session.director.force_backlash_mutation(pos, fwd);
    }

    let aria_line =
        offline_backlash_reaction(session.progress.assimilation, session.config.language);
    session.narrative.push_broadcast(aria_line, 6.5);
    play_sfx(commands, sfx.intercom.clone());

    if consumed {
        // Trigger Deep Assimilation Ending #4 (archiving #042 into #043's corridors)!
        session.awakening_timer = 0.0;
        log_event(
            LogLevel::Warn,
            "dream",
            format!(
                "Subject #{:03} reached 100% assimilation -> Deep Assimilation ending",
                session.narrative.subject_number
            ),
        );
        next_state.set(GameState::Awakening);
    } else {
        toast.show(
            if zh {
                format!("误判反噬 (+{assimilation_added:.0}% 同化)：{dream_comment}")
            } else {
                format!("FALSE CAPTURE (+{assimilation_added:.0}% Assimilation): {dream_comment}")
            },
            Color::srgb(1.0, 0.40, 0.42),
            4.2,
        );
        next_state.set(GameState::Playing);
    }
}

/// Wall-occluded, rotation-accurate local-space OBB raycast prioritizing props over room zones.
pub fn raycast_inspectable(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    targets: &Query<(&GlobalTransform, &InspectableTarget)>,
    walls: &Query<&WallCollider>,
) -> Option<InspectableTarget> {
    let mut wall_t = max_dist;
    for wall in walls.iter() {
        let min = Vec3::new(wall.min.x, 0.0, wall.min.y);
        let max = Vec3::new(wall.max.x, wall.max_y, wall.max.y);
        if let Some(t) = intersect_ray_aabb(origin, dir, min, max) {
            if t > 0.05 && t < wall_t {
                wall_t = t;
            }
        }
    }

    let mut best_prop_t = max_dist;
    let mut best_prop: Option<InspectableTarget> = None;
    let mut best_zone_t = max_dist;
    let mut best_zone: Option<InspectableTarget> = None;

    for (gtf, target) in targets.iter() {
        let inv = gtf.affine().inverse();
        let local_origin = inv.transform_point3(origin);
        let local_dir = inv.transform_vector3(dir);
        if !local_origin.is_finite()
            || !local_dir.is_finite()
            || local_dir.length_squared() < 1e-10
        {
            continue;
        }
        let min = target.center_offset - target.half_extents;
        let max = target.center_offset + target.half_extents;
        if let Some(t) = intersect_ray_aabb(local_origin, local_dir, min, max) {
            // Reject targets occluded behind solid walls (0.16m grace allows wall-mounted plaques/clocks).
            if t > wall_t + 0.16 {
                continue;
            }
            if target.prop_id.is_some() {
                if t < best_prop_t {
                    best_prop_t = t;
                    best_prop = Some(target.clone());
                }
            } else if t < best_zone_t {
                best_zone_t = t;
                best_zone = Some(target.clone());
            }
        }
    }
    best_prop.or(best_zone)
}

fn intersect_ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    if !origin.is_finite() || !dir.is_finite() {
        return None;
    }
    let mut tmin = 0.0_f32;
    let mut tmax = f32::INFINITY;
    for axis in 0..3 {
        let d = dir[axis];
        let o = origin[axis];
        if d.abs() < 1e-6 {
            if o < min[axis] || o > max[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min[axis] - o) * inv;
            let mut t2 = (max[axis] - o) * inv;
            if !t1.is_finite() || !t2.is_finite() {
                return None;
            }
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin >= 0.0 && tmin.is_finite() {
        Some(tmin)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_aabb_rejects_nan_and_computes_exact_hit_distance() {
        let min = Vec3::splat(-1.0);
        let max = Vec3::splat(1.0);
        assert!(intersect_ray_aabb(Vec3::NAN, Vec3::NEG_Z, min, max).is_none());
        assert!(intersect_ray_aabb(Vec3::ZERO, Vec3::NAN, min, max).is_none());

        let hit = intersect_ray_aabb(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, min, max);
        assert!((hit.expect("should hit box") - 4.0).abs() < 1e-4);
        assert!(intersect_ray_aabb(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z, min, max).is_none());
    }
}
