use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use dream_core::blueprint::{
    AnomalyKind, ChunkBlueprint, ChunkCoord, NonEuclideanEffect, PropKind, RoomTheme,
};
use dream_core::director::ChunkLifecycle;
use dream_core::narrative::EndingKind;
use dream_core::CHUNK_SIZE;

use crate::app_state::{GameSession, GameState};

/// Marker for all dynamically spawned 3D dream-world entities.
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

/// Shimmering Poolrooms water surface plane.
#[derive(Component)]
pub struct PoolWaterSurface {
    pub base_y: f32,
    pub phase: f32,
}

/// Non-Euclidean breathing room geometry that subtly stretches/contracts.
#[derive(Component)]
pub struct BreathingRoom {
    pub phase: f32,
}

/// Gaze-locked anomaly that silently slides closer or warps scale whenever outside your view!
#[derive(Component)]
pub struct WeepingProp {
    pub cooldown: f32,
    pub scale_warp: bool,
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

/// Rich 256x256 procedural PBR textures & materials for Backrooms Level 0, Poolrooms Level 37,
/// Backstage Maintenance corridors, and SOMNA-LABS Server Core (zero binary texture files).
#[derive(Resource)]
pub struct ProceduralAssets {
    pub pool_tile_tex: Handle<Image>,
    pub pool_water_tex: Handle<Image>,
    pub backrooms_wall_tex: Handle<Image>,
    pub backrooms_carpet_tex: Handle<Image>,
    pub backrooms_ceiling_tex: Handle<Image>,
    pub checkered_tex: Handle<Image>,
    pub concrete_tex: Handle<Image>,
    pub hazard_tex: Handle<Image>,
    pub server_tex: Handle<Image>,
    pub graffiti_tex: Handle<Image>,
    pub pool_water_mat: Handle<StandardMaterial>,
    pub baseboard_mat: Handle<StandardMaterial>,
    pub weaving_mat: Handle<StandardMaterial>,
    pub void_beacon_mat: Handle<StandardMaterial>,
    pub metal_mat: Handle<StandardMaterial>,
    pub wood_mat: Handle<StandardMaterial>,
    pub shadow_mat: Handle<StandardMaterial>,
    pub light_panel_mat: Handle<StandardMaterial>,
    pub warm_troffer_mat: Handle<StandardMaterial>,
    pub plaque_mat: Handle<StandardMaterial>,
    pub terminal_screen_mat: Handle<StandardMaterial>,
    pub graffiti_mat: Handle<StandardMaterial>,
    pub server_rack_mat: Handle<StandardMaterial>,
    pub exit_mat: Handle<StandardMaterial>,
    pub plant_mat: Handle<StandardMaterial>,
}

pub fn setup_procedural_assets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let pool_tile_tex = images.add(build_poolroom_tile_texture());
    let pool_water_tex = images.add(build_water_caustics_texture());
    let backrooms_wall_tex = images.add(build_backrooms_wallpaper_texture());
    let backrooms_carpet_tex = images.add(build_backrooms_carpet_texture());
    let backrooms_ceiling_tex = images.add(build_acoustic_ceiling_texture());
    let checkered_tex = images.add(build_checker_texture(
        [232, 228, 218, 255],
        [58, 62, 68, 255],
        32,
    ));
    let concrete_tex = images.add(build_concrete_texture());
    let hazard_tex = images.add(build_hazard_stripe_texture());
    let server_tex = images.add(build_server_panel_texture());
    let graffiti_tex = images.add(build_graffiti_texture());

