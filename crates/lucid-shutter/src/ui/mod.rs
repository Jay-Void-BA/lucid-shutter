use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use dream_core::auth::{
    save_player_config, AiBackendKind, AuthMethod, OAuthPreset, PlayerAiConfig,
};
use dream_core::flaw::{AwakeningKind, FlawCategory};
use dream_core::logging::{log_event, redact_secret, LogLevel, MaintenanceLogger};
use dream_core::TARGET_FLAWS;

use crate::app_state::{
    ActiveTextField, GameSession, GameState, LogPanelState, LucidCameraState, ToastNotice,
    TouchControls,
};
use crate::audio::ProceduralSfx;
use crate::camera_tool::{fire_lucid_shutter, raycast_inspectable, submit_pending_capture};
use crate::player::{reset_player_transform, MainCamera, PlayerRig};
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::{DreamWorldEntity, InspectableTarget};

/// All clickable button actions across Title, Settings, HUD, Judging, Awakening, and Log Panel.
#[derive(Component, Clone, Copy)]
pub enum UiAction {
    StartDream,
    CycleDifficulty,
    OpenSettings,
    CycleLogTier,
    CycleBackend,
    ToggleAuthMethod,
    ToggleVision,
    CycleOAuthPreset,
    PresetOpenAi,
    PresetOpenRouter,
    PresetOllama,
    PresetGemini,
    PresetClaude,
    FocusField(ActiveTextField),
    ClearFocusedField,
    StartOAuthLogin,
    ExchangeManualCode,
    ClearOAuthToken,
    SaveAndReturn,
    BackToTitle,
    ToggleLogPanel,
    CycleLogFilter,
    ClearLogs,
    TouchToggleSprint,
    TouchToggleCamera,
    TouchFireShutter,
    SelectTag(FlawCategory),
    SubmitJudge,
    CancelJudge,
    EnterBedroom,
    DreamAgain,
}

/// Identifies dynamic text labels refreshed each frame.
#[derive(Component, Clone, Copy)]
pub enum DynamicLabel {
    TitleDifficulty,
    TitleLogTier,
    TitleAiStatus,
    SettingsBackend,
    SettingsAuthMethod,
    SettingsVision,
    SettingsOAuthPreset,
    SettingsOAuthStatus,
    FieldText(ActiveTextField),
    HudStats,
    HudStaminaText,
    HudAmbient,
    HudToast,
    ViewfinderTarget,
    ViewfinderSign,
    JudgeStatus,
    JudgeReasonText,
    BedroomEpilogue,
    LogHeader,
    LogBody,
    TouchSprintText,
    TouchCameraText,
}

#[derive(Component)]
pub struct StaminaBarFill;

#[derive(Component)]
pub struct ViewfinderRoot;

#[derive(Component)]
pub struct ShutterFlashOverlay;

#[derive(Component)]
pub struct BacklashOverlay;

#[derive(Component)]
pub struct TouchHudRoot;

#[derive(Component)]
pub struct LogOverlayRoot;

#[derive(Component)]
pub struct FieldButtonMarker(pub ActiveTextField);

#[derive(Component)]
pub struct TagButtonMarker(pub FlawCategory);

fn spawn_btn(
    parent: &mut ChildBuilder,
    label: &str,
    action: UiAction,
    bg: Color,
    dynamic: Option<DynamicLabel>,
) -> Entity {
    let mut ent = parent.spawn((
        Button,
        action,
        Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            margin: UiRect::all(Val::Px(3.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(bg),
        BorderColor(Color::srgba(0.75, 0.88, 0.92, 0.35)),
    ));
    ent.with_children(|p| {
        let mut t = p.spawn((
            Text::new(label),
            TextFont {
                font_size: 15.0,
                ..default()
            },
            TextColor(Color::srgb(0.94, 0.97, 0.98)),
        ));
        if let Some(d) = dynamic {
            t.insert(d);
        }
    });
    ent.id()
}

fn spawn_field_row(parent: &mut ChildBuilder, title: &str, field: ActiveTextField) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            width: Val::Percent(100.0),
            margin: UiRect::vertical(Val::Px(2.0)),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(title),
                TextFont {
                    font_size: 13.0,
                    ..default()
                },
                TextColor(Color::srgb(0.76, 0.86, 0.90)),
                Node {
                    width: Val::Px(155.0),
                    ..default()
                },
            ));
            row.spawn((
                Button,
                UiAction::FocusField(field),
                FieldButtonMarker(field),
                Node {
                    flex_grow: 1.0,
                    min_height: Val::Px(30.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.12, 0.16, 0.92)),
                BorderColor(Color::srgba(0.45, 0.60, 0.68, 0.45)),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.98, 1.0)),
                    DynamicLabel::FieldText(field),
                ));
            });
        });
}

/// Persistent tiered maintenance log overlay (`F3` or top-right `LOG` button).
pub fn setup_log_overlay(mut commands: Commands) {
    commands
        .spawn((
            LogOverlayRoot,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(54.0),
                width: Val::Px(540.0),
                max_width: Val::Percent(92.0),
                max_height: Val::Percent(75.0),
                padding: UiRect::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.92)),
            BorderColor(Color::srgb(0.32, 0.68, 0.78)),
            GlobalZIndex(80),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(8.0)),
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn((
                        Text::new("MAINTENANCE LOGS [INFO]"),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.45, 0.90, 1.0)),
                        DynamicLabel::LogHeader,
                    ));
                    bar.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_btn(
                            btns,
                            "TIER",
                            UiAction::CycleLogFilter,
                            Color::srgb(0.14, 0.28, 0.34),
                            None,
                        );
                        spawn_btn(
                            btns,
                            "CLEAR",
                            UiAction::ClearLogs,
                            Color::srgb(0.32, 0.16, 0.18),
                            None,
                        );
                        spawn_btn(
                            btns,
                            "X",
                            UiAction::ToggleLogPanel,
                            Color::srgb(0.20, 0.22, 0.26),
                            None,
                        );
                    });
                });

            panel.spawn((
                Text::new(""),
                TextFont {
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgb(0.84, 0.90, 0.92)),
                DynamicLabel::LogBody,
            ));
        });
}

