use std::io::Cursor;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use dream_core::blueprint::{AnomalyKind, NonEuclideanEffect};
use dream_core::director::ChunkLifecycle;
use dream_core::flaw::{
    evaluate_capture_hybrid, CaptureTargetSnapshot, FlawCategory, FlawEvidence, JudgeOutcome,
};
use dream_core::logging::{log_event, LogLevel};
use dream_core::narrative::offline_backlash_reaction;

use crate::app_state::{
    CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls,
};
use crate::audio::{play_sfx, ProceduralSfx};
use crate::player::MainCamera;
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::InspectableTarget;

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

    commands.entity(cam_entity).with_children(|parent| {
        parent
            .spawn((
                HandheldCameraModel,
                Transform::from_xyz(0.32, -0.26, -0.52),
                Visibility::default(),
            ))
            .with_children(|cam| {
                cam.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.24, 0.14, 0.11))),
                    MeshMaterial3d(body_mat.clone()),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.10, 0.05, 0.08))),
                    MeshMaterial3d(body_mat),
                    Transform::from_xyz(0.0, 0.09, 0.0),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.055, 0.08))),
                    MeshMaterial3d(lens_mat),
                    Transform::from_xyz(0.0, 0.0, -0.07)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.044, 0.015))),
                    MeshMaterial3d(glass_mat),
                    Transform::from_xyz(0.0, 0.0, -0.11)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
                cam.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.011))),
                    MeshMaterial3d(led_mat),
                    Transform::from_xyz(0.09, 0.045, 0.055),
                ));
            });
    });
}

