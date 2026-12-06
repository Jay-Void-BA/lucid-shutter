use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use dream_core::blueprint::{AnomalyKind, ChunkBlueprint, ChunkCoord, PropKind, RoomTheme};
use dream_core::director::ChunkLifecycle;
use dream_core::flaw::AwakeningKind;
use dream_core::CHUNK_SIZE;

use crate::app_state::{GameSession, GameState};

/// Marker for all dynamically spawned 3D dream-world entities (cleared on dream reset/bedroom).
#[derive(Component)]
pub struct DreamWorldEntity;

#[derive(Component)]
pub struct ChunkRoot {
    pub coord: ChunkCoord,
}

#[derive(Component)]
pub struct WeavingVisual {
    pub coord: ChunkCoord,
}

#[derive(Component)]
pub struct PendingVoidBeacon {
    pub base_y: f32,
    pub phase: f32,
}

/// Analytic 3D bounding box for pinpoint Lucid Camera raycasting across all platforms.
#[derive(Component, Clone)]
pub struct InspectableTarget {
    pub chunk: ChunkCoord,
    pub prop_id: Option<String>,
    pub prop_kind: Option<PropKind>,
    pub anomaly: AnomalyKind,
    pub sign_text: Option<String>,
    pub flaw_hint: Option<String>,
    pub half_extents: Vec3,
    pub is_bedroom_sixth_flaw: bool,
}

#[derive(Component)]
pub struct FloatingAnomaly {
    pub base_y: f32,
    pub phase: f32,
}

#[derive(Component)]
pub struct BackwardsClockHand {
    pub speed: f32,
}

/// Simple 2D XZ solid wall collider segment (doorways are left open for smooth passage).
#[derive(Component)]
pub struct WallCollider {
    pub min: Vec2,
    pub max: Vec2,
}

/// Shared procedurally generated PBR textures and materials (zero external image files).
#[derive(Resource)]
pub struct ProceduralAssets {
    pub pool_tile_tex: Handle<Image>,
    pub checkered_tex: Handle<Image>,
    pub hall_tex: Handle<Image>,
    pub weaving_mat: Handle<StandardMaterial>,
    pub void_beacon_mat: Handle<StandardMaterial>,
    pub metal_mat: Handle<StandardMaterial>,
    pub wood_mat: Handle<StandardMaterial>,
    pub shadow_mat: Handle<StandardMaterial>,
    pub light_panel_mat: Handle<StandardMaterial>,
    pub plaque_mat: Handle<StandardMaterial>,
    pub exit_mat: Handle<StandardMaterial>,
    pub plant_mat: Handle<StandardMaterial>,
}

pub fn setup_procedural_assets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let pool_tile_tex = images.add(build_tile_texture(
        [182, 224, 228, 255],
        [136, 178, 186, 255],
        16,
    ));
    let checkered_tex = images.add(build_checker_texture(
        [232, 228, 218, 255],
        [72, 76, 82, 255],
        32,
    ));
    let hall_tex = images.add(build_tile_texture(
        [218, 210, 174, 255],
        [190, 182, 148, 255],
        32,
    ));

    let weaving_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.92, 1.0, 0.42),
        emissive: LinearRgba::new(0.25, 0.85, 1.15, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let void_beacon_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.92, 0.98, 1.0, 0.65),
        emissive: LinearRgba::new(0.75, 1.1, 1.3, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let metal_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.74, 0.78, 0.82),
        metallic: 0.75,
        perceptual_roughness: 0.3,
        ..default()
    });
    let wood_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.56, 0.42, 0.30),
        perceptual_roughness: 0.72,
        ..default()
    });
    let shadow_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.03, 0.04, 0.06, 0.85),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let light_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.98, 0.99, 1.0),
        emissive: LinearRgba::new(2.2, 2.3, 2.1, 1.0),
        ..default()
    });
    let plaque_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.20, 0.26),
        emissive: LinearRgba::new(0.06, 0.14, 0.20, 1.0),
        perceptual_roughness: 0.4,
        ..default()
    });
    let exit_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.18, 0.18),
        emissive: LinearRgba::new(1.6, 0.22, 0.18, 1.0),
        ..default()
    });
    let plant_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.52, 0.32),
        perceptual_roughness: 0.8,
        ..default()
    });

    commands.insert_resource(ProceduralAssets {
        pool_tile_tex,
        checkered_tex,
        hall_tex,
        weaving_mat,
        void_beacon_mat,
        metal_mat,
        wood_mat,
        shadow_mat,
        light_panel_mat,
        plaque_mat,
        exit_mat,
        plant_mat,
    });
}

