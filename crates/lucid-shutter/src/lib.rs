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
    load_player_config, load_subject_archive, save_player_config, AuthMethod, PlayerAiConfig,
};
use dream_core::blueprint::AnomalyKind;
use dream_core::flaw::{FlawCategory, FlawEvidence};
use dream_core::logging::{log_event, LogLevel, MaintenanceLogger};
use dream_core::narrative::{Language, SubjectArchive};

use crate::app_state::{
    CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls,
};
use crate::audio::{play_sfx, ProceduralSfx};
use crate::bedroom::{enter_reality_bedroom, exit_reality_bedroom};
use crate::camera_tool::{
    apply_accepted_flaw, apply_rejected_flaw, attach_handheld_camera, update_lucid_camera,
};
use crate::font::UiFont;
use crate::player::{
    read_mobile_touch_input, setup_player_and_camera, sync_cursor_lock, update_player_and_dream,
    update_weeping_props, PlayerRig,
};
use crate::runtime_bridge::{AsyncEvent, RuntimeBridge};
use crate::ui::{
    handle_ui_buttons, handle_ui_keyboard_and_ime, setup_persistent_overlays, spawn_awakening_ui,
    spawn_bedroom_hud, spawn_judging_modal, spawn_playing_hud, spawn_settings_ui, spawn_title_ui,
    sync_mobile_ime, sync_responsive_ui_scale, update_dynamic_labels,
    update_hud_bars_and_camera_overlays, update_modal_overlays, update_ui_colors_and_highlights,
};
use crate::world_render::{animate_dream_world, sync_dream_chunks, ProceduralAssets};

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

fn configure_platform_storage_paths() {
    #[cfg(target_os = "android")]
    {
        if let Some(dir) = bevy::window::ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())
        {
            dream_core::auth::set_app_data_dir(dir.clone());
            dream_core::logging::set_app_log_dir(dir.join("logs"));
        }
    }
    #[cfg(target_os = "ios")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let home_path = std::path::PathBuf::from(home);
            dream_core::auth::set_app_data_dir(
                home_path
                    .join("Library")
                    .join("Application Support")
                    .join("LucidShutter"),
            );
            dream_core::logging::set_app_log_dir(
                home_path
                    .join("Library")
                    .join("Caches")
                    .join("LucidShutter")
                    .join("logs"),
            );
        }
    }
}

/// Unified entry point across Windows, macOS, Linux, Android, and iOS.
pub fn run_app() {
    configure_platform_storage_paths();

    let config = load_player_config();
    let archive = load_subject_archive();
    MaintenanceLogger::global().set_min_level(config.log_level);
    let min_level = config.log_level;

    let show_touch_hud =
        cfg!(any(target_os = "android", target_os = "ios")) || config.touch.force_show_touch_hud;

    let mut app = App::new();

    let plugins = DefaultPlugins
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
        });

    #[cfg(target_os = "android")]
    let plugins = plugins.disable::<bevy::gilrs::GilrsPlugin>();

    app.add_plugins(plugins);

    // Emit bootstrap event AFTER LogPlugin initializes tracing so it appears in Android logcat / iOS Console!
    log_event(
        LogLevel::Info,
        "bootstrap",
        format!(
            "booting Lucid Shutter v{} (subject=#{:03}, backend={}, lang={}, touch={:?})",
            env!("CARGO_PKG_VERSION"),
            archive.next_subject_number,
            config.backend.label(),
            config.language.label(),
            config.touch.scheme
        ),
    );

    configure_game_app(&mut app, show_touch_hud, config, archive);
    app.run();
}