pub fn spawn_title_ui(mut commands: Commands, session: Res<GameSession>) {
    commands
        .spawn((
            StateScoped(GameState::Title),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.08, 0.11, 0.62)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(560.0),
                    max_width: Val::Percent(94.0),
                    padding: UiRect::all(Val::Px(26.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.11, 0.15, 0.90)),
                BorderColor(Color::srgba(0.55, 0.85, 0.92, 0.55)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("LUCID SHUTTER"),
                    TextFont {
                        font_size: 42.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.88, 0.97, 1.0)),
                ));
                card.spawn((
                    Text::new(
                        "Capture 5 flaws in the AI-woven dream — or outrun the dreamer to wake up.",
                    ),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.72, 0.84, 0.88)),
                ));
                card.spawn((
                    Text::new(format!(
                        "AI Engine: {} | Cred: {}",
                        session.config.backend.label(),
                        session.config.redacted_credential_summary()
                    )),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.88, 0.80)),
                    DynamicLabel::TitleAiStatus,
                ));

                spawn_btn(
                    card,
                    "ENTER DREAM",
                    UiAction::StartDream,
                    Color::srgb(0.14, 0.48, 0.56),
                    None,
                );
                spawn_btn(
                    card,
                    &format!("DIFFICULTY: {}", session.config.difficulty.label()),
                    UiAction::CycleDifficulty,
                    Color::srgb(0.16, 0.24, 0.30),
                    Some(DynamicLabel::TitleDifficulty),
                );
                spawn_btn(
                    card,
                    "AI & OAUTH SETTINGS (API Key / OAuth)",
                    UiAction::OpenSettings,
                    Color::srgb(0.16, 0.24, 0.30),
                    None,
                );
                spawn_btn(
                    card,
                    &format!("LOG TIER: {}", session.config.log_level.label()),
                    UiAction::CycleLogTier,
                    Color::srgb(0.14, 0.20, 0.24),
                    Some(DynamicLabel::TitleLogTier),
                );
                spawn_btn(
                    card,
                    "OPEN MAINTENANCE LOGS (F3)",
                    UiAction::ToggleLogPanel,
                    Color::srgb(0.12, 0.16, 0.20),
                    None,
                );

                card.spawn((
                    Text::new(
                        "Desktop: WASD Move | Shift Sprint (Stamina) | Right-Click/Q Camera | \
                         Left-Click/Space Shutter | F3 Logs",
                    ),
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.62, 0.72, 0.76)),
                ));
            });
        });
}

pub fn spawn_settings_ui(mut commands: Commands, session: Res<GameSession>) {
    commands
        .spawn((
            StateScoped(GameState::Settings),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.80)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(740.0),
                    max_width: Val::Percent(96.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(5.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.95)),
                BorderColor(Color::srgba(0.45, 0.82, 0.90, 0.55)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("AI MODEL & AUTH SETTINGS (Player-Provided Credentials)"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.86, 0.96, 1.0)),
                ));

                // Row 1: Backend, Auth Method, Vision
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        &format!("Backend: {}", session.config.backend.label()),
                        UiAction::CycleBackend,
                        Color::srgb(0.16, 0.34, 0.42),
                        Some(DynamicLabel::SettingsBackend),
                    );
                    spawn_btn(
                        row,
                        &format!("Auth: {}", session.config.auth_method.label()),
                        UiAction::ToggleAuthMethod,
                        Color::srgb(0.18, 0.28, 0.38),
                        Some(DynamicLabel::SettingsAuthMethod),
                    );
                    spawn_btn(
                        row,
                        if session.config.vision_enabled {
                            "Vision PNG: ON"
                        } else {
                            "Vision PNG: OFF"
                        },
                        UiAction::ToggleVision,
                        Color::srgb(0.18, 0.26, 0.32),
                        Some(DynamicLabel::SettingsVision),
                    );
                });

                // Row 2: Quick provider presets
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        "OpenAI",
                        UiAction::PresetOpenAi,
                        Color::srgb(0.14, 0.22, 0.26),
                        None,
                    );
                    spawn_btn(
                        row,
                        "OpenRouter",
                        UiAction::PresetOpenRouter,
                        Color::srgb(0.14, 0.22, 0.26),
                        None,
                    );
                    spawn_btn(
                        row,
                        "Ollama Local",
                        UiAction::PresetOllama,
                        Color::srgb(0.14, 0.22, 0.26),
                        None,
                    );
                    spawn_btn(
                        row,
                        "Gemini",
                        UiAction::PresetGemini,
                        Color::srgb(0.14, 0.22, 0.26),
                        None,
                    );
                    spawn_btn(
                        row,
                        "Claude",
                        UiAction::PresetClaude,
                        Color::srgb(0.14, 0.22, 0.26),
                        None,
                    );
                });

                spawn_field_row(card, "Base URL:", ActiveTextField::BaseUrl);
                spawn_field_row(card, "Model Name:", ActiveTextField::Model);
                spawn_field_row(card, "API Key:", ActiveTextField::ApiKey);

                // OAuth Section
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        &format!("OAuth Preset: {}", session.config.oauth.preset.label()),
                        UiAction::CycleOAuthPreset,
                        Color::srgb(0.22, 0.30, 0.44),
                        Some(DynamicLabel::SettingsOAuthPreset),
                    );
                    spawn_btn(
                        row,
                        "START OAUTH LOGIN",
                        UiAction::StartOAuthLogin,
                        Color::srgb(0.14, 0.46, 0.38),
                        None,
                    );
                    spawn_btn(
                        row,
                        "EXCHANGE CODE",
                        UiAction::ExchangeManualCode,
                        Color::srgb(0.20, 0.36, 0.44),
                        None,
                    );
                    spawn_btn(
                        row,
                        "CLEAR TOKEN",
                        UiAction::ClearOAuthToken,
                        Color::srgb(0.38, 0.18, 0.20),
                        None,
                    );
                });

                spawn_field_row(card, "OAuth Client ID:", ActiveTextField::OAuthClientId);
                spawn_field_row(
                    card,
                    "Client Secret (opt):",
                    ActiveTextField::OAuthClientSecret,
                );
                spawn_field_row(card, "OAuth Auth URL:", ActiveTextField::OAuthAuthUrl);
                spawn_field_row(card, "OAuth Token URL:", ActiveTextField::OAuthTokenUrl);
                spawn_field_row(card, "OAuth Scope:", ActiveTextField::OAuthScope);
                spawn_field_row(card, "Manual Code / URL:", ActiveTextField::OAuthManualCode);

                card.spawn((
                    Text::new(session.oauth_status.clone()),
                    TextFont {
                        font_size: 12.5,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.88, 0.56)),
                    DynamicLabel::SettingsOAuthStatus,
                ));

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        "CLEAR FIELD",
                        UiAction::ClearFocusedField,
                        Color::srgb(0.28, 0.20, 0.22),
                        None,
                    );
                    spawn_btn(
                        row,
                        "SAVE LOCALLY & BACK",
                        UiAction::SaveAndReturn,
                        Color::srgb(0.14, 0.48, 0.56),
                        None,
                    );
                    spawn_btn(
                        row,
                        "CANCEL",
                        UiAction::BackToTitle,
                        Color::srgb(0.22, 0.24, 0.28),
                        None,
                    );
                });
            });
        });
}