    let pool_water_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.32, 0.86, 0.90, 0.62),
        base_color_texture: Some(pool_water_tex.clone()),
        emissive: LinearRgba::new(0.08, 0.32, 0.38, 1.0),
        perceptual_roughness: 0.08,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let baseboard_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.34, 0.27, 0.17),
        perceptual_roughness: 0.78,
        ..default()
    });
    let weaving_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.45, 0.90, 1.0, 0.40),
        emissive: LinearRgba::new(0.22, 0.82, 1.12, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let void_beacon_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.92, 0.98, 1.0, 0.68),
        emissive: LinearRgba::new(0.75, 1.12, 1.35, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let metal_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.77, 0.82),
        metallic: 0.82,
        perceptual_roughness: 0.25,
        ..default()
    });
    let wood_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.52, 0.39, 0.27),
        perceptual_roughness: 0.72,
        ..default()
    });
    let shadow_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.02, 0.03, 0.05, 0.88),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let light_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.99, 1.0),
        emissive: LinearRgba::new(2.2, 2.4, 2.3, 1.0),
        ..default()
    });
    let warm_troffer_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.96, 0.82),
        emissive: LinearRgba::new(2.4, 2.2, 1.5, 1.0),
        ..default()
    });
    let plaque_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.18, 0.24),
        emissive: LinearRgba::new(0.05, 0.12, 0.18, 1.0),
        perceptual_roughness: 0.35,
        ..default()
    });
    let terminal_screen_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.88, 0.56),
        emissive: LinearRgba::new(0.22, 1.45, 0.72, 1.0),
        ..default()
    });
    let graffiti_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(graffiti_tex.clone()),
        emissive: LinearRgba::new(0.28, 0.04, 0.04, 1.0),
        perceptual_roughness: 0.85,
        ..default()
    });
    let server_rack_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(server_tex.clone()),
        metallic: 0.55,
        perceptual_roughness: 0.42,
        ..default()
    });
    let exit_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.18, 0.18),
        emissive: LinearRgba::new(1.7, 0.20, 0.18, 1.0),
        ..default()
    });
    let plant_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.48, 0.30),
        perceptual_roughness: 0.8,
        ..default()
    });

    commands.insert_resource(ProceduralAssets {
        pool_tile_tex,
        pool_water_tex,
        backrooms_wall_tex,
        backrooms_carpet_tex,
        backrooms_ceiling_tex,
        checkered_tex,
        concrete_tex,
        hazard_tex,
        server_tex,
        graffiti_tex,
        pool_water_mat,
        baseboard_mat,
        weaving_mat,
        void_beacon_mat,
        metal_mat,
        wood_mat,
        shadow_mat,
        light_panel_mat,
        warm_troffer_mat,
        plaque_mat,
        terminal_screen_mat,
        graffiti_mat,
        server_rack_mat,
        exit_mat,
        plant_mat,
    });
}

fn make_repeating_image(size: u32, data: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..default()
    });
    img
}

fn hash_px(x: usize, y: usize) -> f32 {
    let mut n = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFF) as f32 / 255.0
}

/// Level 37 Poolrooms glossy ceramic grid tiles with subtle aqua shading & recessed grout.
fn build_poolroom_tile_texture() -> Image {
    let size = 256usize;
    let tile = 32usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let lx = x % tile;
            let ly = y % tile;
            let is_grout = lx <= 1 || ly <= 1;
            let bevel = if lx == 2 || ly == 2 { 10.0 } else { 0.0 };
            let sheen = ((x as f32 * 0.04).sin() * (y as f32 * 0.04).cos()) * 6.0;
            let noise = (hash_px(x / 4, y / 4) - 0.5) * 5.0;
            let (r, g, b) = if is_grout {
                (142.0 + noise, 178.0 + noise, 184.0 + noise)
            } else {
                (
                    224.0 + bevel + sheen + noise,
                    242.0 + bevel + sheen + noise,
                    244.0 + bevel + sheen + noise,
                )
            };
            data.extend_from_slice(&[
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                255,
            ]);
        }
    }
    make_repeating_image(size as u32, data)
}