/// Register all Lucid Shutter resources, asset-backed singletons, states, and schedules.
/// Shared verbatim between production `run_app()` and headless CI ECS smoke tests!
fn configure_game_app(
    app: &mut App,
    show_touch_hud: bool,
    config: PlayerAiConfig,
    archive: SubjectArchive,
) {
    let min_level = config.log_level;
    let log_panel = LogPanelState {
        visible: false,
        filter_tier: min_level,
    };

    app.insert_resource(ClearColor(Color::srgb(0.82, 0.87, 0.89)))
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
        // Initialize asset-backed resources via FromWorld BEFORE initial StateTransition / OnEnter(Title)!
        .init_resource::<UiFont>()
        .init_resource::<ProceduralAssets>()
        .init_resource::<ProceduralSfx>()
        .init_state::<GameState>()
        .enable_state_scoped_entities::<GameState>()
        .add_systems(
            Startup,
            (setup_player_and_camera, setup_persistent_overlays).chain(),
        )
        .add_systems(OnEnter(GameState::Title), spawn_title_ui)
        .add_systems(OnEnter(GameState::Settings), spawn_settings_ui)
        .add_systems(OnEnter(GameState::Playing), spawn_playing_hud)
        .add_systems(OnEnter(GameState::Judging), spawn_judging_modal)
        .add_systems(OnEnter(GameState::Awakening), spawn_awakening_ui)
        .add_systems(
            OnEnter(GameState::Bedroom),
            (enter_reality_bedroom, spawn_bedroom_hud).chain(),
        )
        .add_systems(OnExit(GameState::Bedroom), exit_reality_bedroom)
        .add_systems(
            Update,
            (
                (
                    sync_responsive_ui_scale,
                    attach_handheld_camera,
                    read_mobile_touch_input,
                    handle_ui_keyboard_and_ime,
                    handle_ui_buttons,
                    drain_runtime_bridge_events,
                    update_player_and_dream,
                )
                    .chain(),
                (
                    update_weeping_props,
                    update_lucid_camera,
                    sync_cursor_lock,
                    sync_dream_chunks,
                    animate_dream_world,
                    sync_mobile_ime,
                    update_dynamic_labels,
                    update_hud_bars_and_camera_overlays,
                    update_modal_overlays,
                    update_ui_colors_and_highlights,
                )
                    .chain(),
            )
                .chain(),
        );
}