fn build_tile_texture(fill: [u8; 4], grout: [u8; 4], cell: usize) -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let is_grout = x % cell == 0 || y % cell == 0;
            let px = if is_grout { grout } else { fill };
            data.extend_from_slice(&px);
        }
    }
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn build_checker_texture(a: [u8; 4], b: [u8; 4], cell: usize) -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let even = ((x / cell) + (y / cell)) % 2 == 0;
            let px = if even { a } else { b };
            data.extend_from_slice(&px);
        }
    }
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Synchronize dirty chunks from `DreamDirector` into live Bevy 3D meshes and colliders.
pub fn sync_dream_chunks(
    mut commands: Commands,
    mut session: ResMut<GameSession>,
    assets: Res<ProceduralAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing_roots: Query<(Entity, &ChunkRoot)>,
) {
    let dirty_coords: Vec<ChunkCoord> = session
        .director
        .chunks
        .values()
        .filter(|c| c.dirty_render)
        .map(|c| c.coord)
        .collect();

    if dirty_coords.is_empty() {
        return;
    }

    let hint_glow = session.config.difficulty.flaw_hint_glow();
    for coord in dirty_coords {
        for (entity, root) in &existing_roots {
            if root.coord == coord {
                commands.entity(entity).despawn_recursive();
            }
        }
        if let Some(chunk) = session.director.chunks.get_mut(&coord) {
            chunk.dirty_render = false;
            let lifecycle = chunk.lifecycle;
            let bp = chunk.blueprint.clone();
            match bp {
                None => spawn_pending_void_chunk(
                    &mut commands,
                    coord,
                    &assets,
                    &mut meshes,
                ),
                Some(blueprint) => spawn_blueprint_chunk(
                    &mut commands,
                    coord,
                    lifecycle,
                    &blueprint,
                    hint_glow,
                    &assets,
                    &mut meshes,
                    &mut materials,
                ),
            }
        }
    }
}

