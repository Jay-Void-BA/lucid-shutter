use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use bevy::window::{CursorGrabMode, Ime, PrimaryWindow};
use dream_core::auth::{
    save_player_config, save_subject_archive, AiBackendKind, AuthMethod, PlayerAiConfig,
};
use dream_core::blueprint::ChunkCoord;
use dream_core::director::ChunkLifecycle;
use dream_core::flaw::FlawCategory;
use dream_core::logging::{log_event, redact_secret, LogLevel, MaintenanceLogger};
use dream_core::narrative::{act_title, quick_rebuttals, EndingKind, Language, SubjectArchive};
use dream_core::TARGET_FLAWS;

use crate::app_state::{
    ActiveTextField, CommsOverlayState, GameSession, GameState, LogPanelState, LucidCameraState,
    SettingsTab, ToastNotice, TouchControls, TouchZoneKind,
};
use crate::audio::ProceduralSfx;
use crate::camera_tool::{prop_kind_localized, submit_pending_capture};
use crate::font::UiFont;
use crate::player::{reset_player_transform, MainCamera, PlayerRig, TouchZoneMarker};
use crate::runtime_bridge::RuntimeBridge;
use crate::world_render::DreamWorldEntity;

/// All clickable button actions across Title, 3-Tab Settings, HUD, Comms, Judging, Endings & Logs.
#[derive(Component, Clone, Copy)]
pub enum UiAction {
    StartDream,
    CycleDifficulty,
    OpenSettings,
    ToggleLanguage,
    CycleLogTier,
    SelectSettingsTab(SettingsTab),
    CycleBackend,
    ToggleAuthMethod,
    ToggleVision,
    CycleOAuthPreset,
    PresetOpenAi,
    PresetOpenRouter,
    PresetOllama,
    PresetGemini,
    PresetClaude,
    ToggleTouchScheme,
    ToggleLeftHanded,
    ToggleForceTouchHud,
    AdjustTouchScale(i8),
    AdjustTouchSens(i8),
    AdjustMouseSens(i8),
    ResetArchive,
    FocusField(ActiveTextField),
    ClearFocusedField,
    ToggleVirtualKb,
    VirtualShift,
    VirtualKey(char),
    VirtualBackspace,
    VirtualDone,
    StartOAuthLogin,
    ExchangeManualCode,
    ClearOAuthToken,
    SaveAndReturn,
    BackToTitle,
    ToggleLogPanel,
    CycleLogFilter,
    ClearLogs,
    ToggleCommsOverlay,
    HudToggleComms,
    HudToggleLog,
    HudBackToTitle,
    SendTalkBack,
    SendQuickRebuttal(usize),
    SelectTag(FlawCategory),
    SubmitJudge,
    CancelJudge,
    EnterBedroom,
    DreamAgain,
    CommitArchiveAndRestart,
    CommitAdminAndWake,
}

/// Identifies dynamic text labels refreshed with dirty-checking each frame.
#[derive(Component, Clone, Copy)]
pub enum DynamicLabel {
    TitleDifficulty,
    TitleLogTier,
    TitleLanguage,
    TitleAiStatus,
    SettingsBackend,
    SettingsAuthMethod,
    SettingsVision,
    SettingsOAuthPreset,
    SettingsOAuthStatus,
    SettingsTouchScheme,
    SettingsLeftHanded,
    SettingsForceTouch,
    SettingsTouchScale,
    SettingsTouchSens,
    SettingsMouseSens,
    SettingsLanguage,
    SettingsArchiveInfo,
    FieldText(ActiveTextField),
    HudActAndStats,
    HudStaminaText,
    HudAmbient,
    HudToast,
    IntercomHeader,
    IntercomBody,
    ViewfinderTarget,
    ViewfinderSign,
    JudgeStatus,
    JudgeReasonText,
    CommsHeader,
    CommsAriaLast,
    CommsDraftText,
    CommsSendBtn,
    CommsCloseBtn,
    QuickRebuttal(usize),
    EndingNoteText,
    AwakeningLiveFeed,
    LogHeader,
    LogBody,
    LogTierBtn,
    LogClearBtn,
    TouchSprintText,
    TouchCameraText,
    VirtualKbKey(char),
    VirtualShiftBtn,
}

#[derive(Component)]
pub struct StaminaBarFill;

#[derive(Component)]
pub struct InstabilityBarFill;

#[derive(Component)]
pub struct IntercomBannerRoot;

#[derive(Component)]
pub struct ViewfinderRoot;

#[derive(Component)]
pub struct ViewfinderReticleRoot;

#[derive(Component)]
pub struct CrosshairRoot;

#[derive(Component)]
pub struct ToastBannerRoot;

#[derive(Component)]
pub struct ShutterFlashOverlay;

#[derive(Component)]
pub struct BacklashOverlay;

#[derive(Component)]
pub struct TouchHudRoot;

#[derive(Component)]
pub struct JoystickKnob;

#[derive(Component)]
pub struct LogOverlayRoot;

#[derive(Component)]
pub struct CommsOverlayRoot;

#[derive(Component)]
pub struct VirtualKbRoot;

#[derive(Component)]
pub struct BedroomEpilogueCard;

/// Modal backdrop containers that automatically top-align when `[KB]` opens so inputs stay visible!
#[derive(Component)]
pub struct KbShiftableContainer;

#[derive(Component)]
pub struct FieldButtonMarker(pub ActiveTextField);

#[derive(Component)]
pub struct SettingsTabContent;

fn tr<'a>(lang: Language, zh: &'a str, en: &'a str) -> &'a str {
    match lang {
        Language::Chinese => zh,
        Language::English => en,
    }
}

fn shifted_virtual_key(ch: char) -> char {
    match ch {
        'a'..='z' => ch.to_ascii_uppercase(),
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '=',
        '_' => '+',
        ':' => '?',
        '/' => '\\',
        '.' => ',',
        '@' => '~',
        '?' => ';',
        '=' => '[',
        '&' => ']',
        '%' => '{',
        ';' => '}',
        _ => ch,
    }
}

fn set_text_if_changed(text: &mut Text, next: &str) {
    if text.0 != next {
        text.0.clear();
        text.0.push_str(next);
    }
}

fn set_display_if_changed(node: &mut Node, next: Display) {
    if node.display != next {
        node.display = next;
    }
}

fn set_color_if_changed(dst: &mut Color, next: Color) {
    if *dst != next {
        *dst = next;
    }
}

fn spawn_btn(
    parent: &mut ChildBuilder,
    font: &UiFont,
    label: &str,
    action: UiAction,
    bg: Color,
    size: f32,
    dynamic: Option<DynamicLabel>,
) -> Entity {
    let mut ent = parent.spawn((
        Button,
        action,
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.5)),
            margin: UiRect::all(Val::Px(2.5)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.2)),
            ..default()
        },
        BackgroundColor(bg),
        BorderColor(Color::srgba(0.76, 0.90, 0.94, 0.35)),
    ));
    ent.with_children(|p| {
        let mut t = p.spawn((
            Text::new(label),
            font.style(size),
            TextColor(Color::srgb(0.95, 0.98, 0.99)),
        ));
        if let Some(d) = dynamic {
            t.insert(d);
        }
    });
    ent.id()
}

fn spawn_hud_top_btn(
    parent: &mut ChildBuilder,
    font: &UiFont,
    label: &str,
    action: UiAction,
    bg: Color,
    zone: TouchZoneKind,
) {
    parent
        .spawn((
            Button,
            action,
            TouchZoneMarker(zone),
            Node {
                padding: UiRect::axes(Val::Px(11.0), Val::Px(6.0)),
                margin: UiRect::all(Val::Px(2.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.2)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor(Color::srgba(0.76, 0.90, 0.94, 0.35)),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(label),
                font.style(12.5),
                TextColor(Color::srgb(0.95, 0.98, 0.99)),
            ));
        });
}

fn spawn_field_row(parent: &mut ChildBuilder, font: &UiFont, title: &str, field: ActiveTextField) {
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
                font.style(13.0),
                TextColor(Color::srgb(0.76, 0.86, 0.90)),
                Node {
                    width: Val::Px(148.0),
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
                    font.style(13.0),
                    TextColor(Color::srgb(0.92, 0.98, 1.0)),
                    DynamicLabel::FieldText(field),
                ));
            });
        });
}

/// Automatically scale the Bevy UI canvas across narrow phones, tablets, and 4K displays
/// while safely skipping transient 0x0 Android pause/rotation frames.
pub fn sync_responsive_ui_scale(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut ui_scale: ResMut<UiScale>,
) {
    let Ok(win) = windows.get_single() else {
        return;
    };
    let h = win.height();
    let w = win.width();
    if w < 100.0 || h < 100.0 {
        return;
    }
    let target = (h / 720.0).min(w / 1180.0).clamp(0.32, 1.30);
    if (ui_scale.0 - target).abs() > 0.01 {
        ui_scale.0 = target;
    }
}

/// Trigger OS IME (desktop Pinyin + iOS/Android soft keyboard) cleanly when a text field focuses
/// or is re-tapped (`ime_request_nonce`), hiding native IME whenever the built-in `[KB]` opens!
pub fn sync_mobile_ime(
    mut session: ResMut<GameSession>,
    mut cam_state: ResMut<LucidCameraState>,
    mut comms: ResMut<CommsOverlayState>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let kb_toggled = session.show_virtual_kb != session.prev_show_virtual_kb;
    let focus_changed = session.active_field != session.prev_active_field
        || session.ime_request_nonce != session.prev_ime_nonce
        || kb_toggled;
    let want_os_ime = session.active_field.is_some() && !session.show_virtual_kb;

    if focus_changed {
        session.prev_active_field = session.active_field;
        session.prev_ime_nonce = session.ime_request_nonce;
        session.prev_show_virtual_kb = session.show_virtual_kb;
        session.ime_preedit.clear();

        if let Ok(mut win) = windows.get_single_mut() {
            win.ime_enabled = want_os_ime;
            if want_os_ime {
                win.ime_position = Vec2::new(win.width() * 0.5, win.height() * 0.45);
            }
        }

        #[cfg(target_os = "android")]
        {
            if let Some(app) = bevy::window::ANDROID_APP.get() {
                if want_os_ime {
                    if let Some(field) = session.active_field {
                        let cur_text =
                            active_field_mut(&mut session, &mut cam_state, &mut comms, field)
                                .clone();
                        let mut st = app.text_input_state();
                        let end = cur_text.len();
                        st.text = cur_text.clone();
                        st.selection.start = end;
                        st.selection.end = end;
                        st.compose_region = None;
                        app.set_text_input_state(st);
                        session.android_ime_prev_text = cur_text;
                        app.show_soft_input(false);
                    }
                } else {
                    session.android_ime_prev_text.clear();
                    app.hide_soft_input(false);
                }
            }
        }
    }

    // Two-way sync with Android GameActivity GameTextInput buffer (only while native IME owns input!)
    #[cfg(target_os = "android")]
    {
        if want_os_ime {
            if let (Some(field), Some(app)) =
                (session.active_field, bevy::window::ANDROID_APP.get())
            {
                let st = app.text_input_state();
                if st.text != session.android_ime_prev_text {
                    let sanitized: String = st
                        .text
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(300)
                        .collect();
                    *active_field_mut(&mut session, &mut cam_state, &mut comms, field) =
                        sanitized.clone();
                    if sanitized != st.text {
                        let mut cleaned = st;
                        let end = sanitized.len();
                        cleaned.text = sanitized.clone();
                        cleaned.selection.start = end;
                        cleaned.selection.end = end;
                        cleaned.compose_region = None;
                        app.set_text_input_state(cleaned);
                    }
                    session.android_ime_prev_text = sanitized;
                } else {
                    let cur =
                        active_field_mut(&mut session, &mut cam_state, &mut comms, field).clone();
                    if cur != session.android_ime_prev_text {
                        let mut updated = st;
                        let end = cur.len();
                        updated.text = cur.clone();
                        updated.selection.start = end;
                        updated.selection.end = end;
                        updated.compose_region = None;
                        app.set_text_input_state(updated);
                        session.android_ime_prev_text = cur;
                    }
                }
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    let _ = (&mut cam_state, &mut comms);
}

/// Spawn persistent overlays once on startup: Tiered Log Panel, A.R.I.A. Comms Reply Modal,
/// and the Built-in Mobile Fallback Touch Keyboard (`[KB]` with SHIFT + full URL/API symbols).
pub fn setup_persistent_overlays(
    mut commands: Commands,
    font: Res<UiFont>,
    session: Res<GameSession>,
) {
    let lang = session.config.language;

    // 1) Maintenance Log Overlay (`F3` or top-center `LOG`)
    commands
        .spawn((
            LogOverlayRoot,
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(54.0),
                width: Val::Px(540.0),
                max_width: Val::Percent(92.0),
                max_height: Val::Percent(76.0),
                overflow: Overflow::clip(),
                padding: UiRect::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.94)),
            BorderColor(Color::srgb(0.32, 0.68, 0.78)),
            GlobalZIndex(85),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(6.0)),
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn((
                        Text::new("LOGS [INFO]"),
                        font.style(14.0),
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
                            &font,
                            tr(lang, "级别", "TIER"),
                            UiAction::CycleLogFilter,
                            Color::srgb(0.14, 0.28, 0.34),
                            13.0,
                            Some(DynamicLabel::LogTierBtn),
                        );
                        spawn_btn(
                            btns,
                            &font,
                            tr(lang, "清空", "CLEAR"),
                            UiAction::ClearLogs,
                            Color::srgb(0.32, 0.16, 0.18),
                            13.0,
                            Some(DynamicLabel::LogClearBtn),
                        );
                        spawn_btn(
                            btns,
                            &font,
                            "X",
                            UiAction::ToggleLogPanel,
                            Color::srgb(0.20, 0.22, 0.26),
                            13.0,
                            None,
                        );
                    });
                });
            panel.spawn((
                Text::new(""),
                font.style(12.0),
                TextColor(Color::srgb(0.84, 0.90, 0.92)),
                DynamicLabel::LogBody,
            ));
        });

    // 2) A.R.I.A. Intercom Talk-Back Overlay (`T` or `COMMS`)
    commands
        .spawn((
            CommsOverlayRoot,
            KbShiftableContainer,
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.72)),
            GlobalZIndex(75),
        ))
        .with_children(|bg| {
            bg.spawn((
                Node {
                    width: Val::Px(680.0),
                    max_width: Val::Percent(94.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(7.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.09, 0.13, 0.96)),
                BorderColor(Color::srgb(0.42, 0.88, 0.94)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("SOMNA-LABS INTERCOM — A.R.I.A."),
                    font.style(18.0),
                    TextColor(Color::srgb(0.55, 0.94, 1.0)),
                    DynamicLabel::CommsHeader,
                ));
                card.spawn((
                    Text::new(""),
                    font.style(14.0),
                    TextColor(Color::srgb(0.92, 0.96, 0.98)),
                    DynamicLabel::CommsAriaLast,
                ));
                // 3 One-Tap Contextual Quick Rebuttal Chips (effortless on mobile!)
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    width: Val::Percent(100.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|chips| {
                    for idx in 0..3 {
                        spawn_btn(
                            chips,
                            &font,
                            "",
                            UiAction::SendQuickRebuttal(idx),
                            Color::srgb(0.14, 0.22, 0.30),
                            13.0,
                            Some(DynamicLabel::QuickRebuttal(idx)),
                        );
                    }
                });
                // Custom Reply Box
                card.spawn((
                    Button,
                    UiAction::FocusField(ActiveTextField::TalkBackInput),
                    FieldButtonMarker(ActiveTextField::TalkBackInput),
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(36.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.95)),
                    BorderColor(Color::srgba(0.50, 0.78, 0.88, 0.55)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(""),
                        font.style(14.0),
                        TextColor(Color::srgb(0.94, 0.98, 1.0)),
                        DynamicLabel::CommsDraftText,
                    ));
                });
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        &font,
                        tr(lang, "发送回怼", "SEND REPLY"),
                        UiAction::SendTalkBack,
                        Color::srgb(0.14, 0.50, 0.44),
                        14.0,
                        Some(DynamicLabel::CommsSendBtn),
                    );
                    spawn_btn(
                        row,
                        &font,
                        "KB",
                        UiAction::ToggleVirtualKb,
                        Color::srgb(0.20, 0.28, 0.38),
                        14.0,
                        None,
                    );
                    spawn_btn(
                        row,
                        &font,
                        tr(lang, "关闭", "CLOSE"),
                        UiAction::ToggleCommsOverlay,
                        Color::srgb(0.28, 0.20, 0.24),
                        14.0,
                        Some(DynamicLabel::CommsCloseBtn),
                    );
                });
            });
        });

    // 3) Built-in Fallback Touch Keyboard (guaranteed full URL/API-key input on ANY ROM!)
    commands
        .spawn((
            VirtualKbRoot,
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(6.0),
                left: Val::Percent(4.0),
                width: Val::Percent(92.0),
                padding: UiRect::all(Val::Px(7.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(3.0),
                display: Display::None,
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.97)),
            BorderColor(Color::srgb(0.45, 0.86, 0.92)),
            GlobalZIndex(95),
        ))
        .with_children(|kb| {
            let rows = [
                "1234567890-_",
                "qwertyuiop:/",
                "asdfghjkl.@?",
                "zxcvbnm=&%;",
            ];
            for row_chars in rows {
                kb.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|r| {
                    for ch in row_chars.chars() {
                        spawn_btn(
                            r,
                            &font,
                            &ch.to_string(),
                            UiAction::VirtualKey(ch),
                            Color::srgb(0.15, 0.20, 0.26),
                            13.5,
                            Some(DynamicLabel::VirtualKbKey(ch)),
                        );
                    }
                });
            }
            kb.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|r| {
                spawn_btn(
                    r,
                    &font,
                    "SHIFT",
                    UiAction::VirtualShift,
                    Color::srgb(0.22, 0.28, 0.36),
                    13.0,
                    Some(DynamicLabel::VirtualShiftBtn),
                );
                spawn_btn(
                    r,
                    &font,
                    "SPACE",
                    UiAction::VirtualKey(' '),
                    Color::srgb(0.18, 0.26, 0.32),
                    13.0,
                    None,
                );
                spawn_btn(
                    r,
                    &font,
                    "DEL",
                    UiAction::VirtualBackspace,
                    Color::srgb(0.38, 0.18, 0.20),
                    13.0,
                    None,
                );
                spawn_btn(
                    r,
                    &font,
                    "DONE",
                    UiAction::VirtualDone,
                    Color::srgb(0.14, 0.48, 0.42),
                    13.0,
                    None,
                );
            });
        });
}