pub fn spawn_playing_hud(mut commands: Commands, touch: Res<TouchControls>) {
    spawn_shared_hud(&mut commands, GameState::Playing, touch.show_touch_hud);
}

pub fn spawn_bedroom_hud(mut commands: Commands, touch: Res<TouchControls>) {
    spawn_shared_hud(&mut commands, GameState::Bedroom, touch.show_touch_hud);
}

fn spawn_shared_hud(commands: &mut Commands, scope: GameState, show_touch: bool) {
    commands
        .spawn((
            StateScoped(scope),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ))
        .with_children(|root| {
            // Shutter white flash overlay
            root.spawn((
                ShutterFlashOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.0)),
            ));

            // Dream backlash crimson vignette overlay
            root.spawn((
                BacklashOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border: UiRect::all(Val::Px(14.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.65, 0.06, 0.12, 0.0)),
                BorderColor(Color::srgba(0.95, 0.12, 0.20, 0.0)),
            ));

            // Top-left stats & realistic human stamina bar
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(14.0),
                    left: Val::Px(14.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.08, 0.11, 0.72)),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("FLAWS: 0/5 | ASSIMILATION: 0%"),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.98, 1.0)),
                    DynamicLabel::HudStats,
                ));
                box_node.spawn((
                    Text::new("STAMINA 100% | 68 BPM"),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.64, 0.92, 0.96)),
                    DynamicLabel::HudStaminaText,
                ));
                box_node
                    .spawn((
                        Node {
                            width: Val::Px(230.0),
                            height: Val::Px(9.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.18, 0.24, 0.28, 0.9)),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            StaminaBarFill,
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.32, 0.88, 0.85)),
                        ));
                    });
                box_node.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.84, 0.86)),
                    DynamicLabel::HudAmbient,
                ));
            });

            // Top-right Menu & Log quick buttons
            root.spawn(Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(14.0),
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|bar| {
                spawn_btn(
                    bar,
                    "LOG (F3)",
                    UiAction::ToggleLogPanel,
                    Color::srgba(0.10, 0.18, 0.24, 0.82),
                    None,
                );
                spawn_btn(
                    bar,
                    "MENU",
                    UiAction::BackToTitle,
                    Color::srgba(0.20, 0.16, 0.20, 0.82),
                    None,
                );
            });

            // Lucid Camera Viewfinder HUD (visible when camera raised)
            root.spawn((
                ViewfinderRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(10.0),
                    top: Val::Percent(12.0),
                    width: Val::Percent(80.0),
                    height: Val::Percent(74.0),
                    border: UiRect::all(Val::Px(2.0)),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(14.0)),
                    display: Display::None,
                    ..default()
                },
                BorderColor(Color::srgba(0.45, 0.95, 1.0, 0.72)),
                BackgroundColor(Color::srgba(0.06, 0.16, 0.20, 0.08)),
            ))
            .with_children(|vf| {
                vf.spawn((
                    Text::new("REC ● LUCID VIEWFINDER — PRESS LEFT-CLICK / SPACE TO SNAP"),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.96, 1.0)),
                ));
                // Center crosshair
                vf.spawn((
                    Node {
                        width: Val::Px(28.0),
                        height: Val::Px(28.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BorderColor(Color::srgba(0.75, 1.0, 1.0, 0.85)),
                ));
                vf.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.08, 0.12, 0.78)),
                ))
                .with_children(|readout| {
                    readout.spawn((
                        Text::new("SCANNING..."),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.92, 0.98, 1.0)),
                        DynamicLabel::ViewfinderTarget,
                    ));
                    readout.spawn((
                        Text::new(""),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.90, 0.52)),
                        DynamicLabel::ViewfinderSign,
                    ));
                });
            });

            // Center-bottom toast notice
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(22.0),
                    left: Val::Percent(18.0),
                    width: Val::Percent(64.0),
                    justify_content: JustifyContent::Center,
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.65)),
            ))
            .with_children(|t| {
                t.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.98, 1.0)),
                    DynamicLabel::HudToast,
                ));
            });

            // Bedroom hidden 6th flaw epilogue banner
            if scope == GameState::Bedroom {
                root.spawn((Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(88.0),
                    left: Val::Percent(20.0),
                    width: Val::Percent(60.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(""),
                            TextFont {
                                font_size: 20.0,
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.32, 0.38)),
                            DynamicLabel::BedroomEpilogue,
                        ));
                    });
            }

            // Mobile Touch Controls HUD (auto-visible on Android/iOS or on first touch)
            root.spawn((
                TouchHudRoot,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    display: if show_touch {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    ..default()
                },
            ))
            .with_children(|th| {
                // Visual joystick hint ring (bottom-left)
                th.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(28.0),
                        bottom: Val::Px(32.0),
                        width: Val::Px(120.0),
                        height: Val::Px(120.0),
                        border: UiRect::all(Val::Px(2.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor(Color::srgba(0.85, 0.95, 1.0, 0.40)),
                    BackgroundColor(Color::srgba(0.08, 0.14, 0.18, 0.28)),
                ))
                .with_children(|ring| {
                    ring.spawn((
                        Text::new("MOVE"),
                        TextFont {
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(Color::srgba(0.9, 0.98, 1.0, 0.65)),
                    ));
                });

                // Right-side touch action buttons (SPRINT, CAMERA, SHUTTER)
                th.spawn(Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(22.0),
                    bottom: Val::Px(26.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|col| {
                    spawn_btn(
                        col,
                        "SPRINT: OFF",
                        UiAction::TouchToggleSprint,
                        Color::srgba(0.18, 0.30, 0.38, 0.85),
                        Some(DynamicLabel::TouchSprintText),
                    );
                    spawn_btn(
                        col,
                        "CAMERA: DOWN",
                        UiAction::TouchToggleCamera,
                        Color::srgba(0.16, 0.38, 0.48, 0.88),
                        Some(DynamicLabel::TouchCameraText),
                    );
                    spawn_btn(
                        col,
                        "SNAP SHUTTER",
                        UiAction::TouchFireShutter,
                        Color::srgba(0.75, 0.22, 0.26, 0.92),
                        None,
                    );
                });
            });
        });
}