fn spawn_pending_void_chunk(
    commands: &mut Commands,
    coord: ChunkCoord,
    assets: &ProceduralAssets,
    meshes: &mut Assets<Mesh>,
) {
    let [cx, cz] = coord.world_center();
    let half = CHUNK_SIZE * 0.5;
    let pylon_mesh = meshes.add(Cuboid::new(0.22, 3.6, 0.22));
    let bar_mesh = meshes.add(Cuboid::new(CHUNK_SIZE, 0.08, 0.14));

    commands
        .spawn((
            DreamWorldEntity,
            ChunkRoot { coord },
            Transform::from_xyz(cx, 0.0, cz),
            Visibility::default(),
        ))
        .with_children(|parent| {
            // Glowing frontier perimeter beams marking ungenerated AI void.
            for (i, (dx, dz)) in [
                (-half + 0.4, -half + 0.4),
                (half - 0.4, -half + 0.4),
                (-half + 0.4, half - 0.4),
                (half - 0.4, half - 0.4),
            ]
            .into_iter()
            .enumerate()
            {
                parent.spawn((
                    Mesh3d(pylon_mesh.clone()),
                    MeshMaterial3d(assets.void_beacon_mat.clone()),
                    Transform::from_xyz(dx, 1.8, dz),
                    PendingVoidBeacon {
                        base_y: 1.8,
                        phase: i as f32 * 1.3,
                    },
                ));
            }
            parent.spawn((
                Mesh3d(bar_mesh.clone()),
                MeshMaterial3d(assets.weaving_mat.clone()),
                Transform::from_xyz(0.0, 0.05, -half + 0.2),
            ));
            parent.spawn((
                Mesh3d(bar_mesh),
                MeshMaterial3d(assets.weaving_mat.clone()),
                Transform::from_xyz(0.0, 0.05, half - 0.2),
            ));
            // Targetable ungenerated seam so players can photograph the loading void!
            parent.spawn((
                Transform::from_xyz(0.0, 1.8, 0.0),
                GlobalTransform::default(),
                InspectableTarget {
                    chunk: coord,
                    prop_id: None,
                    prop_kind: None,
                    anomaly: AnomalyKind::WeavingGlitch,
                    sign_text: Some("UNWOVEN DREAM FRONTIER — SPRINT OR CAPTURE".to_string()),
                    flaw_hint: Some("Ungenerated AI void seam".to_string()),
                    half_extents: Vec3::new(4.8, 2.2, 4.8),
                    is_bedroom_sixth_flaw: false,
                },
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_blueprint_chunk(
    commands: &mut Commands,
    coord: ChunkCoord,
    lifecycle: ChunkLifecycle,
    bp: &ChunkBlueprint,
    hint_glow: f32,
    assets: &ProceduralAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let [cx, cz] = coord.world_center();
    let half = CHUNK_SIZE * 0.5;
    let wall_h = 3.8;
    let is_weaving = matches!(lifecycle, ChunkLifecycle::Weaving { .. });

    let [fr, fg, fb] = bp.theme.floor_rgb();
    let floor_tex = match bp.theme {
        RoomTheme::Poolroom => Some(assets.pool_tile_tex.clone()),
        RoomTheme::CheckeredAtrium => Some(assets.checkered_tex.clone()),
        RoomTheme::FluorescentHall => Some(assets.hall_tex.clone()),
        _ => None,
    };
    let floor_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        materials.add(StandardMaterial {
            base_color: Color::srgb(fr, fg, fb),
            base_color_texture: floor_tex,
            perceptual_roughness: if bp.theme == RoomTheme::Poolroom {
                0.28
            } else {
                0.72
            },
            ..default()
        })
    };

    let [wr, wg, wb] = bp.theme.wall_rgb();
    let wall_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        materials.add(StandardMaterial {
            base_color: Color::srgb(wr, wg, wb),
            perceptual_roughness: 0.65,
            ..default()
        })
    };

    let initial_scale_y = match lifecycle {
        ChunkLifecycle::Weaving { progress } => 0.1 + progress * 0.9,
        _ => 1.0,
    };

    let mut root_entity = commands.spawn((
        DreamWorldEntity,
        ChunkRoot { coord },
        Transform::from_xyz(cx, 0.0, cz).with_scale(Vec3::new(1.0, initial_scale_y, 1.0)),
        Visibility::default(),
    ));
    if is_weaving {
        root_entity.insert(WeavingVisual { coord });
    }

    root_entity.with_children(|parent| {
        // Floor slab
        parent.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(CHUNK_SIZE, CHUNK_SIZE))),
            MeshMaterial3d(floor_mat),
        ));

        // Ceiling slab (open misty sky for FogCourtyard)
        if bp.theme != RoomTheme::FogCourtyard {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(CHUNK_SIZE, 0.2, CHUNK_SIZE))),
                MeshMaterial3d(wall_mat.clone()),
                Transform::from_xyz(0.0, wall_h + 0.1, 0.0),
            ));
        }

        // Cardinal walls with walkable doorway cutouts
        spawn_cardinal_wall(
            parent,
            meshes,
            wall_mat.clone(),
            Vec2::new(cx, cz),
            0,
            bp.doors.north,
            wall_h,
        );
        spawn_cardinal_wall(
            parent,
            meshes,
            wall_mat.clone(),
            Vec2::new(cx, cz),
            1,
            bp.doors.south,
            wall_h,
        );
        spawn_cardinal_wall(
            parent,
            meshes,
            wall_mat.clone(),
            Vec2::new(cx, cz),
            2,
            bp.doors.east,
            wall_h,
        );
        spawn_cardinal_wall(
            parent,
            meshes,
            wall_mat.clone(),
            Vec2::new(cx, cz),
            3,
            bp.doors.west,
            wall_h,
        );

        // Soft liminal overhead light
        let [lr, lg, lb] = bp.light_rgb;
        parent.spawn((
            PointLight {
                intensity: 1_200_000.0,
                range: 18.0,
                shadows_enabled: false,
                color: Color::srgb(lr, lg, lb),
                ..default()
            },
            Transform::from_xyz(0.0, wall_h - 0.45, 0.0),
        ));

        // If Weaving, add a broad weaving target box so aiming anywhere in the room catches it!
        if is_weaving {
            parent.spawn((
                Transform::from_xyz(0.0, 1.6, 0.0),
                GlobalTransform::default(),
                InspectableTarget {
                    chunk: coord,
                    prop_id: None,
                    prop_kind: None,
                    anomaly: AnomalyKind::WeavingGlitch,
                    sign_text: Some("TERRAIN STILL MATERIALIZING — CAPTURE NOW".to_string()),
                    flaw_hint: Some("Caught dream room mid-generation".to_string()),
                    half_extents: Vec3::new(4.2, 2.0, 4.2),
                    is_bedroom_sixth_flaw: false,
                },
            ));
        }

        // Spawn every procedural prop and embedded anomaly
        for (idx, prop) in bp.props.iter().enumerate() {
            spawn_prop_geometry(
                parent,
                coord,
                idx,
                prop,
                is_weaving,
                hint_glow,
                assets,
                meshes,
                materials,
            );
        }

        // Subtle glowing corner trim when room is still weaving
        if is_weaving {
            let trim = meshes.add(Cuboid::new(0.12, wall_h, 0.12));
            for (dx, dz) in [
                (-half + 0.15, -half + 0.15),
                (half - 0.15, -half + 0.15),
                (-half + 0.15, half - 0.15),
                (half - 0.15, half - 0.15),
            ] {
                parent.spawn((
                    Mesh3d(trim.clone()),
                    MeshMaterial3d(assets.void_beacon_mat.clone()),
                    Transform::from_xyz(dx, wall_h * 0.5, dz),
                ));
            }
        }
    });
}

