mod app_state;
mod audio;
mod bedroom;
mod camera_tool;
mod font;
mod player;
mod runtime_bridge;
mod ui;
mod world_render;

use bevy::log::LogPlugin;
use bevy::prelude::*;
use dream_core::auth::{
    load_player_config, load_subject_archive, save_player_config, AuthMethod,
};
use dream_core::flaw::FlawEvidence;
use dream_core::logging::{log_event, LogLevel, MaintenanceLogger};

use crate::app_state::{
    CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls,
};
use crate::audio::{play_sfx, setup_procedural_sfx, ProceduralSfx};
use crate::bedroom::{enter_reality_bedroom, exit_reality_bedroom};
use crate::camera_tool::{
    apply_accepted_flaw, apply_rejected_flaw, attach_handheld_camera, update_lucid_camera,
};
use crate::font::setup_ui_font;
use crate::player::{
    read_mobile_touch_input, setup_player_and_camera, sync_cursor_lock, update_player_and_dream,
    update_weeping_props, PlayerRig,
};
use crate::runtime_bridge::{AsyncEvent, RuntimeBridge};
use crate::ui::{
    handle_ui_buttons, handle_ui_keyboard_and_ime, setup_persistent_overlays, spawn_awakening_ui,
    spawn_bedroom_hud, spawn_judging_modal, spawn_playing_hud, spawn_settings_ui, spawn_title_ui,
    sync_mobile_ime, sync_responsive_ui_scale, update_dynamic_ui,
};
use crate::world_render::{animate_dream_world, setup_procedural_assets, sync_dream_chunks};

#[cfg(target_os = "android")]
#[bevy_main]
fn main() {
    run_app();
}

#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn main_rs() {
    run_app();
}