pub fn spawn_judging_modal(mut commands: Commands, cam_state: Res<LucidCameraState>) {
    let target_summary = cam_state
        .pending_capture
        .as_ref()
        .map(|s| {
            let kind = s
                .prop_kind
                .map(|k| k.label())
                .unwrap_or("Dream Frontier / Terrain");
            match &s.prop_text {
                Some(t) => format!("Captured: {kind} — \"{t}\""),
                None => format!("Captured: {kind} (state: {:?})", s.chunk_state),
            }
        })
        .unwrap_or_else(|| "Captured frame".to_string());

    commands
        .spawn((
            StateScoped(GameState::Judging),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.72)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(620.0),
                    max_width: Val::Percent(94.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.96)),
                BorderColor(Color::srgb(0.45, 0.88, 0.95)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("LOG DREAM FLAW — IDENTIFY ANOMALY"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.88, 0.98, 1.0)),
                ));
                card.spawn((
                    Text::new(target_summary),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.90, 0.56)),
                ));

                // 4 Flaw Category quick buttons
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|row| {
                    for cat in [
                        FlawCategory::WeavingGlitch,
                        FlawCategory::PhysicalAnomaly,
                        FlawCategory::NonEuclideanMutation,
                        FlawCategory::SemanticViolation,
                    ] {
                        let id = spawn_btn(
                            row,
                            cat.label(),
                            UiAction::SelectTag(cat),
                            Color::srgb(0.14, 0.24, 0.30),
                            None,
                        );
                        row.commands().entity(id).insert(TagButtonMarker(cat));
                    }
                });

                // Optional custom reason field (routes to AI Judge when external AI is configured)
                card.spawn((
                    Text::new(
                        "Optional Reason (click box & type to challenge AI Judge on any detail):",
                    ),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.85, 0.90)),
                ));
                card.spawn((
                    Button,
                    UiAction::FocusField(ActiveTextField::JudgeReason),
                    FieldButtonMarker(ActiveTextField::JudgeReason),
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(36.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.95)),
                    BorderColor(Color::srgba(0.55, 0.80, 0.88, 0.55)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(""),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.94, 0.98, 1.0)),
                        DynamicLabel::JudgeReasonText,
                    ));
                });

                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.58, 0.92, 1.0)),
                    DynamicLabel::JudgeStatus,
                ));

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        "SUBMIT EVIDENCE",
                        UiAction::SubmitJudge,
                        Color::srgb(0.14, 0.52, 0.44),
                        None,
                    );
                    spawn_btn(
                        row,
                        "DISCARD PHOTO",
                        UiAction::CancelJudge,
                        Color::srgb(0.28, 0.22, 0.24),
                        None,
                    );
                });
            });
        });
}