/// Spawn one wall along N(0), S(1), E(2), or W(3) with an optional 3.4m wide central doorway.
fn spawn_cardinal_wall(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    mat: Handle<StandardMaterial>,
    chunk_center: Vec2,
    side: u8,
    has_door: bool,
    wall_h: f32,
) {
    let half = CHUNK_SIZE * 0.5;
    let thick = 0.24;
    let door_w = 3.4;
    let seg_len = (CHUNK_SIZE - door_w) * 0.5;
    let seg_offset = (door_w + seg_len) * 0.5;

    let spawn_box = |p: &mut ChildBuilder,
                     m: &mut Assets<Mesh>,
                     local: Vec3,
                     size: Vec3,
                     collide: bool| {
        let mut ent = p.spawn((
            Mesh3d(m.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(local),
        ));
        if collide {
            let wx = chunk_center.x + local.x;
            let wz = chunk_center.y + local.z;
            ent.insert(WallCollider {
                min: Vec2::new(wx - size.x * 0.5, wz - size.z * 0.5),
                max: Vec2::new(wx + size.x * 0.5, wz + size.z * 0.5),
            });
        }
    };

    match side {
        0 | 1 => {
            let z = if side == 0 {
                -half + thick * 0.5
            } else {
                half - thick * 0.5
            };
            if has_door {
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(-seg_offset, wall_h * 0.5, z),
                    Vec3::new(seg_len, wall_h, thick),
                    true,
                );
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(seg_offset, wall_h * 0.5, z),
                    Vec3::new(seg_len, wall_h, thick),
                    true,
                );
                // Top lintel above doorway
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(0.0, wall_h - 0.45, z),
                    Vec3::new(door_w, 0.9, thick),
                    false,
                );
            } else {
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(0.0, wall_h * 0.5, z),
                    Vec3::new(CHUNK_SIZE, wall_h, thick),
                    true,
                );
            }
        }
        _ => {
            let x = if side == 2 {
                half - thick * 0.5
            } else {
                -half + thick * 0.5
            };
            if has_door {
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(x, wall_h * 0.5, -seg_offset),
                    Vec3::new(thick, wall_h, seg_len),
                    true,
                );
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(x, wall_h * 0.5, seg_offset),
                    Vec3::new(thick, wall_h, seg_len),
                    true,
                );
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(x, wall_h - 0.45, 0.0),
                    Vec3::new(thick, 0.9, door_w),
                    false,
                );
            } else {
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(x, wall_h * 0.5, 0.0),
                    Vec3::new(thick, wall_h, CHUNK_SIZE),
                    true,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_prop_geometry(
    parent: &mut ChildBuilder,
    coord: ChunkCoord,
    idx: usize,
    prop: &dream_core::blueprint::PropSpec,
    is_weaving: bool,
    hint_glow: f32,
    assets: &ProceduralAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut pos = Vec3::new(prop.pos[0], prop.pos[1], prop.pos[2]);
    let mut rot = Quat::from_rotation_y(prop.rot_y);
    if prop.anomaly == AnomalyKind::UpsideDownProp {
        rot *= Quat::from_rotation_z(PI);
        pos.y = pos.y.max(0.85);
    }

    let clue_emissive = if prop.anomaly.is_flaw() && hint_glow > 0.01 {
        LinearRgba::new(0.18 * hint_glow, 0.55 * hint_glow, 0.65 * hint_glow, 1.0)
    } else {
        LinearRgba::BLACK
    };

    let base_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else if prop.anomaly.is_flaw() && hint_glow > 0.01 {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.85, 0.88, 0.90),
            emissive: clue_emissive,
            perceptual_roughness: 0.55,
            ..default()
        })
    } else {
        assets.wood_mat.clone()
    };

    let half_extents = match prop.kind {
        PropKind::Pillar => Vec3::new(0.65, 1.9, 0.65),
        PropKind::Staircase => Vec3::new(1.1, 1.8, 1.7),
        PropKind::DoorFrame => Vec3::new(0.95, 1.4, 0.45),
        PropKind::Plaque | PropKind::ExitSign | PropKind::WallClock => Vec3::new(0.95, 0.7, 0.55),
        _ => Vec3::new(0.85, 0.95, 0.85),
    };

    let mut holder = parent.spawn((
        Transform::from_translation(pos)
            .with_rotation(rot)
            .with_scale(Vec3::splat(prop.scale)),
        Visibility::default(),
        InspectableTarget {
            chunk: coord,
            prop_id: Some(prop.id.clone()),
            prop_kind: Some(prop.kind),
            anomaly: prop.anomaly,
            sign_text: prop.text.clone(),
            flaw_hint: prop.flaw_hint.clone(),
            half_extents: half_extents * prop.scale,
            is_bedroom_sixth_flaw: false,
        },
    ));

    if prop.anomaly == AnomalyKind::FloatingGravity
        || (prop.anomaly == AnomalyKind::NonEuclideanShift && pos.y > 1.0)
    {
        holder.insert(FloatingAnomaly {
            base_y: pos.y.max(1.55),
            phase: idx as f32 * 1.1,
        });
    }

    holder.with_children(|p| match prop.kind {
        PropKind::Pillar => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.75, 3.8, 0.75))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 1.9, 0.0),
            ));
            if prop.anomaly == AnomalyKind::InvertedShadow {
                // Dark shadow strip pointing INWARD toward the room center light!
                let dir_to_light = Vec2::new(-pos.x, -pos.z).normalize_or(Vec2::X);
                let yaw = dir_to_light.x.atan2(dir_to_light.y);
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.7, 0.02, 2.4))),
                    MeshMaterial3d(assets.shadow_mat.clone()),
                    Transform::from_xyz(dir_to_light.x * 1.3, 0.02, dir_to_light.y * 1.3)
                        .with_rotation(Quat::from_rotation_y(yaw)),
                ));
            }
        }
        PropKind::Chair => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.62, 0.08, 0.62))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.48, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.62, 0.62, 0.08))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.80, -0.27),
            ));
            for (lx, lz) in [(-0.26, -0.26), (0.26, -0.26), (-0.26, 0.26), (0.26, 0.26)] {
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.07, 0.48, 0.07))),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(lx, 0.24, lz),
                ));
            }
        }
        PropKind::Desk => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.45, 0.09, 0.78))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.76, 0.0),
            ));
            for (lx, lz) in [(-0.64, -0.32), (0.64, -0.32), (-0.64, 0.32), (0.64, 0.32)] {
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.08, 0.76, 0.08))),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(lx, 0.38, lz),
                ));
            }
        }
        PropKind::PoolLadder => {
            for lx in [-0.28, 0.28] {
                p.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.035, 2.2))),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(lx, 1.1, 0.0),
                ));
            }
            for step in 0..5 {
                let y = 0.35 + step as f32 * 0.36;
                p.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.025, 0.56))),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(0.0, y, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
            }
        }
        PropKind::Staircase => {
            for step in 0..9 {
                let h = 0.40 * (step as f32 + 1.0);
                let z = -1.4 + step as f32 * 0.34;
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.5, h, 0.34))),
                    MeshMaterial3d(base_mat.clone()),
                    Transform::from_xyz(0.0, h * 0.5, z),
                ));
            }
        }
        PropKind::WallClock => {
            let face_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.96, 0.94),
                emissive: clue_emissive,
                ..default()
            });
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.45, 0.08))),
                MeshMaterial3d(face_mat),
                Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            let speed = if prop.anomaly == AnomalyKind::BackwardsClock {
                2.8 // Positive Z rotation spins counter-clockwise from viewer perspective!
            } else {
                -0.35
            };
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.05, 0.34, 0.03))),
                MeshMaterial3d(assets.exit_mat.clone()),
                Transform::from_xyz(0.0, 0.0, 0.06),
                BackwardsClockHand { speed },
            ));
        }
        PropKind::Plaque => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.55, 0.65, 0.07))),
                MeshMaterial3d(assets.plaque_mat.clone()),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.42, 0.08, 0.09))),
                MeshMaterial3d(assets.light_panel_mat.clone()),
                Transform::from_xyz(0.0, 0.16, 0.02),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.15, 0.06, 0.09))),
                MeshMaterial3d(assets.metal_mat.clone()),
                Transform::from_xyz(-0.1, -0.06, 0.02),
            ));
        }
        PropKind::ExitSign => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.95, 0.34, 0.10))),
                MeshMaterial3d(assets.exit_mat.clone()),
            ));
        }
        PropKind::DoorFrame => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.16, 2.5, 0.22))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(-0.68, 1.25, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.16, 2.5, 0.22))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.68, 1.25, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.52, 0.18, 0.22))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 2.5, 0.0),
            ));
        }
        PropKind::CeilingLight => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(2.2, 0.08, 0.55))),
                MeshMaterial3d(assets.light_panel_mat.clone()),
            ));
        }
        PropKind::PlantPot => {
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.32, 0.48))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.24, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Sphere::new(0.36))),
                MeshMaterial3d(assets.plant_mat.clone()),
                Transform::from_xyz(0.0, 0.72, 0.0),
            ));
        }
    });
}