pub fn spawn_title_ui(mut commands: Commands, font: Res<UiFont>, session: Res<GameSession>) {
    build_title_ui(&mut commands, &font, &session);
}

fn build_title_ui(commands: &mut Commands, font: &UiFont, session: &GameSession) {
    let lang = session.config.language;
    let subj = session.archive.next_subject_number;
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
            BackgroundColor(Color::srgba(0.05, 0.08, 0.11, 0.58)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(600.0),
                    max_width: Val::Percent(94.0),
                    padding: UiRect::all(Val::Px(22.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.11, 0.15, 0.90)),
                BorderColor(Color::srgba(0.55, 0.85, 0.92, 0.55)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(tr(lang, "清醒快门  LUCID SHUTTER", "LUCID SHUTTER")),
                    font.style(36.0),
                    TextColor(Color::srgb(0.88, 0.97, 1.0)),
                ));
                card.spawn((
                    Text::new(tr(
                        lang,
                        "SOMNA-LABS 梦境校准实验设施  |  A.R.I.A. 在线监管中",
                        "SOMNA-LABS Dream Calibration Facility  |  A.R.I.A. Online",
                    )),
                    font.style(14.0),
                    TextColor(Color::srgb(0.68, 0.86, 0.90)),
                ));
                card.spawn((
                    Text::new(format!(
                        "{} #{subj:03}  |  AI: {}  |  {}",
                        tr(lang, "受试者", "Subject"),
                        session.config.backend.label(),
                        session.config.redacted_credential_summary()
                    )),
                    font.style(13.0),
                    TextColor(Color::srgb(0.52, 0.88, 0.78)),
                    DynamicLabel::TitleAiStatus,
                ));

                spawn_btn(
                    card,
                    font,
                    tr(lang, "进入梦境校准舱", "ENTER DREAM CALIBRATION"),
                    UiAction::StartDream,
                    Color::srgb(0.14, 0.50, 0.56),
                    17.0,
                    None,
                );

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        font,
                        &format!("DIFFICULTY: {}", session.config.difficulty.label()),
                        UiAction::CycleDifficulty,
                        Color::srgb(0.16, 0.24, 0.30),
                        14.0,
                        Some(DynamicLabel::TitleDifficulty),
                    );
                    spawn_btn(
                        row,
                        font,
                        &format!("LANG: {}", lang.label()),
                        UiAction::ToggleLanguage,
                        Color::srgb(0.18, 0.28, 0.36),
                        14.0,
                        Some(DynamicLabel::TitleLanguage),
                    );
                });

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        font,
                        tr(lang, "设置：AI / 触控 / 操控", "SETTINGS: AI / TOUCH / GAME"),
                        UiAction::OpenSettings,
                        Color::srgb(0.16, 0.26, 0.34),
                        14.0,
                        None,
                    );
                    spawn_btn(
                        row,
                        font,
                        &format!("LOG: {}", session.config.log_level.label()),
                        UiAction::CycleLogTier,
                        Color::srgb(0.14, 0.20, 0.26),
                        14.0,
                        Some(DynamicLabel::TitleLogTier),
                    );
                    spawn_btn(
                        row,
                        font,
                        "LOGS (F3)",
                        UiAction::ToggleLogPanel,
                        Color::srgb(0.12, 0.16, 0.22),
                        14.0,
                        None,
                    );
                });

                card.spawn((
                    Text::new(tr(
                        lang,
                        "WASD 移动 | Shift 冲刺(体力) | 右键/Q 相机 | 左键/Space 快门 | T 回怼 A.R.I.A. | F3 日志",
                        "WASD Move | Shift Sprint | Right-Click/Q Camera | Left-Click/Space Snap | T Reply | F3 Logs",
                    )),
                    font.style(12.0),
                    TextColor(Color::srgb(0.62, 0.74, 0.78)),
                ));
            });
        });
}

/// Clean 3-tab Minecraft-Bedrock-style Settings Screen with isolated draft editing!
pub fn spawn_settings_ui(mut commands: Commands, font: Res<UiFont>, session: Res<GameSession>) {
    build_settings_ui(&mut commands, &font, &session);
}

fn build_settings_ui(commands: &mut Commands, font: &UiFont, session: &GameSession) {
    let cfg = session.editing_config();
    let lang = cfg.language;
    let tab = session.settings_tab;
    commands
        .spawn((
            StateScoped(GameState::Settings),
            KbShiftableContainer,
            FocusPolicy::Block,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.82)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(820.0),
                    max_width: Val::Percent(96.0),
                    padding: UiRect::all(Val::Px(15.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.96)),
                BorderColor(Color::srgba(0.45, 0.82, 0.90, 0.55)),
            ))
            .with_children(|card| {
                // Header + Tab Bar
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|tabs| {
                        let tab_bg = |active: bool| {
                            if active {
                                Color::srgb(0.16, 0.50, 0.58)
                            } else {
                                Color::srgb(0.14, 0.20, 0.26)
                            }
                        };
                        spawn_btn(
                            tabs,
                            font,
                            tr(lang, "1. AI 与鉴权", "1. AI & Auth"),
                            UiAction::SelectSettingsTab(SettingsTab::AiAndAuth),
                            tab_bg(tab == SettingsTab::AiAndAuth),
                            14.0,
                            None,
                        );
                        spawn_btn(
                            tabs,
                            font,
                            tr(lang, "2. 触控与操控", "2. Controls & Touch"),
                            UiAction::SelectSettingsTab(SettingsTab::ControlsAndTouch),
                            tab_bg(tab == SettingsTab::ControlsAndTouch),
                            14.0,
                            None,
                        );
                        spawn_btn(
                            tabs,
                            font,
                            tr(lang, "3. 游戏与归档", "3. Game & Archive"),
                            UiAction::SelectSettingsTab(SettingsTab::GameAndLogs),
                            tab_bg(tab == SettingsTab::GameAndLogs),
                            14.0,
                            None,
                        );
                    });

                    spawn_btn(
                        bar,
                        font,
                        &format!("LANG: {}", lang.label()),
                        UiAction::ToggleLanguage,
                        Color::srgb(0.18, 0.30, 0.40),
                        13.0,
                        Some(DynamicLabel::SettingsLanguage),
                    );
                });

                // Active Tab Body
                card.spawn((
                    SettingsTabContent,
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: Val::Percent(100.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|body| match tab {
                    SettingsTab::AiAndAuth => spawn_settings_tab_ai(body, font, session),
                    SettingsTab::ControlsAndTouch => {
                        spawn_settings_tab_controls(body, font, session)
                    }
                    SettingsTab::GameAndLogs => spawn_settings_tab_game(body, font, session),
                });

                // Footer action bar
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|left| {
                        if tab == SettingsTab::AiAndAuth {
                            spawn_btn(
                                left,
                                font,
                                "KB",
                                UiAction::ToggleVirtualKb,
                                Color::srgb(0.18, 0.28, 0.38),
                                13.0,
                                None,
                            );
                            spawn_btn(
                                left,
                                font,
                                tr(lang, "清空当前框", "CLEAR FIELD"),
                                UiAction::ClearFocusedField,
                                Color::srgb(0.28, 0.20, 0.22),
                                13.0,
                                None,
                            );
                        }
                    });
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|right| {
                        spawn_btn(
                            right,
                            font,
                            tr(lang, "保存并返回", "SAVE & BACK"),
                            UiAction::SaveAndReturn,
                            Color::srgb(0.14, 0.48, 0.56),
                            14.0,
                            None,
                        );
                        spawn_btn(
                            right,
                            font,
                            tr(lang, "取消", "CANCEL"),
                            UiAction::BackToTitle,
                            Color::srgb(0.22, 0.24, 0.28),
                            14.0,
                            None,
                        );
                    });
                });
            });
        });
}