/// Shimmering Poolrooms water caustics lattice.
fn build_water_caustics_texture() -> Image {
    let size = 256usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let u = x as f32 / size as f32 * TAU;
            let v = y as f32 / size as f32 * TAU;
            let w1 = (u * 3.0 + (v * 2.0).sin()).sin();
            let w2 = (v * 3.0 - (u * 2.0).cos()).cos();
            let caustic = ((w1 + w2) * 0.5).abs().powf(2.6);
            let r = (76.0 + caustic * 155.0).clamp(0.0, 255.0) as u8;
            let g = (196.0 + caustic * 58.0).clamp(0.0, 255.0) as u8;
            let b = (210.0 + caustic * 45.0).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[r, g, b, 175]);
        }
    }
    make_repeating_image(size as u32, data)
}

/// Iconic Backrooms Level 0 damp mono-yellow patterned wallpaper with vertical diamond/arrow motif.
fn build_backrooms_wallpaper_texture() -> Image {
    let size = 256usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let stripe = (x % 32) < 4;
            let cx = (x % 32) as i32 - 16;
            let cy = (y % 32) as i32 - 16;
            let diamond = (cx.abs() + cy.abs()) == 7 || (cx.abs() + cy.abs()) == 8;
            // Subtle bottom damp water-damage stain darkening
            let damp = if y > 210 {
                (y - 210) as f32 * 0.65
            } else {
                0.0
            };
            let grain = (hash_px(x, y) - 0.5) * 9.0;
            let motif = if diamond {
                -18.0
            } else if stripe {
                -9.0
            } else {
                0.0
            };
            let r = (218.0 + motif - damp + grain).clamp(0.0, 255.0) as u8;
            let g = (202.0 + motif - damp * 1.1 + grain).clamp(0.0, 255.0) as u8;
            let b = (128.0 + motif * 0.7 - damp * 0.8 + grain).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }
    make_repeating_image(size as u32, data)
}

/// Backrooms Level 0 damp stained commercial beige-ochre carpet.
fn build_backrooms_carpet_texture() -> Image {
    let size = 256usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let u = x as f32 / size as f32 * TAU;
            let v = y as f32 / size as f32 * TAU;
            let blotch = ((u * 2.0).sin() * (v * 2.0).cos() * 14.0).min(0.0);
            let weave = if (x + y).is_multiple_of(2) { 4.0 } else { -4.0 };
            let grit = (hash_px(x, y) - 0.5) * 14.0;
            let r = (186.0 + blotch + weave + grit).clamp(0.0, 255.0) as u8;
            let g = (168.0 + blotch + weave + grit).clamp(0.0, 255.0) as u8;
            let b = (114.0 + blotch * 0.7 + weave + grit).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }
    make_repeating_image(size as u32, data)
}

/// Suspended drop-ceiling porous acoustic grid tiles.
fn build_acoustic_ceiling_texture() -> Image {
    let size = 256usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let is_bar = (x % 64) < 3 || (y % 64) < 3;
            let pore = if hash_px(x, y) > 0.88 { -22.0 } else { 0.0 };
            let (r, g, b) = if is_bar {
                (176.0, 176.0, 170.0)
            } else {
                (226.0 + pore, 222.0 + pore, 206.0 + pore)
            };
            data.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        }
    }
    make_repeating_image(size as u32, data)
}

fn build_concrete_texture() -> Image {
    let size = 256usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let seam = (x % 128) < 2 || (y % 64) < 2;
            let grit = (hash_px(x, y) - 0.5) * 18.0;
            let base = if seam { 82.0 } else { 126.0 + grit };
            let v = base.clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[v, v, (v as f32 * 1.03).min(255.0) as u8, 255]);
        }
    }
    make_repeating_image(size as u32, data)
}

fn build_hazard_stripe_texture() -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let yellow = ((x + y) / 16).is_multiple_of(2);
            let px = if yellow {
                [226, 182, 34, 255]
            } else {
                [30, 32, 36, 255]
            };
            data.extend_from_slice(&px);
        }
    }
    make_repeating_image(size as u32, data)
}

fn build_server_panel_texture() -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let slot = (y % 16) < 2;
            let led = (y % 16) == 6 && ((x == 18) || (x == 26));
            let px = if led {
                if (y / 16).is_multiple_of(2) {
                    [235, 52, 52, 255]
                } else {
                    [42, 224, 168, 255]
                }
            } else if slot {
                [18, 20, 24, 255]
            } else {
                [46, 52, 60, 255]
            };
            data.extend_from_slice(&px);
        }
    }
    make_repeating_image(size as u32, data)
}

