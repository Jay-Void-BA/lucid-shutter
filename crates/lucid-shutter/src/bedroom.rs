use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use dream_core::blueprint::{AnomalyKind, ChunkCoord, PropKind};
use dream_core::logging::{log_event, LogLevel};
use dream_core::narrative::{bedroom_aria_whisper, Language};

use crate::app_state::{GameSession, ToastNotice};
use crate::player::{reset_player_transform, MainCamera, PlayerRig};
use crate::world_render::{BackwardsClockHand, InspectableTarget};

/// Marker for the serene Reality Morning Bedroom scene (with the hidden 6th Flaw easter egg).
#[derive(Component)]
pub struct BedroomEntity;

#[allow(clippy::too_many_arguments)]
pub fn enter_reality_bedroom(
    mut commands: Commands,
    mut clear_color: ResMut<ClearColor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut session: ResMut<GameSession>,
    mut toast: ResMut<ToastNotice>,
    mut rig_q: Query<(&mut PlayerRig, &mut Transform)>,
    mut cam_q: Query<&mut DistanceFog, With<MainCamera>>,
) {
    log_event(
        LogLevel::Info,
        "bedroom",
        "entered Reality Morning Bedroom epilogue (hidden 6th flaw active)",
    );
    clear_color.0 = Color::srgb(0.96, 0.91, 0.83);
    reset_player_transform(&mut rig_q, Vec3::new(0.0, 1.68, 2.3), 0.0);

    if let Ok(mut fog) = cam_q.get_single_mut() {
        fog.color = Color::srgba(0.96, 0.91, 0.83, 1.0);
        fog.falloff = FogFalloff::Exponential { density: 0.015 };
    }

    let lang = session.config.language;
    session
        .narrative
        .push_broadcast(bedroom_aria_whisper(lang), 8.5);
    toast.show(
        match lang {
            Language::Chinese => "清晨的阳光洒满卧室。你醒了……对吧？",
            Language::English => "Morning light fills your bedroom. You woke up... didn't you?",
        },
        Color::srgb(0.96, 0.90, 0.72),
        5.5,
    );

    let floor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.66, 0.50, 0.35),
        perceptual_roughness: 0.65,
        ..default()
    });
    let wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.92, 0.86),
        perceptual_roughness: 0.82,
        ..default()
    });
    let duvet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.34, 0.48),
        perceptual_roughness: 0.85,
        ..default()
    });
    let pillow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.96, 0.94),
        perceptual_roughness: 0.85,
        ..default()
    });
    let sun_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.95, 0.78),
        emissive: LinearRgba::new(2.0, 1.8, 1.3, 1.0),
        ..default()
    });
    let calendar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.93, 0.90),
        ..default()
    });
    let red_accent = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.22, 0.22),
        ..default()
    });

    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(8.0, 8.0))),
        MeshMaterial3d(floor_mat.clone()),
    ));
    for (pos, size) in [
        (Vec3::new(0.0, 1.8, -4.0), Vec3::new(8.0, 3.6, 0.2)),
        (Vec3::new(0.0, 1.8, 4.0), Vec3::new(8.0, 3.6, 0.2)),
        (Vec3::new(-4.0, 1.8, 0.0), Vec3::new(0.2, 3.6, 8.0)),
        (Vec3::new(4.0, 1.8, 0.0), Vec3::new(0.2, 3.6, 8.0)),
        (Vec3::new(0.0, 3.6, 0.0), Vec3::new(8.0, 0.2, 8.0)),
    ] {
        commands.spawn((
            BedroomEntity,
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_translation(pos),
        ));
    }

    commands.spawn((
        BedroomEntity,
        PointLight {
            intensity: 2_200_000.0,
            color: Color::srgb(1.0, 0.93, 0.80),
            range: 20.0,
            ..default()
        },
        Transform::from_xyz(2.8, 2.9, 0.5),
    ));

    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Cuboid::new(0.12, 1.6, 2.2))),
        MeshMaterial3d(sun_mat.clone()),
        Transform::from_xyz(3.88, 1.9, -0.4),
    ));

    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Cuboid::new(2.0, 0.52, 2.5))),
        MeshMaterial3d(duvet_mat),
        Transform::from_xyz(-2.4, 0.26, -1.6),
    ));
    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Cuboid::new(1.5, 0.18, 0.55))),
        MeshMaterial3d(pillow_mat.clone()),
        Transform::from_xyz(-2.4, 0.60, -2.5),
    ));

    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Cuboid::new(1.6, 0.76, 0.78))),
        MeshMaterial3d(floor_mat),
        Transform::from_xyz(1.9, 0.38, -3.2),
    ));

    // Hidden 6th Flaw #1: Wall Calendar reading FEB 30
    let cal_sign = match lang {
        Language::Chinese => "挂历：星期二 —— 2 月 30 日",
        Language::English => "WALL CALENDAR: TUESDAY — FEBRUARY 30",
    };
    commands
        .spawn((
            BedroomEntity,
            Transform::from_xyz(0.0, 1.85, -3.86),
            Visibility::default(),
            InspectableTarget {
                chunk: ChunkCoord::new(0, 0),
                prop_id: Some("bedroom_feb30_calendar".to_string()),
                prop_kind: Some(PropKind::Plaque),
                anomaly: AnomalyKind::SemanticPlaque,
                sign_text: Some(cal_sign.to_string()),
                flaw_hint: Some("February 30 does not exist in waking reality".to_string()),
                half_extents: Vec3::new(0.65, 0.72, 0.35),
                is_bedroom_sixth_flaw: true,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.76, 0.92, 0.05))),
                MeshMaterial3d(calendar_mat),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.76, 0.22, 0.06))),
                MeshMaterial3d(red_accent.clone()),
                Transform::from_xyz(0.0, 0.35, 0.01),
            ));
        });

    // Hidden 6th Flaw #2: Backwards Bedroom Wall Clock
    let clk_sign = match lang {
        Language::Chinese => "卧室挂钟 —— 指针正悄悄逆时针转动",
        Language::English => "BEDROOM CLOCK — HAND MOVING COUNTER-CLOCKWISE",
    };
    commands
        .spawn((
            BedroomEntity,
            Transform::from_xyz(-1.35, 2.25, -3.86),
            Visibility::default(),
            InspectableTarget {
                chunk: ChunkCoord::new(0, 0),
                prop_id: Some("bedroom_backwards_clock".to_string()),
                prop_kind: Some(PropKind::WallClock),
                anomaly: AnomalyKind::BackwardsClock,
                sign_text: Some(clk_sign.to_string()),
                flaw_hint: Some("Even here, time still runs backwards".to_string()),
                half_extents: Vec3::new(0.55, 0.55, 0.35),
                is_bedroom_sixth_flaw: true,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.38, 0.06))),
                MeshMaterial3d(pillow_mat),
                Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.04, 0.28, 0.03))),
                MeshMaterial3d(red_accent),
                Transform::from_xyz(0.0, 0.0, 0.05),
                BackwardsClockHand { speed: 1.8 },
            ));
        });

    // Hidden 6th Flaw #3: Wrong-angle morning sunbeam
    let sun_sign = match lang {
        Language::Chinese => "晨光光斑的方向与窗户完全相反",
        Language::English => "SUNLIGHT PATCH FALLS AT AN IMPOSSIBLE ANGLE",
    };
    commands.spawn((
        BedroomEntity,
        Mesh3d(meshes.add(Cuboid::new(1.8, 0.02, 1.4))),
        MeshMaterial3d(sun_mat),
        Transform::from_xyz(2.1, 0.02, 1.2),
        InspectableTarget {
            chunk: ChunkCoord::new(0, 0),
            prop_id: Some("bedroom_wrong_sunbeam".to_string()),
            prop_kind: Some(PropKind::Plaque),
            anomaly: AnomalyKind::InvertedShadow,
            sign_text: Some(sun_sign.to_string()),
            flaw_hint: Some("Morning sunlight bends away from the window".to_string()),
            half_extents: Vec3::new(0.95, 0.35, 0.8),
            is_bedroom_sixth_flaw: true,
        },
    ));
}

pub fn exit_reality_bedroom(
    mut commands: Commands,
    mut clear_color: ResMut<ClearColor>,
    entities: Query<Entity, With<BedroomEntity>>,
) {
    for entity in &entities {
        commands.entity(entity).despawn_recursive();
    }
    clear_color.0 = Color::srgb(0.84, 0.88, 0.90);
}