/// Animate weaving chunk materialization, floating anomalies, backwards clocks, and awakening peel.
#[allow(clippy::type_complexity)]
pub fn animate_dream_world(
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut session: ResMut<GameSession>,
    mut weaving_q: Query<(&WeavingVisual, &mut Transform), Without<PendingVoidBeacon>>,
    mut beacons_q: Query<
        (&PendingVoidBeacon, &mut Transform),
        (Without<WeavingVisual>, Without<FloatingAnomaly>),
    >,
    mut float_q: Query<
        (&FloatingAnomaly, &mut Transform),
        (Without<WeavingVisual>, Without<PendingVoidBeacon>),
    >,
    mut clock_q: Query<
        (&BackwardsClockHand, &mut Transform),
        (
            Without<WeavingVisual>,
            Without<PendingVoidBeacon>,
            Without<FloatingAnomaly>,
        ),
    >,
    mut chunk_roots_q: Query<
        (&ChunkRoot, &mut Transform),
        (
            Without<WeavingVisual>,
            Without<PendingVoidBeacon>,
            Without<FloatingAnomaly>,
            Without<BackwardsClockHand>,
        ),
    >,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();

    // Grow weaving chunks smoothly; once Settled, mark dirty so solid PBR meshes replace wireframe!
    let mut newly_settled = Vec::new();
    for (weave, mut tf) in &mut weaving_q {
        if let Some(chunk) = session.director.chunks.get(&weave.coord) {
            match chunk.lifecycle {
                ChunkLifecycle::Weaving { progress } => {
                    tf.scale.y = 0.08 + progress * 0.92;
                }
                ChunkLifecycle::Settled => {
                    tf.scale.y = 1.0;
                    newly_settled.push(weave.coord);
                }
                ChunkLifecycle::Pending => {}
            }
        }
    }
    for coord in newly_settled {
        if let Some(chunk) = session.director.chunks.get_mut(&coord) {
            chunk.dirty_render = true;
        }
    }

    for (beacon, mut tf) in &mut beacons_q {
        tf.translation.y = beacon.base_y + (t * 2.8 + beacon.phase).sin() * 0.18;
    }

    for (floating, mut tf) in &mut float_q {
        tf.translation.y = floating.base_y + (t * 1.9 + floating.phase).sin() * 0.22;
        tf.rotate_y(dt * 0.35);
    }

    for (hand, mut tf) in &mut clock_q {
        tf.rotate_z(dt * hand.speed);
    }

    // Awakening collapse演出: peel and dissolve liminal chunks into white light!
    if *state.get() == GameState::Awakening {
        let peel = (session.awakening_timer * 0.55).clamp(0.0, 0.92);
        let is_breach = session.progress.awakening == Some(AwakeningKind::VoidBreach);
        for (root, mut tf) in &mut chunk_roots_q {
            if is_breach {
                tf.translation.y -= dt * 3.2;
                tf.rotate_z(dt * 0.18);
            } else {
                let wave = ((root.coord.x + root.coord.z) as f32 * 0.4).sin();
                tf.scale = Vec3::splat((1.0 - peel).max(0.05));
                tf.translation.y += dt * (1.2 + wave * 0.4);
            }
        }
    }
}