/// Update handheld camera raising, breathing sway, prop-prioritized scanning, clean screenshot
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
    mut touch: ResMut<TouchControls>,
    mut cam_state: ResMut<LucidCameraState>,
    mut session: ResMut<GameSession>,
    mut toast: ResMut<ToastNotice>,
    sfx: Res<ProceduralSfx>,
    cam_q: Query<&GlobalTransform, With<MainCamera>>,
    mut model_q: Query<(&mut Transform, &mut Visibility), With<HandheldCameraModel>>,
    targets_q: Query<(&GlobalTransform, &InspectableTarget)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    if cam_state.flash_timer > 0.0 {
        cam_state.flash_timer = (cam_state.flash_timer - dt).max(0.0);
    }

    // Complete 1-frame clean screenshot capture BEFORE entering `Judging` modal so Vision AI
    // sees the pure 3D viewfinder image instead of the dark dialog box!
    if cam_state.waiting_for_clean_screenshot {
        cam_state.screenshot_wait_timer -= dt;
        if cam_state.screenshot_wait_timer <= 0.0 {
            cam_state.waiting_for_clean_screenshot = false;
            next_state.set(GameState::Judging);
        }
        return;
    }

    let playable = matches!(*state.get(), GameState::Playing | GameState::Bedroom);
    if let Ok((mut model_tf, mut vis)) = model_q.get_single_mut() {
        *vis = if playable {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if playable {
            let target_blend = if cam_state.raised { 1.0 } else { 0.0 };
            cam_state.aim_blend += (target_blend - cam_state.aim_blend) * (dt * 10.0).min(1.0);
            let hip = Vec3::new(0.32, -0.26, -0.52);
            let raised = Vec3::new(0.0, -0.22, -0.34);
            let sway = session.stamina.camera_sway_amplitude() * 1.4;
            let phase = session.stamina.breath_phase;
            let offset = Vec3::new(phase.cos() * sway * 0.4, phase.sin() * sway * 0.6, 0.0);
            model_tf.translation = hip.lerp(raised, cam_state.aim_blend) + offset;
        }
    }

    if !playable || log_panel.visible || comms.open {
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

    let hit = raycast_inspectable(ray_origin, ray_dir, 16.0, &targets_q);
    if let Some(target) = &hit {
        let kind_label = target
            .prop_kind
            .map(|k| k.label())
            .unwrap_or("Dream Frontier Seam");
        cam_state.scanned_label = if target.is_bedroom_sixth_flaw {
            format!("OBJECT: {kind_label}")
        } else if let Some(chunk) = session.director.chunks.get(&target.chunk) {
            match chunk.lifecycle {
                ChunkLifecycle::Pending => "WARNING: UNWOVEN AI VOID SEAM".to_string(),
                ChunkLifecycle::Weaving { progress } => {
                    format!("GENERATING TERRAIN ({:.0}%)", progress * 100.0)
                }
                ChunkLifecycle::Settled => format!("TARGET: {kind_label}"),
            }
        } else {
            format!("TARGET: {kind_label}")
        };
        cam_state.scanned_sign_text = target.sign_text.clone();
    } else {
        cam_state.scanned_label = "SCANNING...".to_string();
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
        && !touch.show_touch_hud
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
    cam_state.flash_timer = 0.25;
    play_sfx(commands, sfx.shutter.clone());

    if current_state == GameState::Bedroom {
        if hit.as_ref().is_some_and(|t| t.is_bedroom_sixth_flaw) {
            session.progress.sixth_flaw_found = true;
            play_sfx(commands, sfx.confirm.clone());
            play_sfx(commands, sfx.intercom.clone());
            log_event(
                LogLevel::Info,
                "bedroom",
                "player captured the hidden 6th flaw in the morning bedroom!",
            );
        } else {
            toast.show(
                "Everything looks calm... inspect the calendar, clock, or sunlight angle.",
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

    // BUGFIX: When Vision AI is active, snap the screenshot while STILL in `Playing` so the
    // Judging modal doesn't cover the 3D image! Enter `Judging` right after capture completes.
    if session.config.is_external_ai_ready() && session.config.vision_enabled {
        cam_state.waiting_for_clean_screenshot = true;
        cam_state.screenshot_wait_timer = 0.22;
        commands
            .spawn(Screenshot::primary_window())
            .observe(on_screenshot_captured);
    } else {
        cam_state.waiting_for_clean_screenshot = false;
        next_state.set(GameState::Judging);
    }
}

fn on_screenshot_captured(
    trigger: Trigger<ScreenshotCaptured>,
    mut cam_state: ResMut<LucidCameraState>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    let img = trigger.event().0.clone();
    if let Ok(dyn_img) = img.try_into_dynamic() {
        let resized = dyn_img.thumbnail(512, 512);
        let mut buf = Cursor::new(Vec::new());
        if resized.write_to(&mut buf, image::ImageFormat::Png).is_ok() {
            let encoded = STANDARD.encode(buf.into_inner());
            if let Some(snap) = cam_state.pending_capture.as_mut() {
                snap.screenshot_png_base64 = Some(encoded);
            }
            log_event(
                LogLevel::Debug,
                "camera",
                "captured clean 512px PNG screenshot prior to Judging modal",
            );
        }
    }
    if cam_state.waiting_for_clean_screenshot {
        cam_state.waiting_for_clean_screenshot = false;
        next_state.set(GameState::Judging);
    }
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
            bridge.spawn_ai_judge(session.config.clone(), snap);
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
    let title = evidence.title.clone();
    let cat = evidence.category;
    let comment = evidence.dream_comment.clone();

    // Boost A.R.I.A. instability BEFORE resolving the 5th-flaw ending!
    session.narrative.add_instability(cat.instability_gain());
    let next_count = session.progress.flaw_count() + 1;
    session.narrative.set_act(next_count);
    session.director.act = session.narrative.act;

    let five_flaw_ending = session.narrative.resolve_five_flaw_ending();
    session.progress.record_accepted(evidence, five_flaw_ending);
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
            format!("FLAW CONFIRMED ({count}/5): {title} — {comment}"),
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
            format!("FALSE CAPTURE (+{assimilation_added:.0}% Assimilation): {dream_comment}"),
            Color::srgb(1.0, 0.40, 0.42),
            4.2,
        );
        next_state.set(GameState::Playing);
    }
}

/// Prop-prioritized analytic raycast: explicit 3D props always win over broad room weaving boxes
/// so walking inside a materializing room never blocks aiming at a prop right in front of you!
pub fn raycast_inspectable(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    targets: &Query<(&GlobalTransform, &InspectableTarget)>,
) -> Option<InspectableTarget> {
    let mut best_prop_t = max_dist;
    let mut best_prop: Option<InspectableTarget> = None;
    let mut best_zone_t = max_dist;
    let mut best_zone: Option<InspectableTarget> = None;

    for (gtf, target) in targets.iter() {
        let center = gtf.translation();
        let min = center - target.half_extents;
        let max = center + target.half_extents;
        if let Some(t) = intersect_ray_aabb(origin, dir, min, max) {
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
    if tmin >= 0.0 {
        Some(tmin)
    } else {
        None
    }
}