pub fn spawn_awakening_ui(mut commands: Commands, session: Res<GameSession>) {
    let is_breach = session.progress.awakening == Some(AwakeningKind::VoidBreach);
    let heading = if is_breach {
        "VOID BREACH — YOU OUTRAN THE DREAMER!"
    } else {
        "LUCID AWAKENING — 5 / 5 FLAWS CONFIRMED"
    };
    let subtitle = if is_breach {
        format!(
            "You sprinted straight through the ungenerated AI frontier in {:.1}s before the \
             dream could finish weaving.",
            session.progress.elapsed_secs
        )
    } else {
        format!(
            "The liminal illusion shattered in {:.1}s. Review your 5 Polaroid proofs:",
            session.progress.elapsed_secs
        )
    };

    commands
        .spawn((
            StateScoped(GameState::Awakening),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.95, 0.97, 0.99, 0.78)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(760.0),
                    max_width: Val::Percent(95.0),
                    padding: UiRect::all(Val::Px(24.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.11, 0.15, 0.94)),
                BorderColor(if is_breach {
                    Color::srgb(0.95, 0.36, 0.44)
                } else {
                    Color::srgb(0.45, 0.92, 0.85)
                }),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(heading),
                    TextFont {
                        font_size: 26.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.94, 0.99, 1.0)),
                ));
                card.spawn((
                    Text::new(subtitle),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.76, 0.88, 0.92)),
                ));

                // Polaroid evidence dossier
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    width: Val::Percent(100.0),
                    row_gap: Val::Px(6.0),
                    margin: UiRect::vertical(Val::Px(6.0)),
                    ..default()
                })
                .with_children(|list| {
                    for ev in &session.progress.evidences {
                        let judge_badge = if ev.judged_by_ai {
                            "[AI JUDGE]"
                        } else {
                            "[SENSOR]"
                        };
                        list.spawn((
                            Node {
                                padding: UiRect::all(Val::Px(8.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.12, 0.16, 0.22, 0.92)),
                            BorderColor(Color::srgba(0.65, 0.85, 0.92, 0.35)),
                        ))
                        .with_children(|item| {
                            item.spawn((
                                Text::new(format!(
                                    "#{idx} {title} {judge_badge} ({cat}) — {comment}",
                                    idx = ev.index,
                                    title = ev.title,
                                    cat = ev.category.label(),
                                    comment = ev.dream_comment
                                )),
                                TextFont {
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.92, 0.96, 0.98)),
                            ));
                        });
                    }
                });

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        "OPEN YOUR EYES (WAKE UP)",
                        UiAction::EnterBedroom,
                        Color::srgb(0.16, 0.54, 0.48),
                        None,
                    );
                    spawn_btn(
                        row,
                        "DREAM AGAIN",
                        UiAction::DreamAgain,
                        Color::srgb(0.20, 0.26, 0.34),
                        None,
                    );
                });
            });
        });
}

/// Handle `F3` global log shortcut and active text field keyboard editing.
pub fn handle_ui_keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut kb_events: EventReader<KeyboardInput>,
    state: Res<State<GameState>>,
    mut log_panel: ResMut<LogPanelState>,
    mut session: ResMut<GameSession>,
    mut cam_state: ResMut<LucidCameraState>,
) {
    if keys.just_pressed(KeyCode::F3) {
        log_panel.visible = !log_panel.visible;
    }

    let Some(field) = session.active_field else {
        kb_events.clear();
        return;
    };
    if !matches!(*state.get(), GameState::Settings | GameState::Judging) {
        session.active_field = None;
        kb_events.clear();
        return;
    }

    for ev in kb_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let target_str = match field {
            ActiveTextField::BaseUrl => &mut session.config.base_url,
            ActiveTextField::Model => &mut session.config.model,
            ActiveTextField::ApiKey => &mut session.config.api_key,
            ActiveTextField::OAuthClientId => &mut session.config.oauth.client_id,
            ActiveTextField::OAuthClientSecret => &mut session.config.oauth.client_secret,
            ActiveTextField::OAuthAuthUrl => &mut session.config.oauth.auth_url,
            ActiveTextField::OAuthTokenUrl => &mut session.config.oauth.token_url,
            ActiveTextField::OAuthScope => &mut session.config.oauth.scope,
            ActiveTextField::OAuthManualCode => &mut session.oauth_manual_code,
            ActiveTextField::JudgeReason => &mut cam_state.reason_input,
        };

        match &ev.logical_key {
            Key::Character(s) => {
                if !s.chars().any(|c| c.is_control()) && target_str.len() < 260 {
                    target_str.push_str(s);
                }
            }
            Key::Space => {
                if target_str.len() < 260 {
                    target_str.push(' ');
                }
            }
            Key::Backspace => {
                target_str.pop();
            }
            Key::Escape => {
                session.active_field = None;
                break;
            }
            _ => {}
        }
    }
}