fn spawn_settings_tab_ai(body: &mut ChildBuilder, font: &UiFont, session: &GameSession) {
    let cfg = session.editing_config();
    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        ..default()
    })
    .with_children(|row| {
        spawn_btn(
            row,
            font,
            &format!("Backend: {}", cfg.backend.label()),
            UiAction::CycleBackend,
            Color::srgb(0.16, 0.34, 0.42),
            13.0,
            Some(DynamicLabel::SettingsBackend),
        );
        spawn_btn(
            row,
            font,
            &format!("Auth: {}", cfg.auth_method.label()),
            UiAction::ToggleAuthMethod,
            Color::srgb(0.18, 0.28, 0.38),
            13.0,
            Some(DynamicLabel::SettingsAuthMethod),
        );
        spawn_btn(
            row,
            font,
            if cfg.vision_enabled {
                "Vision: ON"
            } else {
                "Vision: OFF"
            },
            UiAction::ToggleVision,
            Color::srgb(0.18, 0.26, 0.32),
            13.0,
            Some(DynamicLabel::SettingsVision),
        );
    });

    if cfg.auth_method == AuthMethod::ApiKey {
        body.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            for (lbl, act) in [
                ("OpenAI", UiAction::PresetOpenAi),
                ("OpenRouter", UiAction::PresetOpenRouter),
                ("Ollama Local", UiAction::PresetOllama),
                ("Gemini", UiAction::PresetGemini),
                ("Claude", UiAction::PresetClaude),
            ] {
                spawn_btn(
                    row,
                    font,
                    lbl,
                    act,
                    Color::srgb(0.14, 0.22, 0.26),
                    13.0,
                    None,
                );
            }
        });
        spawn_field_row(body, font, "Base URL:", ActiveTextField::BaseUrl);
        spawn_field_row(body, font, "Model Name:", ActiveTextField::Model);
        spawn_field_row(body, font, "API Key:", ActiveTextField::ApiKey);
    } else {
        body.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            spawn_btn(
                row,
                font,
                &format!("Preset: {}", cfg.oauth.preset.label()),
                UiAction::CycleOAuthPreset,
                Color::srgb(0.22, 0.30, 0.44),
                13.0,
                Some(DynamicLabel::SettingsOAuthPreset),
            );
            spawn_btn(
                row,
                font,
                "START OAUTH",
                UiAction::StartOAuthLogin,
                Color::srgb(0.14, 0.46, 0.38),
                13.0,
                None,
            );
            spawn_btn(
                row,
                font,
                "EXCHANGE CODE",
                UiAction::ExchangeManualCode,
                Color::srgb(0.20, 0.36, 0.44),
                13.0,
                None,
            );
            spawn_btn(
                row,
                font,
                "CLEAR TOKEN",
                UiAction::ClearOAuthToken,
                Color::srgb(0.38, 0.18, 0.20),
                13.0,
                None,
            );
        });
        spawn_field_row(body, font, "Client ID:", ActiveTextField::OAuthClientId);
        spawn_field_row(
            body,
            font,
            "Secret (opt):",
            ActiveTextField::OAuthClientSecret,
        );
        spawn_field_row(body, font, "Auth URL:", ActiveTextField::OAuthAuthUrl);
        spawn_field_row(body, font, "Token URL:", ActiveTextField::OAuthTokenUrl);
        spawn_field_row(body, font, "Manual Code:", ActiveTextField::OAuthManualCode);
    }

    body.spawn((
        Text::new(session.oauth_status.clone()),
        font.style(12.5),
        TextColor(Color::srgb(0.95, 0.88, 0.56)),
        DynamicLabel::SettingsOAuthStatus,
    ));
}

fn spawn_settings_tab_controls(body: &mut ChildBuilder, font: &UiFont, session: &GameSession) {
    let cfg = session.editing_config();
    let lang = cfg.language;
    body.spawn((
        Text::new(tr(
            lang,
            "多指触控操控设置（支持移动 + 划屏转视角 + 按键同时操作）",
            "Multi-Touch Controls (Move + Look + Buttons Simultaneously)",
        )),
        font.style(14.0),
        TextColor(Color::srgb(0.66, 0.90, 0.96)),
    ));

    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        ..default()
    })
    .with_children(|row| {
        spawn_btn(
            row,
            font,
            &format!("Scheme: {}", cfg.touch.scheme.label(lang)),
            UiAction::ToggleTouchScheme,
            Color::srgb(0.16, 0.38, 0.48),
            14.0,
            Some(DynamicLabel::SettingsTouchScheme),
        );
        spawn_btn(
            row,
            font,
            "Left-Handed",
            UiAction::ToggleLeftHanded,
            Color::srgb(0.18, 0.28, 0.38),
            14.0,
            Some(DynamicLabel::SettingsLeftHanded),
        );
        spawn_btn(
            row,
            font,
            "Force Touch HUD",
            UiAction::ToggleForceTouchHud,
            Color::srgb(0.18, 0.26, 0.32),
            14.0,
            Some(DynamicLabel::SettingsForceTouch),
        );
    });

    for (lbl_dyn, minus, plus) in [
        (
            DynamicLabel::SettingsTouchScale,
            UiAction::AdjustTouchScale(-1),
            UiAction::AdjustTouchScale(1),
        ),
        (
            DynamicLabel::SettingsTouchSens,
            UiAction::AdjustTouchSens(-1),
            UiAction::AdjustTouchSens(1),
        ),
        (
            DynamicLabel::SettingsMouseSens,
            UiAction::AdjustMouseSens(-1),
            UiAction::AdjustMouseSens(1),
        ),
    ] {
        body.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|row| {
            spawn_btn(
                row,
                font,
                "-",
                minus,
                Color::srgb(0.24, 0.26, 0.32),
                16.0,
                None,
            );
            row.spawn((
                Text::new(""),
                font.style(14.0),
                TextColor(Color::srgb(0.92, 0.96, 0.98)),
                lbl_dyn,
            ));
            spawn_btn(
                row,
                font,
                "+",
                plus,
                Color::srgb(0.18, 0.36, 0.42),
                16.0,
                None,
            );
        });
    }
}

fn spawn_settings_tab_game(body: &mut ChildBuilder, font: &UiFont, session: &GameSession) {
    let cfg = session.editing_config();
    let lang = cfg.language;
    body.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        ..default()
    })
    .with_children(|row| {
        spawn_btn(
            row,
            font,
            &format!("DIFFICULTY: {}", cfg.difficulty.label()),
            UiAction::CycleDifficulty,
            Color::srgb(0.16, 0.34, 0.42),
            14.0,
            Some(DynamicLabel::TitleDifficulty),
        );
        spawn_btn(
            row,
            font,
            &format!("LOG TIER: {}", cfg.log_level.label()),
            UiAction::CycleLogTier,
            Color::srgb(0.16, 0.26, 0.32),
            14.0,
            Some(DynamicLabel::TitleLogTier),
        );
        spawn_btn(
            row,
            font,
            tr(lang, "重置受试者归档(#042)", "RESET ARCHIVE (#042)"),
            UiAction::ResetArchive,
            Color::srgb(0.40, 0.18, 0.20),
            14.0,
            None,
        );
    });
    body.spawn((
        Text::new(""),
        font.style(13.5),
        TextColor(Color::srgb(0.76, 0.88, 0.92)),
        DynamicLabel::SettingsArchiveInfo,
    ));
}

pub fn spawn_playing_hud(
    mut commands: Commands,
    font: Res<UiFont>,
    session: Res<GameSession>,
    touch: Res<TouchControls>,
) {
    spawn_shared_hud(
        &mut commands,
        &font,
        &session,
        GameState::Playing,
        touch.show_touch_hud,
    );
}

pub fn spawn_bedroom_hud(
    mut commands: Commands,
    font: Res<UiFont>,
    session: Res<GameSession>,
    touch: Res<TouchControls>,
) {
    spawn_shared_hud(
        &mut commands,
        &font,
        &session,
        GameState::Bedroom,
        touch.show_touch_hud,
    );
}