fn build_graffiti_texture() -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let diag1 = ((x as i32 - y as i32).abs() < 4) && x > 18 && x < 110;
            let diag2 = (((128 - x as i32) - y as i32).abs() < 4) && x > 18 && x < 110;
            let bar = (y == 32 || y == 96) && x > 12 && x < 116;
            let px = if diag1 || diag2 || bar {
                [196, 36, 40, 255]
            } else {
                let g = (48.0 + (hash_px(x, y) - 0.5) * 16.0).clamp(0.0, 255.0) as u8;
                [g, g, g, 255]
            };
            data.extend_from_slice(&px);
        }
    }
    make_repeating_image(size as u32, data)
}

fn build_checker_texture(a: [u8; 4], b: [u8; 4], cell: usize) -> Image {
    let size = 128usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let even = ((x / cell) + (y / cell)).is_multiple_of(2);
            let px = if even { a } else { b };
            data.extend_from_slice(&px);
        }
    }
    make_repeating_image(size as u32, data)
}

/// Synchronize dirty chunks from `DreamDirector` into live Backrooms/Poolrooms 3D meshes.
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
                None => spawn_pending_void_chunk(&mut commands, coord, &assets, &mut meshes),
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
            parent.spawn((
                Transform::from_xyz(0.0, 1.8, 0.0),
                GlobalTransform::default(),
                InspectableTarget {
                    chunk: coord,
                    prop_id: None,
                    prop_kind: None,
                    anomaly: AnomalyKind::WeavingGlitch,
                    sign_text: Some("UNWOVEN FRONTIER — SPRINT THROUGH OR CAPTURE".to_string()),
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
    let wall_h = 3.85;
    let is_weaving = matches!(lifecycle, ChunkLifecycle::Weaving { .. });

    let (floor_tex, wall_tex, ceiling_tex, floor_rough) = match bp.theme {
        RoomTheme::Poolroom => (
            Some(assets.pool_tile_tex.clone()),
            Some(assets.pool_tile_tex.clone()),
            Some(assets.pool_tile_tex.clone()),
            0.18,
        ),
        RoomTheme::FluorescentHall => (
            Some(assets.backrooms_carpet_tex.clone()),
            Some(assets.backrooms_wall_tex.clone()),
            Some(assets.backrooms_ceiling_tex.clone()),
            0.90,
        ),
        RoomTheme::CheckeredAtrium => (
            Some(assets.checkered_tex.clone()),
            Some(assets.pool_tile_tex.clone()),
            Some(assets.backrooms_ceiling_tex.clone()),
            0.35,
        ),
        RoomTheme::BackstageMaintenance => (
            Some(assets.concrete_tex.clone()),
            Some(assets.concrete_tex.clone()),
            Some(assets.concrete_tex.clone()),
            0.85,
        ),
        RoomTheme::ServerCore => (
            Some(assets.concrete_tex.clone()),
            Some(assets.server_tex.clone()),
            Some(assets.concrete_tex.clone()),
            0.55,
        ),
        _ => (
            Some(assets.concrete_tex.clone()),
            None,
            Some(assets.backrooms_ceiling_tex.clone()),
            0.70,
        ),
    };

    let [fr, fg, fb] = bp.theme.floor_rgb();
    let floor_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        materials.add(StandardMaterial {
            base_color: if floor_tex.is_some() {
                Color::WHITE
            } else {
                Color::srgb(fr, fg, fb)
            },
            base_color_texture: floor_tex,
            perceptual_roughness: floor_rough,
            ..default()
        })
    };

    let [wr, wg, wb] = bp.theme.wall_rgb();
    let wall_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        materials.add(StandardMaterial {
            base_color: if wall_tex.is_some() {
                Color::WHITE
            } else {
                Color::srgb(wr, wg, wb)
            },
            base_color_texture: wall_tex,
            perceptual_roughness: if bp.theme == RoomTheme::Poolroom {
                0.20
            } else {
                0.78
            },
            ..default()
        })
    };

    let ceiling_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: ceiling_tex,
            perceptual_roughness: 0.85,
            ..default()
        })
    };

    let hazard_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(assets.hazard_tex.clone()),
        perceptual_roughness: 0.65,
        ..default()
    });

    let initial_scale_y = match lifecycle {
        ChunkLifecycle::Weaving { progress } => 0.1 + progress * 0.9,
        _ => 1.0,
    };

    let escher_rot = match bp.non_euclidean {
        NonEuclideanEffect::EscherTilt { degrees } => Quat::from_rotation_z(degrees.to_radians()),
        _ => Quat::IDENTITY,
    };

    let mut root_entity = commands.spawn((
        DreamWorldEntity,
        ChunkRoot { coord },
        Transform::from_xyz(cx, 0.0, cz)
            .with_rotation(escher_rot)
            .with_scale(Vec3::new(1.0, initial_scale_y, 1.0)),
        Visibility::default(),
    ));
    if is_weaving {
        root_entity.insert(WeavingVisual { coord });
    } else if bp.non_euclidean == NonEuclideanEffect::BreathingStretch {
        root_entity.insert(BreathingRoom {
            phase: (coord.x * 3 + coord.z * 5) as f32,
        });
    }

    root_entity.with_children(|parent| {
        // Floor slab
        parent.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(CHUNK_SIZE, CHUNK_SIZE))),
            MeshMaterial3d(floor_mat),
        ));

        // Poolrooms Level 37 signature shallow glowing caustic water basin + coping ledges!
        if bp.theme == RoomTheme::Poolroom && !is_weaving {
            parent.spawn((
                Mesh3d(meshes.add(Plane3d::default().mesh().size(7.2, 7.2))),
                MeshMaterial3d(assets.pool_water_mat.clone()),
                Transform::from_xyz(0.0, 0.10, 0.0),
                PoolWaterSurface {
                    base_y: 0.10,
                    phase: (coord.x + coord.z) as f32 * 0.8,
                },
            ));
            // Raised white tiled pool border coping
            for (px, pz, sx, sz) in [
                (0.0, -3.75, 7.8, 0.30),
                (0.0, 3.75, 7.8, 0.30),
                (-3.75, 0.0, 0.30, 7.2),
                (3.75, 0.0, 0.30, 7.2),
            ] {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(sx, 0.14, sz))),
                    MeshMaterial3d(wall_mat.clone()),
                    Transform::from_xyz(px, 0.07, pz),
                ));
            }
        }

        // Backrooms Level 0 authentic offset partition wall & recessed 2x4 troffer lights!
        if bp.theme == RoomTheme::FluorescentHall && !is_weaving && !(coord.x == 0 && coord.z == 0)
        {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(3.2, wall_h, 0.28))),
                MeshMaterial3d(wall_mat.clone()),
                Transform::from_xyz(0.0, wall_h * 0.5, 0.6),
                WallCollider {
                    min: Vec2::new(cx - 1.6, cz + 0.46),
                    max: Vec2::new(cx + 1.6, cz + 0.74),
                },
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(3.24, 0.16, 0.32))),
                MeshMaterial3d(assets.baseboard_mat.clone()),
                Transform::from_xyz(0.0, 0.08, 0.6),
            ));
            for x_off in [-2.6, 2.6] {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.3, 0.05, 2.4))),
                    MeshMaterial3d(assets.warm_troffer_mat.clone()),
                    Transform::from_xyz(x_off, wall_h - 0.03, -1.6),
                ));
            }
        }

        // Backstage Maintenance / Server Core overhead industrial conduit pipes!
        if matches!(
            bp.theme,
            RoomTheme::BackstageMaintenance | RoomTheme::ServerCore
        ) && !is_weaving
        {
            for px in [-3.2, 3.2] {
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.08, CHUNK_SIZE))),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(px, wall_h - 0.32, 0.0)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
            }
        }

        // Ceiling slab
        if bp.theme != RoomTheme::FogCourtyard {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(CHUNK_SIZE, 0.2, CHUNK_SIZE))),
                MeshMaterial3d(ceiling_mat),
                Transform::from_xyz(0.0, wall_h + 0.1, 0.0),
            ));
        }

        let skirt_mat = match bp.theme {
            RoomTheme::FluorescentHall => Some(assets.baseboard_mat.clone()),
            RoomTheme::BackstageMaintenance | RoomTheme::ServerCore => Some(hazard_mat),
            _ => None,
        };

        // Cardinal walls with walkable 3.4m doorways (reconciled with neighbors in DreamDirector!)
        for (side, open) in [
            (0u8, bp.doors.north),
            (1u8, bp.doors.south),
            (2u8, bp.doors.east),
            (3u8, bp.doors.west),
        ] {
            spawn_cardinal_wall(
                parent,
                meshes,
                wall_mat.clone(),
                skirt_mat.clone(),
                Vec2::new(cx, cz),
                side,
                open,
                wall_h,
                bp.theme == RoomTheme::Poolroom,
            );
        }

        // Atmospheric light
        let [lr, lg, lb] = bp.light_rgb;
        let intensity = match bp.theme {
            RoomTheme::ServerCore => 650_000.0,
            RoomTheme::BackstageMaintenance => 880_000.0,
            RoomTheme::FluorescentHall => 1_150_000.0,
            _ => 1_350_000.0,
        };
        parent.spawn((
            PointLight {
                intensity,
                range: 19.0,
                shadows_enabled: false,
                color: Color::srgb(lr, lg, lb),
                ..default()
            },
            Transform::from_xyz(0.0, wall_h - 0.45, 0.0),
        ));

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

        for (idx, prop) in bp.props.iter().enumerate() {
            spawn_prop_geometry(
                parent, coord, idx, prop, is_weaving, hint_glow, assets, meshes, materials,
            );
        }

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