/// Process all button clicks across every UI state cleanly.
#[allow(clippy::too_many_arguments)]
pub fn handle_ui_buttons(
    mut commands: Commands,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut session: ResMut<GameSession>,
    mut cam_state: ResMut<LucidCameraState>,
    mut touch: ResMut<TouchControls>,
    mut log_panel: ResMut<LogPanelState>,
    mut toast: ResMut<ToastNotice>,
    sfx: Res<ProceduralSfx>,
    bridge: Res<RuntimeBridge>,
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
    dream_entities: Query<Entity, With<DreamWorldEntity>>,
    mut rig_q: Query<(&mut PlayerRig, &mut Transform)>,
    cam_gtf_q: Query<&GlobalTransform, With<MainCamera>>,
    targets_q: Query<(&GlobalTransform, &InspectableTarget)>,
) {
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            UiAction::StartDream | UiAction::DreamAgain => {
                clear_dream_world_entities(&mut commands, &dream_entities);
                session.start_fresh_dream();
                cam_state.raised = false;
                cam_state.pending_capture = None;
                reset_player_transform(&mut rig_q, Vec3::new(0.0, 1.68, 2.2), 0.0);
                toast.show(
                    "Explore the liminal dream. Spot 5 flaws or outrun the AI to wake up!",
                    Color::srgb(0.68, 0.94, 1.0),
                    4.5,
                );
                next_state.set(GameState::Playing);
            }
            UiAction::CycleDifficulty => {
                session.config.difficulty = session.config.difficulty.next();
                let _ = save_player_config(&session.config);
            }
            UiAction::OpenSettings => {
                session.active_field = None;
                next_state.set(GameState::Settings);
            }
            UiAction::CycleLogTier => {
                let next = session.config.log_level.next();
                session.config.log_level = next;
                MaintenanceLogger::global().set_min_level(next);
                log_panel.filter_tier = next;
                log_event(
                    LogLevel::Info,
                    "logging",
                    format!("switched tier to {}", next.label()),
                );
                let _ = save_player_config(&session.config);
            }
            UiAction::CycleBackend => {
                let next = session.config.backend.next();
                session.config.backend = next;
                if next != AiBackendKind::OfflineProcedural {
                    session.config.base_url = next.default_base_url().to_string();
                    session.config.model = next.default_model().to_string();
                }
            }
            UiAction::ToggleAuthMethod => {
                session.config.auth_method = session.config.auth_method.toggle();
            }
            UiAction::ToggleVision => {
                session.config.vision_enabled = !session.config.vision_enabled;
            }
            UiAction::CycleOAuthPreset => {
                let next = session.config.oauth.preset.next();
                let mut oauth = session.config.oauth.clone();
                next.apply_defaults(&mut oauth, &mut session.config);
                session.config.oauth = oauth;
                session.config.auth_method = AuthMethod::OAuth;
            }
            UiAction::PresetOpenAi => {
                apply_api_preset(
                    &mut session.config,
                    AiBackendKind::OpenAiCompatible,
                    "https://api.openai.com/v1",
                    "gpt-4o-mini",
                );
            }
            UiAction::PresetOpenRouter => {
                apply_api_preset(
                    &mut session.config,
                    AiBackendKind::OpenAiCompatible,
                    "https://openrouter.ai/api/v1",
                    "openai/gpt-4o-mini",
                );
            }
            UiAction::PresetOllama => {
                apply_api_preset(
                    &mut session.config,
                    AiBackendKind::OpenAiCompatible,
                    "http://127.0.0.1:11434/v1",
                    "llama3.2",
                );
            }
            UiAction::PresetGemini => {
                apply_api_preset(
                    &mut session.config,
                    AiBackendKind::Gemini,
                    AiBackendKind::Gemini.default_base_url(),
                    AiBackendKind::Gemini.default_model(),
                );
            }
            UiAction::PresetClaude => {
                apply_api_preset(
                    &mut session.config,
                    AiBackendKind::Claude,
                    AiBackendKind::Claude.default_base_url(),
                    AiBackendKind::Claude.default_model(),
                );
            }
            UiAction::FocusField(field) => {
                session.active_field = Some(field);
            }
            UiAction::ClearFocusedField => {
                if let Some(field) = session.active_field {
                    clear_field(&mut session, &mut cam_state, field);
                }
            }
            UiAction::StartOAuthLogin => {
                session.config.auth_method = AuthMethod::OAuth;
                if session.config.backend == AiBackendKind::OfflineProcedural {
                    session.config.backend = AiBackendKind::OpenAiCompatible;
                }
                bridge.spawn_oauth_login(session.config.oauth.clone());
            }
            UiAction::ExchangeManualCode => {
                bridge.spawn_manual_pkce_exchange(
                    session.config.oauth.clone(),
                    session.oauth_manual_code.clone(),
                );
            }
            UiAction::ClearOAuthToken => {
                session.config.oauth.access_token.clear();
                session.config.oauth.refresh_token.clear();
                session.oauth_status = "Cleared local OAuth token.".to_string();
            }
            UiAction::SaveAndReturn => {
                session.active_field = None;
                match save_player_config(&session.config) {
                    Ok(path) => {
                        session.oauth_status = format!("Saved to {}", path.display());
                    }
                    Err(err) => {
                        session.oauth_status = format!("Save error: {err}");
                    }
                }
                next_state.set(GameState::Title);
            }
            UiAction::BackToTitle => {
                session.active_field = None;
                cam_state.raised = false;
                next_state.set(GameState::Title);
            }
            UiAction::ToggleLogPanel => {
                log_panel.visible = !log_panel.visible;
            }
            UiAction::CycleLogFilter => {
                log_panel.filter_tier = log_panel.filter_tier.next();
            }
            UiAction::ClearLogs => {
                MaintenanceLogger::global().clear();
            }
            UiAction::TouchToggleSprint => {
                touch.sprint_toggled = !touch.sprint_toggled;
            }
            UiAction::TouchToggleCamera => {
                cam_state.raised = !cam_state.raised;
            }
            UiAction::TouchFireShutter => {
                if !cam_state.raised {
                    cam_state.raised = true;
                } else if let Ok(cam_gtf) = cam_gtf_q.get_single() {
                    let hit = raycast_inspectable(
                        cam_gtf.translation(),
                        cam_gtf.forward().as_vec3(),
                        16.0,
                        &targets_q,
                    );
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
            UiAction::SelectTag(cat) => {
                cam_state.selected_tag = cat;
            }
            UiAction::SubmitJudge => {
                if !cam_state.awaiting_ai_judge {
                    session.active_field = None;
                    let pose = rig_q.get_single().ok().map(|(rig, tf)| {
                        (
                            [tf.translation.x, tf.translation.z],
                            [-rig.yaw.sin(), -rig.yaw.cos()],
                        )
                    });
                    submit_pending_capture(
                        &mut commands,
                        &mut next_state,
                        &mut cam_state,
                        &mut session,
                        &mut toast,
                        &sfx,
                        &bridge,
                        pose,
                    );
                }
            }
            UiAction::CancelJudge => {
                session.active_field = None;
                cam_state.pending_capture = None;
                cam_state.awaiting_ai_judge = false;
                next_state.set(GameState::Playing);
            }
            UiAction::EnterBedroom => {
                clear_dream_world_entities(&mut commands, &dream_entities);
                cam_state.raised = false;
                next_state.set(GameState::Bedroom);
            }
        }
    }
}

fn clear_dream_world_entities(
    commands: &mut Commands,
    entities: &Query<Entity, With<DreamWorldEntity>>,
) {
    for e in entities.iter() {
        commands.entity(e).despawn_recursive();
    }
}

fn apply_api_preset(cfg: &mut PlayerAiConfig, backend: AiBackendKind, base_url: &str, model: &str) {
    cfg.backend = backend;
    cfg.auth_method = AuthMethod::ApiKey;
    cfg.base_url = base_url.to_string();
    cfg.model = model.to_string();
}