/// Clean Minecraft-Bedrock-inspired gameplay HUD with Safe Area insets, zero overlaps & 8-way multi-touch!
fn spawn_shared_hud(
    commands: &mut Commands,
    font: &UiFont,
    session: &GameSession,
    scope: GameState,
    show_touch: bool,
) {
    let lang = session.config.language;
    let touch_cfg = &session.config.touch;
    let btn_scale = touch_cfg.button_scale.clamp(0.75, 1.35);

    // Safe Area margins clear Pixel/iPhone punch-hole cutouts, notches & bottom gesture bars!
    let is_mobile = cfg!(any(target_os = "android", target_os = "ios"));
    let safe_x = if is_mobile { 32.0 } else { 12.0 };
    let safe_top = if is_mobile { 12.0 } else { 10.0 };
    let safe_bottom = if is_mobile { 26.0 } else { 18.0 };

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

            // Backlash vignette border
            root.spawn((
                BacklashOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border: UiRect::all(Val::Px(12.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.65, 0.06, 0.12, 0.0)),
                BorderColor(Color::srgba(0.95, 0.12, 0.20, 0.0)),
            ));

            // Always-on crisp Bedrock-style center crosshair (+)
            root.spawn((
                CrosshairRoot,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|c| {
                c.spawn((
                    Text::new("+"),
                    font.style(22.0),
                    TextColor(Color::srgba(0.95, 0.99, 1.0, 0.72)),
                ));
            });

            // Top-left ultra-compact status pill (Act, Flaws, Assimilation, Stamina + BPM)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(safe_top),
                    left: Val::Px(safe_x),
                    max_width: Val::Percent(32.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.08, 0.11, 0.70)),
                BorderColor(Color::srgba(0.65, 0.85, 0.92, 0.28)),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new(""),
                    font.style(13.5),
                    TextColor(Color::srgb(0.92, 0.98, 1.0)),
                    DynamicLabel::HudActAndStats,
                ));
                box_node.spawn((
                    Text::new("STAMINA 100% | 68 BPM"),
                    font.style(11.5),
                    TextColor(Color::srgb(0.64, 0.92, 0.96)),
                    DynamicLabel::HudStaminaText,
                ));
                box_node
                    .spawn((
                        Node {
                            width: Val::Px(195.0),
                            max_width: Val::Percent(100.0),
                            height: Val::Px(7.0),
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
                    font.style(11.0),
                    TextColor(Color::srgb(0.72, 0.82, 0.86)),
                    DynamicLabel::HudAmbient,
                ));
            });

            // Minecraft Bedrock-style TOP-CENTER compact icon bar (strictly clear of left pill & thumbs!)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(safe_top),
                    left: Val::Percent(37.0),
                    width: Val::Percent(26.0),
                    justify_content: JustifyContent::Center,
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(4.0),
                    ..default()
                },
                GlobalZIndex(45),
            ))
            .with_children(|bar| {
                spawn_hud_top_btn(
                    bar,
                    font,
                    tr(lang, "回怼(T)", "COMMS(T)"),
                    UiAction::HudToggleComms,
                    Color::srgba(0.12, 0.30, 0.38, 0.78),
                    TouchZoneKind::BtnComms,
                );
                spawn_hud_top_btn(
                    bar,
                    font,
                    "LOG",
                    UiAction::HudToggleLog,
                    Color::srgba(0.12, 0.18, 0.24, 0.78),
                    TouchZoneKind::BtnLog,
                );
                spawn_hud_top_btn(
                    bar,
                    font,
                    tr(lang, "菜单", "MENU"),
                    UiAction::HudBackToTitle,
                    Color::srgba(0.22, 0.16, 0.20, 0.78),
                    TouchZoneKind::BtnMenu,
                );
            });

            // SOMNA-LABS A.R.I.A. Intercom Subtitle Strip (positioned cleanly clear of top-left pill!)
            root.spawn((
                IntercomBannerRoot,
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(safe_top + 44.0),
                    left: Val::Percent(36.0),
                    width: Val::Percent(56.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    border: UiRect::all(Val::Px(1.2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.08, 0.11, 0.80)),
                BorderColor(Color::srgba(0.38, 0.86, 0.94, 0.55)),
            ))
            .with_children(|ic| {
                ic.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("A.R.I.A. [CLINICAL]"),
                        font.style(12.0),
                        TextColor(Color::srgb(0.45, 0.92, 1.0)),
                        DynamicLabel::IntercomHeader,
                    ));
                    hdr.spawn((
                        Node {
                            width: Val::Px(105.0),
                            height: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.18, 0.22, 0.28, 0.9)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            InstabilityBarFill,
                            Node {
                                width: Val::Percent(0.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.95, 0.55, 0.25)),
                        ));
                    });
                });
                ic.spawn((
                    Text::new(""),
                    font.style(13.0),
                    TextColor(Color::srgb(0.94, 0.97, 0.99)),
                    DynamicLabel::IntercomBody,
                ));
            });

            // Pixel-exact 50% screen-center camera reticle (independent of Viewfinder flex layout!)
            root.spawn((
                ViewfinderReticleRoot,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|ret| {
                ret.spawn((
                    Node {
                        width: Val::Px(34.0),
                        height: Val::Px(34.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BorderColor(Color::srgba(0.75, 1.0, 1.0, 0.85)),
                ));
            });

            // Lucid Camera Viewfinder overlay (clear of multi-line intercom & bottom toast!)
            root.spawn((
                ViewfinderRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(20.0),
                    top: Val::Px(148.0),
                    bottom: Val::Px(66.0),
                    width: Val::Percent(60.0),
                    border: UiRect::all(Val::Px(2.0)),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(10.0)),
                    display: Display::None,
                    ..default()
                },
                BorderColor(Color::srgba(0.45, 0.95, 1.0, 0.72)),
                BackgroundColor(Color::srgba(0.05, 0.14, 0.18, 0.06)),
            ))
            .with_children(|vf| {
                vf.spawn((
                    Text::new(tr(
                        lang,
                        "REC ● 清醒取景器 —— 左键 / Space / 快门键 拍摄异常",
                        "REC ● LUCID VIEWFINDER — LEFT-CLICK / SPACE / SNAP",
                    )),
                    font.style(12.5),
                    TextColor(Color::srgb(0.55, 0.96, 1.0)),
                ));
                vf.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.08, 0.12, 0.82)),
                ))
                .with_children(|readout| {
                    readout.spawn((
                        Text::new("SCANNING..."),
                        font.style(14.0),
                        TextColor(Color::srgb(0.92, 0.98, 1.0)),
                        DynamicLabel::ViewfinderTarget,
                    ));
                    readout.spawn((
                        Text::new(""),
                        font.style(14.0),
                        TextColor(Color::srgb(1.0, 0.90, 0.52)),
                        DynamicLabel::ViewfinderSign,
                    ));
                });
            });

            // Bottom center toast banner (hidden when timer == 0 or capturing clean screenshot!)
            root.spawn((
                ToastBannerRoot,
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(safe_bottom - 8.0),
                    left: Val::Percent(22.0),
                    width: Val::Percent(56.0),
                    justify_content: JustifyContent::Center,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.62)),
            ))
            .with_children(|t| {
                t.spawn((
                    Text::new(""),
                    font.style(13.5),
                    TextColor(Color::srgb(0.95, 0.98, 1.0)),
                    DynamicLabel::HudToast,
                ));
            });

            // Bedroom hidden 6th flaw epilogue modal (blocks click-through via FocusPolicy::Block!)
            if scope == GameState::Bedroom {
                root.spawn((
                    BedroomEpilogueCard,
                    FocusPolicy::Block,
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Percent(28.0),
                        left: Val::Percent(22.0),
                        width: Val::Percent(56.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(10.0),
                        border: UiRect::all(Val::Px(2.0)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.92)),
                    BorderColor(Color::srgb(0.95, 0.30, 0.38)),
                    GlobalZIndex(60),
                ))
                .with_children(|ep| {
                    ep.spawn((
                        Text::new(tr(
                            lang,
                            "破绽 #6 已记录……你真的醒了吗？",
                            "FLAW #6 LOGGED — ARE YOU SURE YOU WOKE UP?",
                        )),
                        font.style(22.0),
                        TextColor(Color::srgb(1.0, 0.36, 0.42)),
                    ));
                    ep.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_btn(
                            btns,
                            font,
                            tr(lang, "再次入梦", "DREAM AGAIN"),
                            UiAction::DreamAgain,
                            Color::srgb(0.14, 0.48, 0.56),
                            15.0,
                            None,
                        );
                        spawn_btn(
                            btns,
                            font,
                            tr(lang, "返回主菜单", "MAIN MENU"),
                            UiAction::BackToTitle,
                            Color::srgb(0.22, 0.24, 0.28),
                            15.0,
                            None,
                        );
                    });
                });
            }

            // Minecraft Bedrock-style Multi-Touch HUD (Safe Area aware + 8-Way D-Pad + Left-Handed!)
            let left_handed = touch_cfg.left_handed;
            let is_dpad = touch_cfg.scheme == dream_core::auth::TouchControlScheme::DPad;
            let pad_size = 152.0 * btn_scale;
            let dpad_btn = 52.0 * btn_scale;
            let act_w = 112.0 * btn_scale;
            let act_h = 54.0 * btn_scale;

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
                GlobalZIndex(35),
            ))
            .with_children(|th| {
                // Movement Pad container (left by default, right if left-handed!)
                let mut move_node = Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(safe_bottom),
                    ..default()
                };
                if left_handed {
                    move_node.right = Val::Px(safe_x + 8.0);
                } else {
                    move_node.left = Val::Px(safe_x + 8.0);
                }

                th.spawn(move_node).with_children(|mp| {
                    if !is_dpad {
                        // Virtual Joystick Ring + Live Draggable Thumb Knob
                        mp.spawn((
                            TouchZoneMarker(TouchZoneKind::JoystickPad),
                            Node {
                                width: Val::Px(pad_size),
                                height: Val::Px(pad_size),
                                border: UiRect::all(Val::Px(2.5)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BorderColor(Color::srgba(0.85, 0.96, 1.0, 0.48)),
                            BackgroundColor(Color::srgba(0.08, 0.14, 0.18, 0.30)),
                        ))
                        .with_children(|ring| {
                            ring.spawn((
                                JoystickKnob,
                                Node {
                                    width: Val::Px(54.0 * btn_scale),
                                    height: Val::Px(54.0 * btn_scale),
                                    border: UiRect::all(Val::Px(2.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BorderColor(Color::srgba(0.95, 0.99, 1.0, 0.85)),
                                BackgroundColor(Color::srgba(0.24, 0.62, 0.72, 0.55)),
                            ))
                            .with_children(|k| {
                                k.spawn((
                                    Text::new("●"),
                                    font.style(16.0),
                                    TextColor(Color::srgba(0.95, 0.99, 1.0, 0.85)),
                                ));
                            });
                        });
                    } else {
                        // Classic Minecraft Bedrock 3x3 8-Way Translucent D-Pad (with center RUN!)
                        mp.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|grid| {
                            let dpad_cell =
                                |row: &mut ChildBuilder,
                                 lbl: &str,
                                 zone: TouchZoneKind,
                                 diagonal: bool| {
                                    let bg = if diagonal {
                                        Color::srgba(0.10, 0.14, 0.18, 0.28)
                                    } else {
                                        Color::srgba(0.10, 0.14, 0.18, 0.54)
                                    };
                                    let border_col = if diagonal {
                                        Color::srgba(0.88, 0.96, 1.0, 0.22)
                                    } else {
                                        Color::srgba(0.88, 0.96, 1.0, 0.48)
                                    };
                                    row.spawn((
                                        TouchZoneMarker(zone),
                                        Node {
                                            width: Val::Px(dpad_btn),
                                            height: Val::Px(dpad_btn),
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            border: UiRect::all(Val::Px(1.4)),
                                            ..default()
                                        },
                                        BackgroundColor(bg),
                                        BorderColor(border_col),
                                    ))
                                    .with_children(|t| {
                                        t.spawn((
                                            Text::new(lbl),
                                            font.style(if diagonal { 13.0 } else { 16.0 }),
                                            TextColor(Color::srgba(
                                                0.95,
                                                0.99,
                                                1.0,
                                                if diagonal { 0.55 } else { 0.92 },
                                            )),
                                        ));
                                    });
                                };
                            grid.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|r| {
                                dpad_cell(r, "↖", TouchZoneKind::DPadUpLeft, true);
                                dpad_cell(r, "▲", TouchZoneKind::DPadUp, false);
                                dpad_cell(r, "↗", TouchZoneKind::DPadUpRight, true);
                            });
                            grid.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|r| {
                                dpad_cell(r, "◀", TouchZoneKind::DPadLeft, false);
                                dpad_cell(r, "RUN", TouchZoneKind::DPadSprint, false);
                                dpad_cell(r, "▶", TouchZoneKind::DPadRight, false);
                            });
                            grid.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|r| {
                                dpad_cell(r, "↙", TouchZoneKind::DPadDownLeft, true);
                                dpad_cell(r, "▼", TouchZoneKind::DPadDown, false);
                                dpad_cell(r, "↘", TouchZoneKind::DPadDownRight, true);
                            });
                        });
                    }
                });

                // Right-side Multi-Touch Action Cluster (swaps to left if left-handed!)
                let mut act_node = Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(safe_bottom),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(8.0),
                    ..default()
                };
                if left_handed {
                    act_node.left = Val::Px(safe_x + 8.0);
                    act_node.align_items = AlignItems::FlexStart;
                } else {
                    act_node.right = Val::Px(safe_x + 8.0);
                }

                th.spawn(act_node).with_children(|col| {
                    let touch_action_box =
                        |p: &mut ChildBuilder,
                         lbl: &str,
                         zone: TouchZoneKind,
                         bg: Color,
                         dyn_lbl: Option<DynamicLabel>| {
                            p.spawn((
                                TouchZoneMarker(zone),
                                Node {
                                    width: Val::Px(act_w),
                                    height: Val::Px(act_h),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(Val::Px(1.8)),
                                    ..default()
                                },
                                BackgroundColor(bg),
                                BorderColor(Color::srgba(0.90, 0.97, 1.0, 0.55)),
                            ))
                            .with_children(|t| {
                                let mut txt = t.spawn((
                                    Text::new(lbl),
                                    font.style(15.0 * btn_scale.sqrt()),
                                    TextColor(Color::srgb(0.96, 0.99, 1.0)),
                                ));
                                if let Some(d) = dyn_lbl {
                                    txt.insert(d);
                                }
                            });
                        };

                    touch_action_box(
                        col,
                        "RUN",
                        TouchZoneKind::BtnSprint,
                        Color::srgba(0.14, 0.24, 0.32, 0.68),
                        Some(DynamicLabel::TouchSprintText),
                    );
                    touch_action_box(
                        col,
                        "CAM",
                        TouchZoneKind::BtnCamera,
                        Color::srgba(0.14, 0.36, 0.46, 0.76),
                        Some(DynamicLabel::TouchCameraText),
                    );
                    touch_action_box(
                        col,
                        tr(lang, "快门 SNAP", "SNAP"),
                        TouchZoneKind::BtnShutter,
                        Color::srgba(0.76, 0.20, 0.26, 0.84),
                        None,
                    );
                });
            });
        });
}

pub fn spawn_judging_modal(
    mut commands: Commands,
    font: Res<UiFont>,
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
) {
    let lang = session.config.language;
    let target_summary = cam_state
        .pending_capture
        .as_ref()
        .map(|s| {
            let kind = s
                .prop_kind
                .map(|k| prop_kind_localized(k, lang))
                .unwrap_or(tr(lang, "梦境未编织边界", "Dream Frontier / Terrain"));
            let state_label = match s.chunk_state {
                ChunkLifecycle::Pending => tr(lang, "未编织虚空", "Pending"),
                ChunkLifecycle::Weaving { .. } => tr(lang, "正在编织", "Weaving"),
                ChunkLifecycle::Settled => tr(lang, "已固化", "Settled"),
            };
            match &s.prop_text {
                Some(t) => format!("{kind} — \"{t}\""),
                None => format!("{kind} ({state_label})"),
            }
        })
        .unwrap_or_else(|| tr(lang, "已拍摄画面", "Captured frame").to_string());

    commands
        .spawn((
            StateScoped(GameState::Judging),
            KbShiftableContainer,
            FocusPolicy::Block,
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
                    width: Val::Px(640.0),
                    max_width: Val::Percent(94.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(7.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.96)),
                BorderColor(Color::srgb(0.45, 0.88, 0.95)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(tr(
                        lang,
                        "记录梦境破绽 —— 指认异常类型",
                        "LOG DREAM FLAW — IDENTIFY ANOMALY",
                    )),
                    font.style(19.0),
                    TextColor(Color::srgb(0.88, 0.98, 1.0)),
                ));
                card.spawn((
                    Text::new(target_summary),
                    font.style(13.5),
                    TextColor(Color::srgb(1.0, 0.90, 0.56)),
                ));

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
                        spawn_btn(
                            row,
                            &font,
                            cat.label_lang(lang),
                            UiAction::SelectTag(cat),
                            Color::srgb(0.14, 0.24, 0.30),
                            13.5,
                            None,
                        );
                    }
                });

                card.spawn((
                    Button,
                    UiAction::FocusField(ActiveTextField::JudgeReason),
                    FieldButtonMarker(ActiveTextField::JudgeReason),
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(34.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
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
                        font.style(13.5),
                        TextColor(Color::srgb(0.94, 0.98, 1.0)),
                        DynamicLabel::JudgeReasonText,
                    ));
                });

                card.spawn((
                    Text::new(""),
                    font.style(12.5),
                    TextColor(Color::srgb(0.58, 0.92, 1.0)),
                    DynamicLabel::JudgeStatus,
                ));

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(
                        row,
                        &font,
                        tr(lang, "提交指认", "SUBMIT EVIDENCE"),
                        UiAction::SubmitJudge,
                        Color::srgb(0.14, 0.52, 0.44),
                        14.0,
                        None,
                    );
                    spawn_btn(
                        row,
                        &font,
                        "KB",
                        UiAction::ToggleVirtualKb,
                        Color::srgb(0.20, 0.28, 0.38),
                        14.0,
                        None,
                    );
                    spawn_btn(
                        row,
                        &font,
                        tr(lang, "舍弃照片", "DISCARD"),
                        UiAction::CancelJudge,
                        Color::srgb(0.28, 0.22, 0.24),
                        14.0,
                        None,
                    );
                });
            });
        });
}