#[allow(clippy::too_many_arguments)]
fn spawn_cardinal_wall(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    mat: Handle<StandardMaterial>,
    skirt_mat: Option<Handle<StandardMaterial>>,
    chunk_center: Vec2,
    side: u8,
    has_door: bool,
    wall_h: f32,
    arched_pool_header: bool,
) {
    let half = CHUNK_SIZE * 0.5;
    let thick = 0.24;
    let door_w = 3.4;
    let seg_len = (CHUNK_SIZE - door_w) * 0.5;
    let seg_offset = (door_w + seg_len) * 0.5;

    let spawn_box =
        |p: &mut ChildBuilder, m: &mut Assets<Mesh>, local: Vec3, size: Vec3, collide: bool| {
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
                if let Some(sk) = &skirt_mat {
                    p.spawn((
                        Mesh3d(m.add(Cuboid::new(size.x + 0.02, 0.18, size.z + 0.04))),
                        MeshMaterial3d(sk.clone()),
                        Transform::from_xyz(local.x, 0.09, local.z),
                    ));
                }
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
                spawn_box(
                    parent,
                    meshes,
                    Vec3::new(0.0, wall_h - 0.45, z),
                    Vec3::new(door_w, 0.9, thick),
                    false,
                );
                // Stepped Poolrooms archway corbels
                if arched_pool_header {
                    for sx in [-1.45, 1.45] {
                        spawn_box(
                            parent,
                            meshes,
                            Vec3::new(sx, wall_h - 1.08, z),
                            Vec3::new(0.50, 0.36, thick + 0.06),
                            false,
                        );
                    }
                }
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
                if arched_pool_header {
                    for sz in [-1.45, 1.45] {
                        spawn_box(
                            parent,
                            meshes,
                            Vec3::new(x, wall_h - 1.08, sz),
                            Vec3::new(thick + 0.06, 0.36, 0.50),
                            false,
                        );
                    }
                }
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
        LinearRgba::new(0.15 * hint_glow, 0.45 * hint_glow, 0.55 * hint_glow, 1.0)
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
        PropKind::ServerRack => Vec3::new(0.75, 1.3, 0.65),
        PropKind::Terminal => Vec3::new(0.65, 0.95, 0.65),
        PropKind::Plaque | PropKind::ExitSign | PropKind::WallClock | PropKind::Graffiti => {
            Vec3::new(0.95, 0.72, 0.55)
        }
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

    if prop.anomaly == AnomalyKind::FloatingGravity {
        holder.insert(FloatingAnomaly {
            base_y: pos.y.max(1.55),
            phase: idx as f32 * 1.1,
        });
    } else if prop.anomaly == AnomalyKind::WeepingShift {
        holder.insert(WeepingProp {
            cooldown: 0.5,
            scale_warp: false,
        });
    } else if prop.anomaly == AnomalyKind::ImpossibleScale {
        holder.insert(WeepingProp {
            cooldown: 0.4,
            scale_warp: true,
        });
    }

    holder.with_children(|p| match prop.kind {
        PropKind::Pillar => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.78, 3.85, 0.78))),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 1.925, 0.0),
            ));
            if prop.anomaly == AnomalyKind::InvertedShadow {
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
                    Transform::from_xyz(0.0, y, 0.0)
                        .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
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
                2.5
            } else {
                -0.45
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
        PropKind::Terminal => {
            // SOMNA-LABS pedestal + glowing CRT diagnostic screen
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.75, 1.05, 0.55))),
                MeshMaterial3d(assets.plaque_mat.clone()),
                Transform::from_xyz(0.0, 0.525, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.62, 0.44, 0.08))),
                MeshMaterial3d(assets.terminal_screen_mat.clone()),
                Transform::from_xyz(0.0, 1.32, 0.06)
                    .with_rotation(Quat::from_rotation_x(-0.22)),
            ));
        }
        PropKind::Graffiti => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.65, 0.92, 0.04))),
                MeshMaterial3d(assets.graffiti_mat.clone()),
            ));
        }
        PropKind::ServerRack => {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.95, 2.45, 0.85))),
                MeshMaterial3d(assets.server_rack_mat.clone()),
                Transform::from_xyz(0.0, 1.225, 0.0),
            ));
        }
    });
}