fn clear_field(
    session: &mut GameSession,
    cam_state: &mut LucidCameraState,
    field: ActiveTextField,
) {
    match field {
        ActiveTextField::BaseUrl => session.config.base_url.clear(),
        ActiveTextField::Model => session.config.model.clear(),
        ActiveTextField::ApiKey => session.config.api_key.clear(),
        ActiveTextField::OAuthClientId => session.config.oauth.client_id.clear(),
        ActiveTextField::OAuthClientSecret => session.config.oauth.client_secret.clear(),
        ActiveTextField::OAuthAuthUrl => session.config.oauth.auth_url.clear(),
        ActiveTextField::OAuthTokenUrl => session.config.oauth.token_url.clear(),
        ActiveTextField::OAuthScope => session.config.oauth.scope.clear(),
        ActiveTextField::OAuthManualCode => session.oauth_manual_code.clear(),
        ActiveTextField::JudgeReason => cam_state.reason_input.clear(),
    }
}

/// Keep all dynamic HUD bars, viewfinder text, overlays, settings fields, and logs fresh.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_dynamic_ui(
    state: Res<State<GameState>>,
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
    toast: Res<ToastNotice>,
    touch: Res<TouchControls>,
    log_panel: Res<LogPanelState>,
    mut labels: Query<(&DynamicLabel, &mut Text, &mut TextColor)>,
    mut stamina_bar: Query<(&mut Node, &mut BackgroundColor), With<StaminaBarFill>>,
    mut viewfinder: Query<&mut Node, (With<ViewfinderRoot>, Without<StaminaBarFill>)>,
    mut flash: Query<
        &mut BackgroundColor,
        (
            With<ShutterFlashOverlay>,
            Without<StaminaBarFill>,
            Without<BacklashOverlay>,
        ),
    >,
    mut backlash: Query<
        (&mut BackgroundColor, &mut BorderColor),
        (With<BacklashOverlay>, Without<StaminaBarFill>),
    >,
    mut touch_root: Query<
        &mut Node,
        (
            With<TouchHudRoot>,
            Without<StaminaBarFill>,
            Without<ViewfinderRoot>,
            Without<LogOverlayRoot>,
        ),
    >,
    mut log_root: Query<
        &mut Node,
        (
            With<LogOverlayRoot>,
            Without<StaminaBarFill>,
            Without<ViewfinderRoot>,
            Without<TouchHudRoot>,
        ),
    >,
    mut field_borders: Query<(&FieldButtonMarker, &mut BorderColor), Without<BacklashOverlay>>,
    mut tag_bgs: Query<
        (&TagButtonMarker, &mut BackgroundColor),
        (
            Without<StaminaBarFill>,
            Without<ShutterFlashOverlay>,
            Without<BacklashOverlay>,
        ),
    >,
) {
    let current_state = *state.get();

    for (label, mut text, mut color) in &mut labels {
        match *label {
            DynamicLabel::TitleDifficulty => {
                text.0 = format!("DIFFICULTY: {}", session.config.difficulty.label());
            }
            DynamicLabel::TitleLogTier => {
                text.0 = format!("LOG TIER: {}", session.config.log_level.label());
            }
            DynamicLabel::TitleAiStatus => {
                text.0 = format!(
                    "AI Engine: {} | Auth: {} | Cred: {}",
                    session.config.backend.label(),
                    session.config.auth_method.label(),
                    session.config.redacted_credential_summary()
                );
            }
            DynamicLabel::SettingsBackend => {
                text.0 = format!("Backend: {}", session.config.backend.label());
            }
            DynamicLabel::SettingsAuthMethod => {
                text.0 = format!("Auth: {}", session.config.auth_method.label());
            }
            DynamicLabel::SettingsVision => {
                text.0 = if session.config.vision_enabled {
                    "Vision PNG: ON".to_string()
                } else {
                    "Vision PNG: OFF".to_string()
                };
            }
            DynamicLabel::SettingsOAuthPreset => {
                text.0 = format!("OAuth Preset: {}", session.config.oauth.preset.label());
            }
            DynamicLabel::SettingsOAuthStatus => {
                let tok = if session.config.oauth.access_token.is_empty() {
                    "no token".to_string()
                } else {
                    format!(
                        "token={}",
                        redact_secret(&session.config.oauth.access_token)
                    )
                };
                if let Some((url, code)) = &session.oauth_device_prompt {
                    text.0 = format!(
                        "{} | CODE: {} @ {} ({})",
                        session.oauth_status, code, url, tok
                    );
                } else {
                    text.0 = format!("{} ({})", session.oauth_status, tok);
                }
            }
            DynamicLabel::FieldText(f) => {
                let focused = session.active_field == Some(f);
                let val = field_display_value(&session, &cam_state, f, focused);
                text.0 = if focused { format!("{val}_") } else { val };
            }
            DynamicLabel::HudStats => {
                if current_state == GameState::Bedroom {
                    text.0 = if session.progress.sixth_flaw_found {
                        "REALITY BEDROOM | FLAW #6 RECORDED".to_string()
                    } else {
                        "REALITY BEDROOM — RAISE CAMERA TO INSPECT".to_string()
                    };
                } else {
                    text.0 = format!(
                        "FLAWS: {}/{} | ASSIMILATION: {:.0}% | ROOM ({}, {})",
                        session.progress.flaw_count(),
                        TARGET_FLAWS,
                        session.progress.assimilation,
                        session.current_chunk.x,
                        session.current_chunk.z
                    );
                }
            }
            DynamicLabel::HudStaminaText => {
                let status = if session.stamina.exhausted {
                    "EXHAUSTED — REST TO RECOVER"
                } else if session.stamina.current < 25.0 {
                    "FATIGUED"
                } else {
                    "STEADY"
                };
                text.0 = format!(
                    "STAMINA {:.0}% | {:.0} BPM | {}",
                    session.stamina.current, session.stamina.heart_rate_bpm, status
                );
                color.0 = if session.stamina.exhausted {
                    Color::srgb(1.0, 0.35, 0.35)
                } else if session.stamina.current < 25.0 {
                    Color::srgb(1.0, 0.78, 0.34)
                } else {
                    Color::srgb(0.64, 0.92, 0.96)
                };
            }
            DynamicLabel::HudAmbient => {
                text.0 = if current_state == GameState::Bedroom {
                    "Quiet morning sun warms the wooden floor.".to_string()
                } else {
                    session.current_ambient.clone()
                };
            }
            DynamicLabel::HudToast => {
                if toast.timer > 0.0 {
                    text.0 = toast.text.clone();
                    color.0 = toast.color;
                } else {
                    text.0.clear();
                }
            }
            DynamicLabel::ViewfinderTarget => {
                text.0 = cam_state.scanned_label.clone();
            }
            DynamicLabel::ViewfinderSign => {
                text.0 = cam_state.scanned_sign_text.clone().unwrap_or_default();
            }
            DynamicLabel::JudgeStatus => {
                text.0 = if cam_state.awaiting_ai_judge {
                    "Consulting external AI Dream Judge...".to_string()
                } else if cam_state.awaiting_screenshot {
                    "Encoding viewfinder PNG for Vision AI...".to_string()
                } else {
                    "Select an anomaly tag or type a custom reason, then Submit.".to_string()
                };
            }
            DynamicLabel::JudgeReasonText => {
                let focused = session.active_field == Some(ActiveTextField::JudgeReason);
                text.0 = if focused {
                    format!("{}_", cam_state.reason_input)
                } else if cam_state.reason_input.is_empty() {
                    "(click here to type custom flaw reason)".to_string()
                } else {
                    cam_state.reason_input.clone()
                };
            }
            DynamicLabel::BedroomEpilogue => {
                text.0 = if session.progress.sixth_flaw_found {
                    "FLAW #6 LOGGED — ARE YOU SURE YOU WOKE UP?".to_string()
                } else {
                    String::new()
                };
            }
            DynamicLabel::LogHeader => {
                let path = MaintenanceLogger::global()
                    .log_file_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "RAM only".to_string());
                text.0 = format!("LOGS [{}] | {}", log_panel.filter_tier.label(), path);
            }
            DynamicLabel::LogBody => {
                if log_panel.visible {
                    let entries = MaintenanceLogger::global().snapshot(log_panel.filter_tier, 18);
                    text.0 = if entries.is_empty() {
                        "(no entries matching selected tier)".to_string()
                    } else {
                        entries
                            .iter()
                            .map(|e| e.format_line())
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                }
            }
            DynamicLabel::TouchSprintText => {
                text.0 = if touch.sprint_toggled {
                    "SPRINT: ON".to_string()
                } else {
                    "SPRINT: OFF".to_string()
                };
            }
            DynamicLabel::TouchCameraText => {
                text.0 = if cam_state.raised {
                    "CAMERA: UP".to_string()
                } else {
                    "CAMERA: DOWN".to_string()
                };
            }
        }
    }

    if let Ok((mut bar_node, mut bar_bg)) = stamina_bar.get_single_mut() {
        bar_node.width = Val::Percent(session.stamina.current.clamp(0.0, 100.0));
        bar_bg.0 = if session.stamina.exhausted {
            Color::srgb(0.95, 0.24, 0.26)
        } else if session.stamina.current < 25.0 {
            Color::srgb(0.96, 0.68, 0.22)
        } else {
            Color::srgb(0.30, 0.88, 0.84)
        };
    }

    if let Ok(mut vf) = viewfinder.get_single_mut() {
        vf.display = if cam_state.raised {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Ok(mut flash_bg) = flash.get_single_mut() {
        let alpha = (cam_state.flash_timer / 0.28).clamp(0.0, 1.0) * 0.85;
        flash_bg.0 = Color::srgba(1.0, 1.0, 1.0, alpha);
    }

    if let Ok((mut bg, mut border)) = backlash.get_single_mut() {
        let pulse = (session.progress.backlash_timer / 2.6).clamp(0.0, 1.0);
        let assim_edge = (session.progress.assimilation / 100.0).clamp(0.0, 1.0) * 0.25;
        bg.0 = Color::srgba(0.65, 0.05, 0.10, pulse * 0.26);
        border.0 = Color::srgba(0.95, 0.14, 0.20, (pulse * 0.8 + assim_edge).min(0.9));
    }

    if let Ok(mut tr) = touch_root.get_single_mut() {
        tr.display = if touch.show_touch_hud {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Ok(mut lr) = log_root.get_single_mut() {
        lr.display = if log_panel.visible {
            Display::Flex
        } else {
            Display::None
        };
    }

    for (marker, mut border) in &mut field_borders {
        border.0 = if session.active_field == Some(marker.0) {
            Color::srgb(0.40, 0.96, 0.90)
        } else {
            Color::srgba(0.45, 0.60, 0.68, 0.45)
        };
    }

    for (marker, mut bg) in &mut tag_bgs {
        bg.0 = if cam_state.selected_tag == marker.0 {
            Color::srgb(0.18, 0.56, 0.64)
        } else {
            Color::srgb(0.14, 0.24, 0.30)
        };
    }
}

fn field_display_value(
    session: &GameSession,
    cam_state: &LucidCameraState,
    field: ActiveTextField,
    focused: bool,
) -> String {
    match field {
        ActiveTextField::BaseUrl => session.config.base_url.clone(),
        ActiveTextField::Model => session.config.model.clone(),
        ActiveTextField::ApiKey => {
            if focused {
                session.config.api_key.clone()
            } else {
                redact_secret(&session.config.api_key)
            }
        }
        ActiveTextField::OAuthClientId => session.config.oauth.client_id.clone(),
        ActiveTextField::OAuthClientSecret => {
            if focused {
                session.config.oauth.client_secret.clone()
            } else {
                redact_secret(&session.config.oauth.client_secret)
            }
        }
        ActiveTextField::OAuthAuthUrl => session.config.oauth.auth_url.clone(),
        ActiveTextField::OAuthTokenUrl => session.config.oauth.token_url.clone(),
        ActiveTextField::OAuthScope => session.config.oauth.scope.clone(),
        ActiveTextField::OAuthManualCode => session.oauth_manual_code.clone(),
        ActiveTextField::JudgeReason => cam_state.reason_input.clone(),
    }
}