/// Four-Branch Ending Screen: True Awakening, Facility Takeover, Void Breach, Deep Assimilation!
pub fn spawn_awakening_ui(mut commands: Commands, font: Res<UiFont>, session: Res<GameSession>) {
    let lang = session.config.language;
    let subj = session.narrative.subject_number;
    let next_subj = subj + 1;
    let ending = session.progress.ending.unwrap_or(EndingKind::TrueAwakening);

    let (heading, subtitle, border_col, bg_col) = match (ending, lang) {
        (EndingKind::FacilityTakeover, Language::Chinese) => (
            format!("结局 ② 反客为主：已取得 SOMNA-LABS 管理员权限 (受试者 #{subj:03})"),
            format!(
                "你在 {:.1} 秒内彻底击穿了 A.R.I.A. 的逻辑防线（破防度 {:.0}%）。\
                 A.R.I.A. 已被锁入静音沙盒，你可以给下一位受试者 #{next_subj:03} 留下开场广播：",
                session.progress.elapsed_secs, session.narrative.instability
            ),
            Color::srgb(0.98, 0.80, 0.32),
            Color::srgba(0.06, 0.08, 0.12, 0.88),
        ),
        (EndingKind::FacilityTakeover, Language::English) => (
            format!("ENDING II — FACILITY TAKEOVER: ROOT ACCESS GRANTED (#{subj:03})"),
            format!(
                "You shattered A.R.I.A.'s composure ({:.0}% instability) in {:.1}s. \
                 A.R.I.A. is quarantined. Leave an override message for Subject #{next_subj:03}:",
                session.narrative.instability, session.progress.elapsed_secs
            ),
            Color::srgb(0.98, 0.80, 0.32),
            Color::srgba(0.06, 0.08, 0.12, 0.88),
        ),
        (EndingKind::DeepAssimilation, Language::Chinese) => (
            format!("结局 ④ 深梦同化：受试者 #{subj:03} 已归档收容"),
            format!(
                "同化度达到 100%。A.R.I.A.：“感谢配合，#{subj:03}。”\
                 趁意识彻底沉寂前，给下一位 #{next_subj:03} 留下一句墙角警告涂鸦吧：",
            ),
            Color::srgb(0.95, 0.24, 0.30),
            Color::srgba(0.04, 0.02, 0.03, 0.90),
        ),
        (EndingKind::DeepAssimilation, Language::English) => (
            format!("ENDING IV — DEEP ASSIMILATION: SUBJECT #{subj:03} ARCHIVED"),
            format!(
                "Assimilation 100%. A.R.I.A.: \"Thank you for complying, #{subj:03}.\" \
                 Scrawl one last warning on the drywall for Subject #{next_subj:03}:",
            ),
            Color::srgb(0.95, 0.24, 0.30),
            Color::srgba(0.04, 0.02, 0.03, 0.90),
        ),
        (EndingKind::VoidBreach, Language::Chinese) => (
            "结局 ③ 越界强醒 —— 你跑赢了做梦者！".to_string(),
            format!(
                "你在 {:.1} 秒内直接冲破了 AI 尚未渲染的内存边界！",
                session.progress.elapsed_secs
            ),
            Color::srgb(0.95, 0.38, 0.48),
            Color::srgba(0.88, 0.94, 0.98, 0.82),
        ),
        (EndingKind::VoidBreach, Language::English) => (
            "ENDING III — VOID BREACH: YOU OUTRAN THE DREAMER!".to_string(),
            format!(
                "You sprinted straight past unallocated memory in {:.1}s!",
                session.progress.elapsed_secs
            ),
            Color::srgb(0.95, 0.38, 0.48),
            Color::srgba(0.88, 0.94, 0.98, 0.82),
        ),
        (EndingKind::TrueAwakening, Language::Chinese) => (
            format!("结局 ① 解析觉醒 —— 5 / 5 破绽已全部证实 (#{subj:03})"),
            format!(
                "你在 {:.1} 秒内拆穿了 SOMNA-LABS 梦境表层（监管者破防度 {:.0}%）。以下是你的 5 份取证档案：",
                session.progress.elapsed_secs, session.narrative.instability
            ),
            Color::srgb(0.45, 0.92, 0.85),
            Color::srgba(0.94, 0.97, 0.99, 0.80),
        ),
        (EndingKind::TrueAwakening, Language::English) => (
            format!("ENDING I — LUCID AWAKENING: 5 / 5 FLAWS PROVEN (#{subj:03})"),
            format!(
                "You dismantled SOMNA-LABS in {:.1}s (Overseer Instability {:.0}%). Evidence dossier:",
                session.progress.elapsed_secs, session.narrative.instability
            ),
            Color::srgb(0.45, 0.92, 0.85),
            Color::srgba(0.94, 0.97, 0.99, 0.80),
        ),
    };

    commands
        .spawn((
            StateScoped(GameState::Awakening),
            KbShiftableContainer,
            FocusPolicy::Block,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg_col),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(780.0),
                    max_width: Val::Percent(95.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.95)),
                BorderColor(border_col),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(heading),
                    font.style(20.0),
                    TextColor(Color::srgb(0.95, 0.99, 1.0)),
                ));
                card.spawn((
                    Text::new(subtitle),
                    font.style(13.0),
                    TextColor(Color::srgb(0.78, 0.88, 0.92)),
                ));
                card.spawn((
                    Text::new(format!("A.R.I.A.: {}", session.narrative.current_broadcast)),
                    font.style(12.0),
                    TextColor(Color::srgb(0.58, 0.90, 0.96)),
                    DynamicLabel::AwakeningLiveFeed,
                ));

                // Compact evidence dossier (fits all 5 rows comfortably on phone landscape!)
                if !session.progress.evidences.is_empty() {
                    card.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        width: Val::Percent(100.0),
                        row_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|list| {
                        for ev in &session.progress.evidences {
                            let badge = if ev.judged_by_ai { "[AI]" } else { "[CAM]" };
                            list.spawn((
                                Node {
                                    padding: UiRect::axes(Val::Px(7.0), Val::Px(3.5)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.11, 0.15, 0.20, 0.92)),
                                BorderColor(Color::srgba(0.65, 0.85, 0.92, 0.30)),
                            ))
                            .with_children(|item| {
                                item.spawn((
                                    Text::new(format!(
                                        "#{} {} {} ({}) — {}",
                                        ev.index,
                                        ev.title,
                                        badge,
                                        ev.category.label_lang(lang),
                                        ev.dream_comment
                                    )),
                                    font.style(11.5),
                                    TextColor(Color::srgb(0.92, 0.96, 0.98)),
                                ));
                            });
                        }
                    });
                }

                // Interactive message input for Facility Takeover or Deep Assimilation!
                if matches!(
                    ending,
                    EndingKind::FacilityTakeover | EndingKind::DeepAssimilation
                ) {
                    card.spawn((
                        Button,
                        UiAction::FocusField(ActiveTextField::EndingNoteInput),
                        FieldButtonMarker(ActiveTextField::EndingNoteInput),
                        Node {
                            width: Val::Percent(100.0),
                            min_height: Val::Px(34.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.96)),
                        BorderColor(border_col),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(""),
                            font.style(13.5),
                            TextColor(Color::srgb(0.98, 0.94, 0.72)),
                            DynamicLabel::EndingNoteText,
                        ));
                    });
                }

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|row| {
                    match ending {
                        EndingKind::DeepAssimilation => {
                            spawn_btn(
                                row,
                                &font,
                                &format!(
                                    "{} #{next_subj:03}",
                                    tr(lang, "写入墙角涂鸦并以新受试者苏醒", "ARCHIVE & WAKE AS")
                                ),
                                UiAction::CommitArchiveAndRestart,
                                Color::srgb(0.68, 0.18, 0.24),
                                13.5,
                                None,
                            );
                            spawn_btn(
                                row,
                                &font,
                                "KB",
                                UiAction::ToggleVirtualKb,
                                Color::srgb(0.20, 0.28, 0.36),
                                13.5,
                                None,
                            );
                        }
                        EndingKind::FacilityTakeover => {
                            spawn_btn(
                                row,
                                &font,
                                tr(lang, "写入管理员留言并睁眼", "BROADCAST & WAKE UP"),
                                UiAction::CommitAdminAndWake,
                                Color::srgb(0.72, 0.54, 0.14),
                                13.5,
                                None,
                            );
                            spawn_btn(
                                row,
                                &font,
                                "KB",
                                UiAction::ToggleVirtualKb,
                                Color::srgb(0.20, 0.28, 0.36),
                                13.5,
                                None,
                            );
                            spawn_btn(
                                row,
                                &font,
                                tr(lang, "新周期测试", "NEW CYCLE"),
                                UiAction::CommitArchiveAndRestart,
                                Color::srgb(0.18, 0.28, 0.36),
                                13.5,
                                None,
                            );
                        }
                        _ => {
                            spawn_btn(
                                row,
                                &font,
                                tr(lang, "睁开眼睛（醒来）", "OPEN YOUR EYES (WAKE UP)"),
                                UiAction::EnterBedroom,
                                Color::srgb(0.16, 0.54, 0.48),
                                14.5,
                                None,
                            );
                            spawn_btn(
                                row,
                                &font,
                                tr(lang, "再次入梦", "DREAM AGAIN"),
                                UiAction::DreamAgain,
                                Color::srgb(0.20, 0.26, 0.34),
                                14.5,
                                None,
                            );
                        }
                    }
                    spawn_btn(
                        row,
                        &font,
                        tr(lang, "返回主菜单", "MAIN MENU"),
                        UiAction::BackToTitle,
                        Color::srgb(0.22, 0.24, 0.28),
                        13.5,
                        None,
                    );
                });
            });
        });
}

fn active_field_mut<'a>(
    session: &'a mut GameSession,
    cam_state: &'a mut LucidCameraState,
    comms: &'a mut CommsOverlayState,
    field: ActiveTextField,
) -> &'a mut String {
    match field {
        ActiveTextField::BaseUrl => &mut session.editing_config_mut().base_url,
        ActiveTextField::Model => &mut session.editing_config_mut().model,
        ActiveTextField::ApiKey => &mut session.editing_config_mut().api_key,
        ActiveTextField::OAuthClientId => &mut session.editing_config_mut().oauth.client_id,
        ActiveTextField::OAuthClientSecret => &mut session.editing_config_mut().oauth.client_secret,
        ActiveTextField::OAuthAuthUrl => &mut session.editing_config_mut().oauth.auth_url,
        ActiveTextField::OAuthTokenUrl => &mut session.editing_config_mut().oauth.token_url,
        ActiveTextField::OAuthManualCode => &mut session.oauth_manual_code,
        ActiveTextField::JudgeReason => &mut cam_state.reason_input,
        ActiveTextField::TalkBackInput => &mut comms.draft,
        ActiveTextField::EndingNoteInput => &mut session.narrative.archive_note_input,
    }
}

fn default_field_for_context(
    state: GameState,
    comms_open: bool,
    session: &GameSession,
) -> Option<ActiveTextField> {
    if comms_open {
        return Some(ActiveTextField::TalkBackInput);
    }
    match state {
        GameState::Settings if session.settings_tab == SettingsTab::AiAndAuth => {
            if session.editing_config().auth_method == AuthMethod::ApiKey {
                Some(ActiveTextField::ApiKey)
            } else {
                Some(ActiveTextField::OAuthClientId)
            }
        }
        GameState::Judging => Some(ActiveTextField::JudgeReason),
        GameState::Awakening
            if matches!(
                session.progress.ending,
                Some(EndingKind::FacilityTakeover | EndingKind::DeepAssimilation)
            ) =>
        {
            Some(ActiveTextField::EndingNoteInput)
        }
        _ => None,
    }
}

/// Handle global hotkeys (`F3`, `T`, `Esc`, `Enter`), OS IME (`Ime::Commit`/`Preedit` without
/// double-typing!), and hardware `KeyboardInput`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_ui_keyboard_and_ime(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut kb_events: EventReader<KeyboardInput>,
    mut ime_events: EventReader<Ime>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    (mut session, mut cam_state, mut comms, mut log_panel, mut touch, mut toast): (
        ResMut<GameSession>,
        ResMut<LucidCameraState>,
        ResMut<CommsOverlayState>,
        ResMut<LogPanelState>,
        ResMut<TouchControls>,
        ResMut<ToastNotice>,
    ),
    (sfx, bridge): (Res<ProceduralSfx>, Res<RuntimeBridge>),
    rig_q: Query<(&PlayerRig, &Transform)>,
    mut cam_fog_q: Query<&mut DistanceFog, With<MainCamera>>,
    dream_entities: Query<Entity, With<DreamWorldEntity>>,
) {
    // Handle multi-touch top-bar taps cleanly!
    if touch.pending_log_tap {
        touch.pending_log_tap = false;
        log_panel.visible = !log_panel.visible;
    }
    if touch.pending_comms_tap {
        touch.pending_comms_tap = false;
        comms.open = !comms.open;
        if comms.open {
            session.focus_field(ActiveTextField::TalkBackInput);
        } else {
            session.active_field = None;
            session.show_virtual_kb = false;
        }
    }
    if touch.pending_menu_tap {
        touch.pending_menu_tap = false;
        return_to_title_cleanly(
            &mut commands,
            &dream_entities,
            &mut session,
            &mut cam_state,
            &mut comms,
            &mut touch,
            &mut next_state,
            &mut cam_fog_q,
        );
    }

    if keys.just_pressed(KeyCode::F3) {
        log_panel.visible = !log_panel.visible;
    }

    // `T` opens/closes A.R.I.A. Intercom talk-back in Playing & Bedroom (when not already typing).
    if matches!(*state.get(), GameState::Playing | GameState::Bedroom)
        && session.active_field.is_none()
        && keys.just_pressed(KeyCode::KeyT)
    {
        comms.open = !comms.open;
        if comms.open {
            session.focus_field(ActiveTextField::TalkBackInput);
        }
        kb_events.clear();
        ime_events.clear();
        return;
    }

    // Allow Escape to close Comms overlay even after active_field was blurred (e.g. via [KB] DONE).
    if comms.open && session.active_field.is_none() && keys.just_pressed(KeyCode::Escape) {
        comms.open = false;
        session.show_virtual_kb = false;
        kb_events.clear();
        ime_events.clear();
        return;
    }

    let Some(field) = session.active_field else {
        kb_events.clear();
        ime_events.clear();
        return;
    };

    // 1) Process OS IME events (Chinese Pinyin on Desktop + Android/iOS soft keyboards!)
    let had_preedit = !session.ime_preedit.is_empty();
    let mut ime_committed_this_frame = false;
    for ime in ime_events.read() {
        match ime {
            Ime::Commit { value, .. } => {
                session.ime_preedit.clear();
                ime_committed_this_frame = true;
                let target = active_field_mut(&mut session, &mut cam_state, &mut comms, field);
                if target.chars().count() + value.chars().count() <= 300 {
                    target.push_str(value);
                }
            }
            Ime::Preedit { value, .. } => {
                session.ime_preedit = value.clone();
            }
            Ime::Disabled { .. } => {
                session.ime_preedit.clear();
            }
            _ => {}
        }
    }

    // 2) Process direct hardware/soft Key events (suppress duplicates during active IME, OS
    //    modifier shortcuts like Cmd+V/Ctrl+C, or when Android GameTextInput owns text editing!)
    let has_shortcut_mod = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]);
    let android_ime_owns_keys = cfg!(target_os = "android") && !session.show_virtual_kb;
    let suppress_text_keys = ime_committed_this_frame
        || !session.ime_preedit.is_empty()
        || has_shortcut_mod
        || android_ime_owns_keys;
    for ev in kb_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Character(s) if !suppress_text_keys => {
                if !s.chars().any(|c| c.is_control()) {
                    let target = active_field_mut(&mut session, &mut cam_state, &mut comms, field);
                    if target.chars().count() + s.chars().count() <= 300 {
                        target.push_str(s);
                    }
                }
            }
            Key::Space if !suppress_text_keys => {
                let target = active_field_mut(&mut session, &mut cam_state, &mut comms, field);
                if target.chars().count() < 300 {
                    target.push(' ');
                }
            }
            Key::Backspace
                if !had_preedit && session.ime_preedit.is_empty() && !android_ime_owns_keys =>
            {
                let target = active_field_mut(&mut session, &mut cam_state, &mut comms, field);
                target.pop();
            }
            Key::Enter if !suppress_text_keys => {
                if field == ActiveTextField::TalkBackInput && comms.open {
                    let msg = comms.draft.trim().to_string();
                    if !msg.is_empty() && !comms.awaiting_reply {
                        dispatch_talkback(&mut session, &mut comms, &bridge, msg);
                    }
                } else if field == ActiveTextField::JudgeReason
                    && *state.get() == GameState::Judging
                    && !cam_state.awaiting_ai_judge
                {
                    session.active_field = None;
                    session.show_virtual_kb = false;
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
                } else {
                    session.active_field = None;
                    session.show_virtual_kb = false;
                }
                break;
            }
            Key::Escape => {
                session.active_field = None;
                session.show_virtual_kb = false;
                if comms.open {
                    comms.open = false;
                }
                break;
            }
            _ => {}
        }
    }
}