/// Animate weaving chunks, pool water caustics, breathing Non-Euclidean rooms, floating props,
/// backwards clocks, and awakening collapse.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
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
    mut water_q: Query<
        (&PoolWaterSurface, &mut Transform),
        (
            Without<WeavingVisual>,
            Without<PendingVoidBeacon>,
            Without<FloatingAnomaly>,
            Without<BackwardsClockHand>,
        ),
    >,
    mut breath_q: Query<
        (&BreathingRoom, &mut Transform),
        (
            Without<WeavingVisual>,
            Without<PendingVoidBeacon>,
            Without<FloatingAnomaly>,
            Without<BackwardsClockHand>,
            Without<PoolWaterSurface>,
        ),
    >,
    mut chunk_roots_q: Query<
        (&ChunkRoot, &mut Transform),
        (
            Without<WeavingVisual>,
            Without<PendingVoidBeacon>,
            Without<FloatingAnomaly>,
            Without<BackwardsClockHand>,
            Without<PoolWaterSurface>,
            Without<BreathingRoom>,
        ),
    >,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();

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

    for (water, mut tf) in &mut water_q {
        tf.translation.y = water.base_y + (t * 1.3 + water.phase).sin() * 0.025;
    }

    for (room, mut tf) in &mut breath_q {
        let wave = (t * 0.95 + room.phase).sin();
        tf.scale.y = 1.0 + wave * 0.07;
        tf.scale.z = 1.0 - wave * 0.04;
    }

    if *state.get() == GameState::Awakening {
        let peel = (session.awakening_timer * 0.55).clamp(0.0, 0.92);
        let is_breach = session.progress.ending == Some(EndingKind::VoidBreach);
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