/// Drain asynchronous Tokio AI, A.R.I.A. narrative, screenshot encode, and OAuth results into Bevy ECS.
#[allow(clippy::too_many_arguments)]
fn drain_runtime_bridge_events(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut session: ResMut<GameSession>,
    mut cam_state: ResMut<LucidCameraState>,
    mut comms: ResMut<CommsOverlayState>,
    mut toast: ResMut<ToastNotice>,
    mut sfx: ResMut<ProceduralSfx>,
    bridge: Res<RuntimeBridge>,
    rig_q: Query<(&PlayerRig, &Transform)>,
) {
    sfx.intercom_cooldown = (sfx.intercom_cooldown - time.delta_secs()).max(0.0);

    for ev in bridge.poll_events() {
        match ev {
            AsyncEvent::ChunkReady {
                run_id,
                coord,
                blueprint,
            } => {
                if run_id != session.run_id {
                    continue;
                }
                session.director.complete_chunk_generation(coord, blueprint);
            }
            AsyncEvent::ChunkFailed {
                run_id,
                coord,
                reason,
            } => {
                if run_id != session.run_id {
                    continue;
                }
                session
                    .director
                    .fail_chunk_generation_with_fallback(coord, &reason);
            }
            AsyncEvent::ScreenshotEncoded {
                run_id,
                capture_nonce,
                png_base64,
            } => {
                if run_id != session.run_id
                    || capture_nonce != cam_state.capture_nonce
                    || !cam_state.waiting_for_clean_screenshot
                    || *state.get() != GameState::Playing
                {
                    continue;
                }
                if let Some(snap) = cam_state.pending_capture.as_mut() {
                    snap.screenshot_png_base64 = png_base64;
                }
                cam_state.waiting_for_clean_screenshot = false;
                cam_state.flash_timer = 0.25;
                play_sfx(&mut commands, sfx.shutter.clone());
                next_state.set(GameState::Judging);
            }
            AsyncEvent::OverseerBroadcast {
                run_id,
                reply,
                from_talkback,
            } => {
                if run_id != session.run_id
                    || (!from_talkback && *state.get() == GameState::Bedroom)
                {
                    continue;
                }
                if from_talkback {
                    comms.awaiting_reply = false;
                    session.narrative.add_instability(reply.instability_delta);
                }
                session.narrative.push_broadcast(reply.dialogue, 9.5);
                sfx.play_intercom_throttled(&mut commands);
            }
            AsyncEvent::JudgeVerdict {
                run_id,
                judge_nonce,
                snapshot,
                verdict,
            } => {
                if run_id != session.run_id
                    || !cam_state.awaiting_ai_judge
                    || judge_nonce != cam_state.judge_nonce
                    || *state.get() != GameState::Judging
                {
                    continue;
                }
                let zh = session.config.language == Language::Chinese;
                match verdict {
                    Ok(v) if v.valid => {
                        // Share per-chunk NE dedup key so normal props in mutated rooms cannot be farmed.
                        let dedup_key = if snapshot.prop_anomaly == AnomalyKind::None
                            && v.category == FlawCategory::NonEuclideanMutation
                        {
                            format!("ne_room:{}:{}", snapshot.chunk.x, snapshot.chunk.z)
                        } else {
                            snapshot.dedup_key()
                        };
                        let evidence = FlawEvidence {
                            index: session.progress.flaw_count() + 1,
                            dedup_key,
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
                                title: if zh {
                                    "梦境裂缝（本地兜底）".to_string()
                                } else {
                                    "Dream Seam (Fallback)".to_string()
                                },
                                dream_comment: snapshot.flaw_hint.unwrap_or_else(|| {
                                    if zh {
                                        "已通过本地规则兜底确认。".to_string()
                                    } else {
                                        "Verified via local fallback.".to_string()
                                    }
                                }),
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
                                if zh {
                                    format!("外部 AI 裁决暂不可用（{err}），已安全舍弃本次照片。")
                                } else {
                                    format!("AI Judge unavailable ({err}). Photo discarded safely.")
                                },
                                Color::srgb(0.96, 0.80, 0.40),
                                4.0,
                            );
                            session.active_field = None;
                            session.show_virtual_kb = false;
                            session.virtual_kb_shift = false;
                            cam_state.pending_capture = None;
                            next_state.set(GameState::Playing);
                        }
                    }
                }
            }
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
                session.config.oauth.access_token = access_token.clone();
                if let Some(rt) = refresh_token.as_ref() {
                    session.config.oauth.refresh_token = rt.clone();
                }
                session.config.auth_method = AuthMethod::OAuth;
                if let Some(draft) = session.draft_config.as_mut() {
                    draft.oauth.access_token = access_token;
                    if let Some(rt) = refresh_token {
                        draft.oauth.refresh_token = rt;
                    }
                    draft.auth_method = AuthMethod::OAuth;
                }
                session.oauth_device_prompt = None;
                session.oauth_status = if session.config.language == Language::Chinese {
                    "OAuth 授权成功并已安全保存至本地！".to_string()
                } else {
                    "OAuth login succeeded and saved locally!".to_string()
                };
                let _ = save_player_config(&session.config);
            }
        }
    }
}

#[cfg(test)]
mod ecs_smoke_tests {
    use bevy::hierarchy::HierarchyPlugin;
    use bevy::input::keyboard::KeyboardInput;
    use bevy::input::mouse::MouseMotion;
    use bevy::input::touch::TouchInput;
    use bevy::state::app::StatesPlugin;
    use bevy::transform::TransformPlugin;
    use bevy::window::{Ime, PrimaryWindow};
    use dream_core::blueprint::{AnomalyKind, ChunkCoord, PropKind};
    use dream_core::director::ChunkLifecycle;
    use dream_core::flaw::{CaptureTargetSnapshot, FlawCategory};

    use super::*;

    use crate::app_state::SettingsTab;
    use crate::world_render::DreamWorldEntity;