/// Unified entry point across Windows, macOS, Linux, Android, and iOS.
pub fn run_app() {
    let config = load_player_config();
    let archive = load_subject_archive();
    MaintenanceLogger::global().set_min_level(config.log_level);
    let min_level = config.log_level;

    log_event(
        LogLevel::Info,
        "bootstrap",
        format!(
            "booting Lucid Shutter v0.2 (subject=#{:03}, backend={}, lang={}, touch={:?})",
            archive.next_subject_number,
            config.backend.label(),
            config.language.label(),
            config.touch.scheme
        ),
    );

    let show_touch_hud =
        cfg!(any(target_os = "android", target_os = "ios")) || config.touch.force_show_touch_hud;
    let log_panel = LogPanelState {
        visible: false,
        filter_tier: min_level,
    };

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.82, 0.87, 0.89)))
        .insert_resource(AmbientLight {
            color: Color::srgb(0.88, 0.91, 0.94),
            brightness: 210.0,
        })
        .insert_resource(GameSession::new(config, archive))
        .insert_resource(RuntimeBridge::new())
        .insert_resource(LucidCameraState::default())
        .insert_resource(ToastNotice::default())
        .insert_resource(CommsOverlayState::default())
        .insert_resource(TouchControls {
            show_touch_hud,
            ..default()
        })
        .insert_resource(log_panel)
        .add_plugins(
            DefaultPlugins
                .set(LogPlugin {
                    filter: min_level.to_bevy_filter(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Lucid Shutter".into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .init_state::<GameState>()
        .enable_state_scoped_entities::<GameState>()
        .add_systems(
            Startup,
            (
                setup_ui_font,
                setup_procedural_assets,
                setup_procedural_sfx,
                setup_player_and_camera,
                setup_persistent_overlays,
            )
                .chain(),
        )
        .add_systems(OnEnter(GameState::Title), spawn_title_ui)
        .add_systems(OnEnter(GameState::Settings), spawn_settings_ui)
        .add_systems(OnEnter(GameState::Playing), spawn_playing_hud)
        .add_systems(OnEnter(GameState::Judging), spawn_judging_modal)
        .add_systems(OnEnter(GameState::Awakening), spawn_awakening_ui)
        .add_systems(
            OnEnter(GameState::Bedroom),
            (enter_reality_bedroom, spawn_bedroom_hud),
        )
        .add_systems(OnExit(GameState::Bedroom), exit_reality_bedroom)
        .add_systems(
            Update,
            (
                sync_responsive_ui_scale,
                sync_mobile_ime,
                attach_handheld_camera,
                drain_runtime_bridge_events,
                sync_dream_chunks,
                animate_dream_world,
                sync_cursor_lock,
                read_mobile_touch_input,
                update_player_and_dream,
                update_weeping_props,
                update_lucid_camera,
                handle_ui_keyboard_and_ime,
                handle_ui_buttons,
                update_dynamic_ui,
            ),
        )
        .run();
}

/// Drain asynchronous Tokio AI, A.R.I.A. narrative, and OAuth results into Bevy ECS.
#[allow(clippy::too_many_arguments)]
fn drain_runtime_bridge_events(
    mut commands: Commands,
    mut next_state: ResMut<NextState<GameState>>,
    mut session: ResMut<GameSession>,
    mut cam_state: ResMut<LucidCameraState>,
    mut comms: ResMut<CommsOverlayState>,
    mut toast: ResMut<ToastNotice>,
    sfx: Res<ProceduralSfx>,
    bridge: Res<RuntimeBridge>,
    rig_q: Query<(&PlayerRig, &Transform)>,
) {
    for ev in bridge.poll_events() {
        match ev {
            AsyncEvent::ChunkReady { coord, blueprint } => {
                session.director.complete_chunk_generation(coord, blueprint);
            }
            AsyncEvent::ChunkFailed { coord, reason } => {
                session
                    .director
                    .fail_chunk_generation_with_fallback(coord, &reason);
            }
            AsyncEvent::OverseerBroadcast {
                reply,
                from_talkback,
            } => {
                if from_talkback {
                    comms.awaiting_reply = false;
                    session.narrative.add_instability(reply.instability_delta);
                }
                session.narrative.push_broadcast(reply.dialogue, 9.5);
                play_sfx(&mut commands, sfx.intercom.clone());
            }
            AsyncEvent::JudgeVerdict { snapshot, verdict } => match verdict {
                Ok(v) if v.valid => {
                    let evidence = FlawEvidence {
                        index: session.progress.flaw_count() + 1,
                        dedup_key: snapshot.dedup_key(),
                        category: v.category,
                        title: v.title,
                        dream_comment: v.dream_comment,
                        captured_at_secs: session.progress.elapsed_secs,
                        judged_by_ai: true,
                    };
                    apply_accepted_flaw(
                        &mut commands,
                        &mut next_state,
                        &mut cam_state,
                        &mut session,
                        &mut toast,
                        &sfx,
                        &bridge,
                        evidence,
                    );
                }
                Ok(v) => {
                    let pen = session.config.difficulty.false_capture_assimilation();
                    let pose = rig_q.get_single().ok().map(|(rig, tf)| {
                        (
                            [tf.translation.x, tf.translation.z],
                            [-rig.yaw.sin(), -rig.yaw.cos()],
                        )
                    });
                    apply_rejected_flaw(
                        &mut commands,
                        &mut next_state,
                        &mut cam_state,
                        &mut session,
                        &mut toast,
                        &sfx,
                        pen,
                        v.dream_comment,
                        pose,
                    );
                }
                Err(err) => {
                    log_event(LogLevel::Warn, "ai", format!("AI judge failed: {err}"));
                    cam_state.awaiting_ai_judge = false;
                    if snapshot.prop_anomaly.is_flaw() {
                        let evidence = FlawEvidence {
                            index: session.progress.flaw_count() + 1,
                            dedup_key: snapshot.dedup_key(),
                            category: snapshot.player_tag,
                            title: "Dream Seam (Fallback)".to_string(),
                            dream_comment: snapshot
                                .flaw_hint
                                .unwrap_or_else(|| "Verified via local fallback.".to_string()),
                            captured_at_secs: session.progress.elapsed_secs,
                            judged_by_ai: false,
                        };
                        apply_accepted_flaw(
                            &mut commands,
                            &mut next_state,
                            &mut cam_state,
                            &mut session,
                            &mut toast,
                            &sfx,
                            &bridge,
                            evidence,
                        );
                    } else {
                        toast.show(
                            format!("AI Judge unavailable ({err}). Photo discarded safely."),
                            Color::srgb(0.96, 0.80, 0.40),
                            4.0,
                        );
                        cam_state.pending_capture = None;
                        next_state.set(GameState::Playing);
                    }
                }
            },
            AsyncEvent::OAuthStatus(msg) => {
                session.oauth_status = msg;
            }
            AsyncEvent::OAuthDevicePrompt { url, user_code } => {
                session.oauth_device_prompt = Some((url, user_code));
            }
            AsyncEvent::OAuthAuthorized {
                access_token,
                refresh_token,
            } => {
                session.config.oauth.access_token = access_token;
                if let Some(rt) = refresh_token {
                    session.config.oauth.refresh_token = rt;
                }
                session.config.auth_method = AuthMethod::OAuth;
                session.oauth_device_prompt = None;
                session.oauth_status = "OAuth login succeeded and saved locally!".to_string();
                let _ = save_player_config(&session.config);
            }
        }
    }
}