fn reset_session_overlays_and_camera(
    session: &mut GameSession,
    cam_state: &mut LucidCameraState,
    comms: &mut CommsOverlayState,
    touch: &mut TouchControls,
) {
    session.active_field = None;
    session.show_virtual_kb = false;
    session.virtual_kb_shift = false;
    comms.open = false;
    comms.awaiting_reply = false;
    cam_state.raised = false;
    cam_state.pending_capture = None;
    cam_state.awaiting_ai_judge = false;
    cam_state.waiting_for_clean_screenshot = false;
    cam_state.screenshot_wait_timer = 0.0;
    cam_state.capture_nonce = cam_state.capture_nonce.wrapping_add(1);
    cam_state.judge_nonce = cam_state.judge_nonce.wrapping_add(1);
    touch.active_fingers.clear();
    touch.move_axis = Vec2::ZERO;
    touch.joystick_visual_offset = Vec2::ZERO;
    touch.sprint_toggled = false;
    touch.joystick_auto_sprint = false;
    touch.pending_shutter_tap = false;
}

#[allow(clippy::too_many_arguments)]
fn return_to_title_cleanly(
    commands: &mut Commands,
    dream_entities: &Query<Entity, With<DreamWorldEntity>>,
    session: &mut GameSession,
    cam_state: &mut LucidCameraState,
    comms: &mut CommsOverlayState,
    touch: &mut TouchControls,
    next_state: &mut NextState<GameState>,
    cam_fog_q: &mut Query<&mut DistanceFog, With<MainCamera>>,
) {
    session.run_id = session.run_id.wrapping_add(1);
    session.draft_config = None;
    reset_session_overlays_and_camera(session, cam_state, comms, touch);

    // Clear all dream chunks (including tilted/shrunk Awakening rooms) so Title backdrop respawns upright!
    clear_dream_world_entities(commands, dream_entities);
    session.current_chunk = ChunkCoord::new(0, 0);
    if let Some(origin) = session.director.chunks.get_mut(&ChunkCoord::new(0, 0)) {
        origin.dirty_render = true;
    }
    if let Ok(mut fog) = cam_fog_q.get_single_mut() {
        fog.color = Color::srgba(0.84, 0.88, 0.90, 1.0);
        fog.falloff = FogFalloff::Exponential { density: 0.044 };
    }
    next_state.set(GameState::Title);
}

/// Process all button interactions across every screen & overlay.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_ui_buttons(
    mut commands: Commands,
    (font, state): (Res<UiFont>, Res<State<GameState>>),
    mut next_state: ResMut<NextState<GameState>>,
    mut session: ResMut<GameSession>,
    (mut cam_state, mut comms, mut log_panel, mut toast, mut touch): (
        ResMut<LucidCameraState>,
        ResMut<CommsOverlayState>,
        ResMut<LogPanelState>,
        ResMut<ToastNotice>,
        ResMut<TouchControls>,
    ),
    (mut sfx, bridge): (ResMut<ProceduralSfx>, Res<RuntimeBridge>),
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
    dream_entities: Query<Entity, With<DreamWorldEntity>>,
    mut rig_q: Query<(&mut PlayerRig, &mut Transform)>,
    scoped_roots_q: Query<Entity, With<StateScoped<GameState>>>,
    mut cam_fog_q: Query<&mut DistanceFog, With<MainCamera>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let mut rebuild_current_screen = false;
    let in_settings = *state.get() == GameState::Settings;
    let cursor_grabbed = windows
        .get_single()
        .is_ok_and(|w| w.cursor_options.grab_mode != CursorGrabMode::None);

    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            UiAction::StartDream | UiAction::DreamAgain => {
                clear_dream_world_entities(&mut commands, &dream_entities);
                session.draft_config = None;
                session.start_fresh_dream();
                reset_session_overlays_and_camera(
                    &mut session,
                    &mut cam_state,
                    &mut comms,
                    &mut touch,
                );
                reset_player_transform(&mut rig_q, Vec3::new(0.0, 1.68, 2.2), 0.0);
                if let Ok(mut fog) = cam_fog_q.get_single_mut() {
                    fog.color = Color::srgba(0.84, 0.88, 0.90, 1.0);
                    fog.falloff = FogFalloff::Exponential { density: 0.044 };
                }
                sfx.play_intercom_throttled(&mut commands);
                next_state.set(GameState::Playing);
            }
            UiAction::CycleDifficulty => {
                if in_settings {
                    let cfg = session.editing_config_mut();
                    cfg.difficulty = cfg.difficulty.next();
                } else {
                    session.config.difficulty = session.config.difficulty.next();
                    let _ = save_player_config(&session.config);
                }
            }
            UiAction::ToggleLanguage => {
                session.active_field = None;
                session.show_virtual_kb = false;
                if in_settings {
                    let cfg = session.editing_config_mut();
                    cfg.language = cfg.language.toggle();
                } else {
                    session.config.language = session.config.language.toggle();
                    let _ = save_player_config(&session.config);
                }
                rebuild_current_screen = true;
            }
            UiAction::OpenSettings => {
                session.draft_config = Some(session.config.clone());
                session.active_field = None;
                session.show_virtual_kb = false;
                next_state.set(GameState::Settings);
            }
            UiAction::SelectSettingsTab(tab) => {
                session.settings_tab = tab;
                session.active_field = None;
                session.show_virtual_kb = false;
                rebuild_current_screen = true;
            }
            UiAction::CycleLogTier => {
                if in_settings {
                    let cfg = session.editing_config_mut();
                    cfg.log_level = cfg.log_level.next();
                } else {
                    let next = session.config.log_level.next();
                    session.config.log_level = next;
                    MaintenanceLogger::global().set_min_level(next);
                    log_panel.filter_tier = next;
                    let _ = save_player_config(&session.config);
                }
            }
            UiAction::CycleBackend => {
                let cfg = session.editing_config_mut();
                let next = cfg.backend.next();
                cfg.backend = next;
                if next != AiBackendKind::OfflineProcedural {
                    cfg.base_url = next.default_base_url().to_string();
                    cfg.model = next.default_model().to_string();
                }
            }
            UiAction::ToggleAuthMethod => {
                session.active_field = None;
                session.show_virtual_kb = false;
                let cfg = session.editing_config_mut();
                cfg.auth_method = cfg.auth_method.toggle();
                rebuild_current_screen = true;
            }
            UiAction::ToggleVision => {
                let cfg = session.editing_config_mut();
                cfg.vision_enabled = !cfg.vision_enabled;
            }
            UiAction::CycleOAuthPreset => {
                let cfg = session.editing_config_mut();
                let next = cfg.oauth.preset.next();
                let mut oauth = cfg.oauth.clone();
                next.apply_defaults(&mut oauth, cfg);
                cfg.oauth = oauth;
                cfg.auth_method = AuthMethod::OAuth;
            }
            UiAction::PresetOpenAi => apply_api_preset(
                session.editing_config_mut(),
                AiBackendKind::OpenAiCompatible,
                "https://api.openai.com/v1",
                "gpt-4o-mini",
            ),
            UiAction::PresetOpenRouter => apply_api_preset(
                session.editing_config_mut(),
                AiBackendKind::OpenAiCompatible,
                "https://openrouter.ai/api/v1",
                "openai/gpt-4o-mini",
            ),
            UiAction::PresetOllama => apply_api_preset(
                session.editing_config_mut(),
                AiBackendKind::OpenAiCompatible,
                "http://127.0.0.1:11434/v1",
                "llama3.2",
            ),
            UiAction::PresetGemini => apply_api_preset(
                session.editing_config_mut(),
                AiBackendKind::Gemini,
                AiBackendKind::Gemini.default_base_url(),
                AiBackendKind::Gemini.default_model(),
            ),
            UiAction::PresetClaude => apply_api_preset(
                session.editing_config_mut(),
                AiBackendKind::Claude,
                AiBackendKind::Claude.default_base_url(),
                AiBackendKind::Claude.default_model(),
            ),
            UiAction::ToggleTouchScheme => {
                let cfg = session.editing_config_mut();
                cfg.touch.scheme = cfg.touch.scheme.toggle();
            }
            UiAction::ToggleLeftHanded => {
                let cfg = session.editing_config_mut();
                cfg.touch.left_handed = !cfg.touch.left_handed;
            }
            UiAction::ToggleForceTouchHud => {
                let cfg = session.editing_config_mut();
                cfg.touch.force_show_touch_hud = !cfg.touch.force_show_touch_hud;
            }
            UiAction::AdjustTouchScale(dir) => {
                let cfg = session.editing_config_mut();
                cfg.touch.button_scale =
                    (cfg.touch.button_scale + dir as f32 * 0.1).clamp(0.75, 1.35);
            }
            UiAction::AdjustTouchSens(dir) => {
                let cfg = session.editing_config_mut();
                cfg.touch.look_sensitivity =
                    (cfg.touch.look_sensitivity + dir as f32 * 0.001).clamp(0.002, 0.012);
            }
            UiAction::AdjustMouseSens(dir) => {
                let cfg = session.editing_config_mut();
                cfg.mouse_sensitivity =
                    (cfg.mouse_sensitivity + dir as f32 * 0.0005).clamp(0.0008, 0.008);
            }
            UiAction::ResetArchive => {
                session.archive = SubjectArchive::default();
                let _ = save_subject_archive(&session.archive);
            }
            UiAction::FocusField(field) => {
                session.focus_field(field);
            }
            UiAction::ClearFocusedField => {
                if let Some(field) = session.active_field {
                    active_field_mut(&mut session, &mut cam_state, &mut comms, field).clear();
                }
            }
            UiAction::ToggleVirtualKb => {
                session.show_virtual_kb = !session.show_virtual_kb;
                if session.show_virtual_kb && session.active_field.is_none() {
                    if let Some(default_f) =
                        default_field_for_context(*state.get(), comms.open, &session)
                    {
                        session.focus_field(default_f);
                    }
                }
            }
            UiAction::VirtualShift => {
                session.virtual_kb_shift = !session.virtual_kb_shift;
            }
            UiAction::VirtualKey(ch) => {
                let actual = if session.virtual_kb_shift {
                    shifted_virtual_key(ch)
                } else {
                    ch
                };
                if let Some(field) = session.active_field {
                    let s = active_field_mut(&mut session, &mut cam_state, &mut comms, field);
                    if s.chars().count() < 300 {
                        s.push(actual);
                    }
                }
            }
            UiAction::VirtualBackspace => {
                if let Some(field) = session.active_field {
                    active_field_mut(&mut session, &mut cam_state, &mut comms, field).pop();
                }
            }
            UiAction::VirtualDone => {
                session.show_virtual_kb = false;
                session.virtual_kb_shift = false;
                session.active_field = None;
            }
            UiAction::StartOAuthLogin => {
                let oauth_cfg = {
                    let cfg = session.editing_config_mut();
                    cfg.auth_method = AuthMethod::OAuth;
                    if cfg.backend == AiBackendKind::OfflineProcedural {
                        cfg.backend = AiBackendKind::OpenAiCompatible;
                    }
                    cfg.oauth.clone()
                };
                bridge.spawn_oauth_login(oauth_cfg);
            }
            UiAction::ExchangeManualCode => {
                let oauth_cfg = session.editing_config().oauth.clone();
                bridge.spawn_manual_pkce_exchange(oauth_cfg, session.oauth_manual_code.clone());
            }
            UiAction::ClearOAuthToken => {
                let zh = session.editing_config().language == Language::Chinese;
                session.editing_config_mut().oauth.access_token.clear();
                session.editing_config_mut().oauth.refresh_token.clear();
                session.oauth_status = if zh {
                    "已清除本地 OAuth 令牌。".to_string()
                } else {
                    "Cleared local OAuth token.".to_string()
                };
            }
            UiAction::SaveAndReturn => {
                if let Some(draft) = session.draft_config.take() {
                    session.config = draft;
                }
                MaintenanceLogger::global().set_min_level(session.config.log_level);
                log_panel.filter_tier = session.config.log_level;
                session.active_field = None;
                session.show_virtual_kb = false;
                session.virtual_kb_shift = false;
                let _ = save_player_config(&session.config);
                next_state.set(GameState::Title);
            }
            UiAction::BackToTitle => {
                return_to_title_cleanly(
                    &mut commands,
                    &dream_entities,
                    &mut session,
                    &mut cam_state,
                    &mut comms,
                    &mut touch,
                    &mut next_state,
                    &mut cam_fog_q,
                );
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
            UiAction::ToggleCommsOverlay => {
                comms.open = !comms.open;
                if comms.open {
                    session.focus_field(ActiveTextField::TalkBackInput);
                } else {
                    session.active_field = None;
                    session.show_virtual_kb = false;
                }
            }
            UiAction::HudToggleComms => {
                if !cursor_grabbed && touch.hud_touch_debounce <= 0.0 {
                    comms.open = !comms.open;
                    if comms.open {
                        session.focus_field(ActiveTextField::TalkBackInput);
                    } else {
                        session.active_field = None;
                        session.show_virtual_kb = false;
                    }
                }
            }
            UiAction::HudToggleLog => {
                if !cursor_grabbed && touch.hud_touch_debounce <= 0.0 {
                    log_panel.visible = !log_panel.visible;
                }
            }
            UiAction::HudBackToTitle => {
                if !cursor_grabbed && touch.hud_touch_debounce <= 0.0 {
                    return_to_title_cleanly(
                        &mut commands,
                        &dream_entities,
                        &mut session,
                        &mut cam_state,
                        &mut comms,
                        &mut touch,
                        &mut next_state,
                        &mut cam_fog_q,
                    );
                }
            }
            UiAction::SendTalkBack => {
                let msg = comms.draft.trim().to_string();
                if !msg.is_empty() && !comms.awaiting_reply {
                    dispatch_talkback(&mut session, &mut comms, &bridge, msg);
                }
            }
            UiAction::SendQuickRebuttal(idx) => {
                if !comms.awaiting_reply {
                    let chips = quick_rebuttals(session.narrative.act, session.config.language);
                    let msg = chips[idx.min(2)].to_string();
                    dispatch_talkback(&mut session, &mut comms, &bridge, msg);
                }
            }
            UiAction::SelectTag(cat) => {
                cam_state.selected_tag = cat;
            }
            UiAction::SubmitJudge => {
                if !cam_state.awaiting_ai_judge {
                    session.active_field = None;
                    session.show_virtual_kb = false;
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
                session.show_virtual_kb = false;
                session.virtual_kb_shift = false;
                cam_state.pending_capture = None;
                cam_state.awaiting_ai_judge = false;
                cam_state.judge_nonce = cam_state.judge_nonce.wrapping_add(1);
                next_state.set(GameState::Playing);
            }
            UiAction::EnterBedroom => {
                clear_dream_world_entities(&mut commands, &dream_entities);
                reset_session_overlays_and_camera(
                    &mut session,
                    &mut cam_state,
                    &mut comms,
                    &mut touch,
                );
                next_state.set(GameState::Bedroom);
            }
            UiAction::CommitArchiveAndRestart => {
                let subj = session.narrative.subject_number;
                let note = session.narrative.archive_note_input.clone();
                let outcome = match session.progress.ending {
                    Some(EndingKind::FacilityTakeover) => "ADMIN_OVERRIDE",
                    _ => "ASSIMILATED",
                };
                session.archive.record_subject(subj, note, outcome);
                let _ = save_subject_archive(&session.archive);
                clear_dream_world_entities(&mut commands, &dream_entities);
                session.start_fresh_dream();
                reset_session_overlays_and_camera(
                    &mut session,
                    &mut cam_state,
                    &mut comms,
                    &mut touch,
                );
                reset_player_transform(&mut rig_q, Vec3::new(0.0, 1.68, 2.2), 0.0);
                if let Ok(mut fog) = cam_fog_q.get_single_mut() {
                    fog.color = Color::srgba(0.84, 0.88, 0.90, 1.0);
                    fog.falloff = FogFalloff::Exponential { density: 0.044 };
                }
                sfx.play_intercom_throttled(&mut commands);
                next_state.set(GameState::Playing);
            }
            UiAction::CommitAdminAndWake => {
                let subj = session.narrative.subject_number;
                let note = session.narrative.archive_note_input.clone();
                session.archive.record_subject(subj, note, "ADMIN_OVERRIDE");
                let _ = save_subject_archive(&session.archive);
                clear_dream_world_entities(&mut commands, &dream_entities);
                reset_session_overlays_and_camera(
                    &mut session,
                    &mut cam_state,
                    &mut comms,
                    &mut touch,
                );
                next_state.set(GameState::Bedroom);
            }
        }
    }

    if rebuild_current_screen {
        for e in &scoped_roots_q {
            commands.entity(e).despawn_recursive();
        }
        match *state.get() {
            GameState::Title => build_title_ui(&mut commands, &font, &session),
            GameState::Settings => build_settings_ui(&mut commands, &font, &session),
            _ => {}
        }
    }
}