    fn build_headless_test_app() -> App {
        dream_core::logging::set_app_log_dir(
            std::env::temp_dir().join("lucid-shutter-ecs-smoke-logs"),
        );
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            HierarchyPlugin,
            TransformPlugin,
            AssetPlugin::default(),
            StatesPlugin,
        ));
        app.init_asset::<Font>()
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<AudioSource>()
            .init_resource::<UiScale>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_event::<MouseMotion>()
            .add_event::<TouchInput>()
            .add_event::<KeyboardInput>()
            .add_event::<Ime>();

        app.world_mut().spawn((
            Window {
                title: "Lucid Shutter Headless Test".into(),
                ..default()
            },
            PrimaryWindow,
        ));

        configure_game_app(
            &mut app,
            true,
            PlayerAiConfig::default(),
            SubjectArchive::default(),
        );
        app
    }

    fn step_state(app: &mut App, next: GameState, frames: usize) {
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(next);
        for _ in 0..frames {
            app.update();
        }
        assert_eq!(*app.world().resource::<State<GameState>>().get(), next);
    }

    /// Headless Bevy ECS regression test: executes EVERY production Startup, OnEnter, OnExit,
    /// and Update system across ALL 6 GameStates to catch any B0001/B0002 query conflict,
    /// missing resource, or state-transition panic right in CI!
    #[test]
    fn all_systems_and_game_states_run_without_ecs_conflicts() {
        let mut app = build_headless_test_app();

        // 1) Startup + initial Title state
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Title
        );

        // 2) Settings across all 3 tabs + Virtual KB open
        for tab in [
            SettingsTab::AiAndAuth,
            SettingsTab::ControlsAndTouch,
            SettingsTab::GameAndLogs,
        ] {
            {
                let mut session = app.world_mut().resource_mut::<GameSession>();
                session.draft_config = Some(session.config.clone());
                session.settings_tab = tab;
                session.show_virtual_kb = true;
            }
            step_state(&mut app, GameState::Settings, 2);
            step_state(&mut app, GameState::Title, 1);
        }

        // 3) Playing (normal, raised viewfinder, comms open, log overlay open)
        step_state(&mut app, GameState::Playing, 3);
        app.world_mut().resource_mut::<LucidCameraState>().raised = true;
        app.world_mut().resource_mut::<CommsOverlayState>().open = true;
        app.world_mut().resource_mut::<LogPanelState>().visible = true;
        app.update();
        app.world_mut().resource_mut::<CommsOverlayState>().open = false;
        app.world_mut().resource_mut::<LogPanelState>().visible = false;

        // 4) Judging with a populated capture snapshot
        app.world_mut()
            .resource_mut::<LucidCameraState>()
            .pending_capture = Some(CaptureTargetSnapshot {
            chunk: ChunkCoord::new(0, 0),
            chunk_state: ChunkLifecycle::Settled,
            prop_id: Some("test_clock".to_string()),
            prop_kind: Some(PropKind::WallClock),
            prop_anomaly: AnomalyKind::BackwardsClock,
            prop_text: None,
            flaw_hint: Some("Counter-clockwise clock hand".to_string()),
            chunk_was_mutated: false,
            chunk_has_non_euclidean: false,
            chunk_ambient_note: "Fluorescent hum.".to_string(),
            player_tag: FlawCategory::PhysicalAnomaly,
            player_reason: String::new(),
            screenshot_png_base64: None,
        });
        step_state(&mut app, GameState::Judging, 2);

        // 5) Awakening (with chunk peel animation)
        step_state(&mut app, GameState::Awakening, 2);

        // 6) Bedroom (OnEnter + zero lingering DreamWorldEntitys + hidden 6th flaw epilogue + OnExit)
        step_state(&mut app, GameState::Bedroom, 2);
        {
            let world = app.world_mut();
            let leftover_dream = world
                .query_filtered::<Entity, With<DreamWorldEntity>>()
                .iter(world)
                .count();
            assert_eq!(leftover_dream, 0);
        }
        app.world_mut()
            .resource_mut::<GameSession>()
            .progress
            .sixth_flaw_found = true;
        app.update();

        // 7) Clean return to Title (runs OnExit(Bedroom) + OnEnter(Title))
        step_state(&mut app, GameState::Title, 2);
    }
}