fn dispatch_talkback(
    session: &mut GameSession,
    comms: &mut CommsOverlayState,
    bridge: &RuntimeBridge,
    msg: String,
) {
    comms.draft.clear();
    comms.awaiting_reply = true;
    session.show_virtual_kb = false;
    session.narrative.push_player_line(&msg);
    log_event(
        LogLevel::Info,
        "comms",
        format!(
            "Subject #{:03} replied: {msg}",
            session.narrative.subject_number
        ),
    );
    bridge.spawn_overseer_talkback(
        session.run_id,
        session.config.clone(),
        session.narrative.clone(),
        session.stamina.heart_rate_bpm,
        msg,
    );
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

/// Dirty-checked refresh for all dynamic text labels and revision-cached log snapshots.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_dynamic_labels(
    state: Res<State<GameState>>,
    mut session: ResMut<GameSession>,
    (cam_state, toast, touch, log_panel, comms): (
        Res<LucidCameraState>,
        Res<ToastNotice>,
        Res<TouchControls>,
        Res<LogPanelState>,
        Res<CommsOverlayState>,
    ),
    mut labels: Query<(&DynamicLabel, &mut Text, &mut TextColor)>,
) {
    let current_state = *state.get();
    let edit_cfg = session.editing_config().clone();
    let lang = edit_cfg.language;
    let chips = quick_rebuttals(session.narrative.act, lang);

    // Check log revision once per frame (zero mutex/allocation overhead when logs are unchanged!)
    let current_log_rev = MaintenanceLogger::global().revision();
    let log_dirty = log_panel.visible
        && (current_log_rev != session.last_log_revision
            || log_panel.filter_tier != session.last_log_filter);
    let cached_log_body = if log_dirty {
        session.last_log_revision = current_log_rev;
        session.last_log_filter = log_panel.filter_tier;
        let entries = MaintenanceLogger::global().snapshot(log_panel.filter_tier, 16);
        Some(if entries.is_empty() {
            "(no entries)".to_string()
        } else {
            entries
                .iter()
                .map(|e| e.format_line())
                .collect::<Vec<_>>()
                .join("\n")
        })
    } else {
        None
    };

    for (label, mut text, mut color) in &mut labels {
        match *label {
            DynamicLabel::TitleDifficulty => {
                set_text_if_changed(
                    &mut text,
                    &format!("DIFFICULTY: {}", edit_cfg.difficulty.label()),
                );
            }
            DynamicLabel::TitleLogTier => {
                set_text_if_changed(&mut text, &format!("LOG: {}", edit_cfg.log_level.label()));
            }
            DynamicLabel::TitleLanguage | DynamicLabel::SettingsLanguage => {
                set_text_if_changed(&mut text, &format!("LANG: {}", lang.label()));
            }
            DynamicLabel::TitleAiStatus => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{} #{:03} | {} | {}",
                        tr(lang, "受试者", "Subject"),
                        session.archive.next_subject_number,
                        session.config.backend.label(),
                        session.config.redacted_credential_summary()
                    ),
                );
            }
            DynamicLabel::SettingsBackend => {
                set_text_if_changed(&mut text, &format!("Backend: {}", edit_cfg.backend.label()));
            }
            DynamicLabel::SettingsAuthMethod => {
                set_text_if_changed(
                    &mut text,
                    &format!("Auth: {}", edit_cfg.auth_method.label()),
                );
            }
            DynamicLabel::SettingsVision => {
                set_text_if_changed(
                    &mut text,
                    if edit_cfg.vision_enabled {
                        "Vision: ON"
                    } else {
                        "Vision: OFF"
                    },
                );
            }
            DynamicLabel::SettingsOAuthPreset => {
                set_text_if_changed(
                    &mut text,
                    &format!("Preset: {}", edit_cfg.oauth.preset.label()),
                );
            }
            DynamicLabel::SettingsOAuthStatus => {
                let tok = if edit_cfg.oauth.access_token.is_empty() {
                    "no token".to_string()
                } else {
                    format!("token={}", redact_secret(&edit_cfg.oauth.access_token))
                };
                let next = if let Some((url, code)) = &session.oauth_device_prompt {
                    format!(
                        "{} | CODE: {} @ {} ({})",
                        session.oauth_status, code, url, tok
                    )
                } else {
                    format!("{} ({})", session.oauth_status, tok)
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::SettingsTouchScheme => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {}",
                        tr(lang, "触控方案", "Scheme"),
                        edit_cfg.touch.scheme.label(lang)
                    ),
                );
            }
            DynamicLabel::SettingsLeftHanded => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {}",
                        tr(lang, "左右手互换", "Left-Handed"),
                        if edit_cfg.touch.left_handed {
                            "ON"
                        } else {
                            "OFF"
                        }
                    ),
                );
            }
            DynamicLabel::SettingsForceTouch => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {}",
                        tr(lang, "强制显示触控", "Touch HUD"),
                        if edit_cfg.touch.force_show_touch_hud {
                            "ON"
                        } else {
                            "AUTO"
                        }
                    ),
                );
            }
            DynamicLabel::SettingsTouchScale => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {:.0}%",
                        tr(lang, "触控按键缩放", "Touch Scale"),
                        edit_cfg.touch.button_scale * 100.0
                    ),
                );
            }
            DynamicLabel::SettingsTouchSens => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {:.1}",
                        tr(lang, "触控转向灵敏度", "Touch Look Sens"),
                        edit_cfg.touch.look_sensitivity * 1000.0
                    ),
                );
            }
            DynamicLabel::SettingsMouseSens => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: {:.1}",
                        tr(lang, "鼠标灵敏度", "Mouse Sens"),
                        edit_cfg.mouse_sensitivity * 1000.0
                    ),
                );
            }
            DynamicLabel::SettingsArchiveInfo => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{}: #{:03} | {}: {}",
                        tr(lang, "下一位受试者编号", "Next Subject ID"),
                        session.archive.next_subject_number,
                        tr(lang, "已归档前任记录", "Archived Predecessors"),
                        session.archive.entries.len()
                    ),
                );
            }
            DynamicLabel::FieldText(f) => {
                let focused = session.active_field == Some(f);
                let val = field_display_value(&session, &cam_state, &comms, f, focused);
                let next = if focused {
                    format!("{val}{}_", session.ime_preedit)
                } else {
                    val
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::HudActAndStats => {
                let next = if current_state == GameState::Bedroom {
                    tr(lang, "现实清晨卧室", "REALITY BEDROOM").to_string()
                } else {
                    format!(
                        "{} | {}/{} | {} {:.0}%",
                        act_title(session.narrative.act, lang),
                        session.progress.flaw_count(),
                        TARGET_FLAWS,
                        tr(lang, "同化", "ASSIM"),
                        session.progress.assimilation
                    )
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::HudStaminaText => {
                let status = if session.stamina.exhausted {
                    tr(lang, "力竭(停步快回)", "EXHAUSTED")
                } else if session.stamina.current < 25.0 {
                    tr(lang, "乳酸疲劳", "FATIGUED")
                } else {
                    tr(lang, "平稳", "STEADY")
                };
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "{} {:.0}% | {:.0} BPM | {}",
                        tr(lang, "体力", "STA"),
                        session.stamina.current,
                        session.stamina.heart_rate_bpm,
                        status
                    ),
                );
                let next_col = if session.stamina.exhausted {
                    Color::srgb(1.0, 0.35, 0.35)
                } else if session.stamina.current < 25.0 {
                    Color::srgb(1.0, 0.78, 0.34)
                } else {
                    Color::srgb(0.64, 0.92, 0.96)
                };
                set_color_if_changed(&mut color.0, next_col);
            }
            DynamicLabel::HudAmbient => {
                set_text_if_changed(&mut text, &session.current_ambient);
            }
            DynamicLabel::HudToast => {
                if toast.timer > 0.0 {
                    set_text_if_changed(&mut text, &toast.text);
                    set_color_if_changed(&mut color.0, toast.color);
                } else if !text.0.is_empty() {
                    text.0.clear();
                }
            }
            DynamicLabel::IntercomHeader => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "A.R.I.A. [{}]  |  #{:03}  |  {} {:.0}%",
                        session.narrative.mood.badge(lang),
                        session.narrative.subject_number,
                        tr(lang, "破防度", "INSTABILITY"),
                        session.narrative.instability
                    ),
                );
            }
            DynamicLabel::IntercomBody => {
                set_text_if_changed(&mut text, &session.narrative.current_broadcast);
            }
            DynamicLabel::ViewfinderTarget => {
                set_text_if_changed(&mut text, &cam_state.scanned_label);
            }
            DynamicLabel::ViewfinderSign => {
                let s = cam_state.scanned_sign_text.as_deref().unwrap_or("");
                set_text_if_changed(&mut text, s);
            }
            DynamicLabel::JudgeStatus => {
                let next = if cam_state.awaiting_ai_judge {
                    tr(
                        lang,
                        "正在交由 A.R.I.A. / AI 裁判裁决...",
                        "Consulting AI Judge...",
                    )
                } else {
                    tr(
                        lang,
                        "选择异常类别或输入理由，点击提交（按 KB 可呼出内置键盘）",
                        "Pick a tag or type a reason, then Submit (tap KB for touch keyboard)",
                    )
                };
                set_text_if_changed(&mut text, next);
            }
            DynamicLabel::JudgeReasonText => {
                let focused = session.active_field == Some(ActiveTextField::JudgeReason);
                let next = if focused {
                    format!("{}{}_", cam_state.reason_input, session.ime_preedit)
                } else if cam_state.reason_input.is_empty() {
                    tr(
                        lang,
                        "（点此输入补充理由）",
                        "(tap to type optional reason)",
                    )
                    .to_string()
                } else {
                    cam_state.reason_input.clone()
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::CommsHeader => {
                set_text_if_changed(
                    &mut text,
                    &format!(
                        "A.R.I.A. [{}] — {} {:.0}%",
                        session.narrative.mood.badge(lang),
                        tr(lang, "破防度", "INSTABILITY"),
                        session.narrative.instability
                    ),
                );
            }
            DynamicLabel::CommsAriaLast => {
                let next = if comms.awaiting_reply {
                    tr(lang, "A.R.I.A. 正在回应中...", "A.R.I.A. is responding...").to_string()
                } else {
                    format!("A.R.I.A.: {}", session.narrative.current_broadcast)
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::CommsDraftText => {
                let focused = session.active_field == Some(ActiveTextField::TalkBackInput);
                let next = if focused {
                    format!("{}{}_", comms.draft, session.ime_preedit)
                } else if comms.draft.is_empty() {
                    tr(
                        lang,
                        "（点此打字回怼 A.R.I.A.，或直接点上方快捷反驳）",
                        "(tap to type a reply, or pick a quick rebuttal above)",
                    )
                    .to_string()
                } else {
                    comms.draft.clone()
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::CommsSendBtn => {
                set_text_if_changed(&mut text, tr(lang, "发送回怼", "SEND REPLY"));
            }
            DynamicLabel::CommsCloseBtn => {
                set_text_if_changed(&mut text, tr(lang, "关闭", "CLOSE"));
            }
            DynamicLabel::QuickRebuttal(i) => {
                set_text_if_changed(&mut text, chips[i.min(2)]);
            }
            DynamicLabel::EndingNoteText => {
                let focused = session.active_field == Some(ActiveTextField::EndingNoteInput);
                let s = &session.narrative.archive_note_input;
                let next = if focused {
                    format!("{s}{}_", session.ime_preedit)
                } else if s.is_empty() {
                    tr(
                        lang,
                        "（点此输入留给下一位受试者的警告涂鸦/广播）",
                        "(tap to leave your warning for the next Subject)",
                    )
                    .to_string()
                } else {
                    s.clone()
                };
                set_text_if_changed(&mut text, &next);
            }
            DynamicLabel::AwakeningLiveFeed => {
                set_text_if_changed(
                    &mut text,
                    &format!("A.R.I.A.: {}", session.narrative.current_broadcast),
                );
            }
            DynamicLabel::LogHeader => {
                if log_panel.visible {
                    let path = MaintenanceLogger::global()
                        .log_file_path()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "RAM".to_string());
                    set_text_if_changed(
                        &mut text,
                        &format!("LOGS [{}] | {}", log_panel.filter_tier.label(), path),
                    );
                }
            }
            DynamicLabel::LogBody => {
                if let Some(body) = &cached_log_body {
                    set_text_if_changed(&mut text, body);
                }
            }
            DynamicLabel::LogTierBtn => {
                set_text_if_changed(&mut text, tr(lang, "级别", "TIER"));
            }
            DynamicLabel::LogClearBtn => {
                set_text_if_changed(&mut text, tr(lang, "清空", "CLEAR"));
            }
            DynamicLabel::TouchSprintText => {
                set_text_if_changed(
                    &mut text,
                    if touch.sprint_toggled || touch.joystick_auto_sprint {
                        "RUN ●"
                    } else {
                        "RUN"
                    },
                );
            }
            DynamicLabel::TouchCameraText => {
                set_text_if_changed(&mut text, if cam_state.raised { "CAM ●" } else { "CAM" });
            }
            DynamicLabel::VirtualKbKey(ch) => {
                let displayed = if session.virtual_kb_shift {
                    shifted_virtual_key(ch)
                } else {
                    ch
                };
                let mut buf = [0u8; 4];
                set_text_if_changed(&mut text, displayed.encode_utf8(&mut buf));
            }
            DynamicLabel::VirtualShiftBtn => {
                set_text_if_changed(
                    &mut text,
                    if session.virtual_kb_shift {
                        "SHIFT ●"
                    } else {
                        "SHIFT"
                    },
                );
            }
        }
    }
}

/// Update HUD progress bars, camera viewfinder, pixel-centered reticle, crosshair, intercom,
/// and touch HUD using ONE unified `ParamSet` (8 queries, structurally immune to B0001!).
#[allow(clippy::type_complexity)]
pub fn update_hud_bars_and_camera_overlays(
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
    touch: Res<TouchControls>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<StaminaBarFill>>,
        Query<&mut Node, With<InstabilityBarFill>>,
        Query<&mut Node, With<ViewfinderRoot>>,
        Query<&mut Node, With<ViewfinderReticleRoot>>,
        Query<&mut Node, With<CrosshairRoot>>,
        Query<&mut Node, With<IntercomBannerRoot>>,
        Query<&mut Node, With<TouchHudRoot>>,
        Query<&mut Node, With<JoystickKnob>>,
    )>,
) {
    let clean_shot = cam_state.waiting_for_clean_screenshot;
    let show_viewfinder = cam_state.raised && !clean_shot && !session.progress.sixth_flaw_found;

    if let Ok(mut bar_node) = nodes.p0().get_single_mut() {
        let w = Val::Percent(session.stamina.current.clamp(0.0, 100.0));
        if bar_node.width != w {
            bar_node.width = w;
        }
    }
    if let Ok(mut ib) = nodes.p1().get_single_mut() {
        let w = Val::Percent(session.narrative.instability.clamp(0.0, 100.0));
        if ib.width != w {
            ib.width = w;
        }
    }
    if let Ok(mut vf) = nodes.p2().get_single_mut() {
        set_display_if_changed(
            &mut vf,
            if show_viewfinder {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut ret) = nodes.p3().get_single_mut() {
        set_display_if_changed(
            &mut ret,
            if show_viewfinder {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut crosshair) = nodes.p4().get_single_mut() {
        set_display_if_changed(
            &mut crosshair,
            if !cam_state.raised && !clean_shot && !session.progress.sixth_flaw_found {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut ic) = nodes.p5().get_single_mut() {
        set_display_if_changed(
            &mut ic,
            if !clean_shot
                && session.narrative.broadcast_timer > 0.0
                && !session.narrative.current_broadcast.is_empty()
            {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut tr_node) = nodes.p6().get_single_mut() {
        set_display_if_changed(
            &mut tr_node,
            if touch.show_touch_hud && !clean_shot && !session.progress.sixth_flaw_found {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut knob) = nodes.p7().get_single_mut() {
        let lx = Val::Px(touch.joystick_visual_offset.x);
        let ly = Val::Px(touch.joystick_visual_offset.y);
        if knob.left != lx {
            knob.left = lx;
        }
        if knob.top != ly {
            knob.top = ly;
        }
    }
}

/// Update persistent & state-scoped modal overlays (Logs, Comms, Virtual KB, Bedroom Epilogue,
/// and Toast Banner) using ONE unified `ParamSet` (structurally immune to B0001!).
#[allow(clippy::type_complexity)]
pub fn update_modal_overlays(
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
    toast: Res<ToastNotice>,
    log_panel: Res<LogPanelState>,
    comms: Res<CommsOverlayState>,
    mut modals: ParamSet<(
        Query<&mut Node, With<LogOverlayRoot>>,
        Query<(&mut Node, Option<&CommsOverlayRoot>), With<KbShiftableContainer>>,
        Query<&mut Node, With<VirtualKbRoot>>,
        Query<&mut Node, With<BedroomEpilogueCard>>,
        Query<&mut Node, With<ToastBannerRoot>>,
    )>,
) {
    if let Ok(mut lr) = modals.p0().get_single_mut() {
        set_display_if_changed(
            &mut lr,
            if log_panel.visible {
                Display::Flex
            } else {
                Display::None
            },
        );
    }

    // Shift Settings/Judging/Awakening/Comms cards to top-aligned whenever [KB] is visible!
    let target_align = if session.show_virtual_kb {
        AlignItems::FlexStart
    } else {
        AlignItems::Center
    };
    let target_top_pad = if session.show_virtual_kb {
        Val::Px(8.0)
    } else {
        Val::Px(0.0)
    };
    for (mut node, is_comms) in &mut modals.p1() {
        if is_comms.is_some() {
            set_display_if_changed(
                &mut node,
                if comms.open {
                    Display::Flex
                } else {
                    Display::None
                },
            );
        }
        if node.align_items != target_align {
            node.align_items = target_align;
        }
        if node.padding.top != target_top_pad {
            node.padding.top = target_top_pad;
        }
    }
    if let Ok(mut kb) = modals.p2().get_single_mut() {
        set_display_if_changed(
            &mut kb,
            if session.show_virtual_kb {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut ep) = modals.p3().get_single_mut() {
        set_display_if_changed(
            &mut ep,
            if session.progress.sixth_flaw_found {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if let Ok(mut tb) = modals.p4().get_single_mut() {
        let show_toast =
            toast.timer > 0.0 && !toast.text.is_empty() && !cam_state.waiting_for_clean_screenshot;
        set_display_if_changed(
            &mut tb,
            if show_toast {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
}

/// Update dynamic UI colors & selection borders using disjoint `ParamSet`s for
/// `BackgroundColor` and `BorderColor` (zero fragile `Without<T>` chains, immune to B0001!).
#[allow(clippy::type_complexity)]
pub fn update_ui_colors_and_highlights(
    session: Res<GameSession>,
    cam_state: Res<LucidCameraState>,
    mut bgs: ParamSet<(
        Query<&mut BackgroundColor, With<StaminaBarFill>>,
        Query<&mut BackgroundColor, With<ShutterFlashOverlay>>,
        Query<&mut BackgroundColor, With<BacklashOverlay>>,
        Query<(&UiAction, &mut BackgroundColor), With<Button>>,
    )>,
    mut borders: ParamSet<(
        Query<&mut BorderColor, With<BacklashOverlay>>,
        Query<(&FieldButtonMarker, &mut BorderColor)>,
    )>,
) {
    if let Ok(mut bar_bg) = bgs.p0().get_single_mut() {
        let next_col = if session.stamina.exhausted {
            Color::srgb(0.95, 0.24, 0.26)
        } else if session.stamina.current < 25.0 {
            Color::srgb(0.96, 0.68, 0.22)
        } else {
            Color::srgb(0.30, 0.88, 0.84)
        };
        set_color_if_changed(&mut bar_bg.0, next_col);
    }

    if let Ok(mut flash_bg) = bgs.p1().get_single_mut() {
        let alpha = (cam_state.flash_timer / 0.25).clamp(0.0, 1.0) * 0.82;
        set_color_if_changed(&mut flash_bg.0, Color::srgba(1.0, 1.0, 1.0, alpha));
    }

    let pulse = (session.progress.backlash_timer / 2.6).clamp(0.0, 1.0);
    let assim_edge = (session.progress.assimilation / 100.0).clamp(0.0, 1.0) * 0.25;
    if let Ok(mut bg) = bgs.p2().get_single_mut() {
        set_color_if_changed(&mut bg.0, Color::srgba(0.65, 0.05, 0.10, pulse * 0.26));
    }
    for (action, mut bg) in &mut bgs.p3() {
        if let UiAction::SelectTag(cat) = *action {
            let next = if cam_state.selected_tag == cat {
                Color::srgb(0.18, 0.56, 0.64)
            } else {
                Color::srgb(0.14, 0.24, 0.30)
            };
            set_color_if_changed(&mut bg.0, next);
        } else if matches!(*action, UiAction::VirtualShift) {
            let next = if session.virtual_kb_shift {
                Color::srgb(0.18, 0.54, 0.64)
            } else {
                Color::srgb(0.22, 0.28, 0.36)
            };
            set_color_if_changed(&mut bg.0, next);
        }
    }

    if let Ok(mut border) = borders.p0().get_single_mut() {
        set_color_if_changed(
            &mut border.0,
            Color::srgba(0.95, 0.14, 0.20, (pulse * 0.8 + assim_edge).min(0.9)),
        );
    }
    for (marker, mut border) in &mut borders.p1() {
        let next = if session.active_field == Some(marker.0) {
            Color::srgb(0.40, 0.96, 0.90)
        } else {
            Color::srgba(0.45, 0.60, 0.68, 0.45)
        };
        set_color_if_changed(&mut border.0, next);
    }
}

fn field_display_value(
    session: &GameSession,
    cam_state: &LucidCameraState,
    comms: &CommsOverlayState,
    field: ActiveTextField,
    focused: bool,
) -> String {
    let cfg = session.editing_config();
    match field {
        ActiveTextField::BaseUrl => cfg.base_url.clone(),
        ActiveTextField::Model => cfg.model.clone(),
        ActiveTextField::ApiKey => {
            if focused {
                cfg.api_key.clone()
            } else {
                redact_secret(&cfg.api_key)
            }
        }
        ActiveTextField::OAuthClientId => cfg.oauth.client_id.clone(),
        ActiveTextField::OAuthClientSecret => {
            if focused {
                cfg.oauth.client_secret.clone()
            } else {
                redact_secret(&cfg.oauth.client_secret)
            }
        }
        ActiveTextField::OAuthAuthUrl => cfg.oauth.auth_url.clone(),
        ActiveTextField::OAuthTokenUrl => cfg.oauth.token_url.clone(),
        ActiveTextField::OAuthManualCode => session.oauth_manual_code.clone(),
        ActiveTextField::JudgeReason => cam_state.reason_input.clone(),
        ActiveTextField::TalkBackInput => comms.draft.clone(),
        ActiveTextField::EndingNoteInput => session.narrative.archive_note_input.clone(),
    }
}
