use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine2;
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

const WALL_HEIGHT: f32 = 3.85;
const WALL_THICK: f32 = 0.24;
const DOOR_WIDTH: f32 = 3.4;
const CHUNK_CULL_RADIUS: i32 = 3;
const CHUNK_LIGHT_RADIUS: i32 = 1;

/// Marker for all dynamically spawned 3D dream-world entities.
#[derive(Component)]
pub struct DreamWorldEntity;

#[derive(Component)]
pub struct ChunkRoot {
    pub coord: ChunkCoord,
}

/// Marker on per-chunk PointLights so only nearby chunks (<= 9 lights) stay active at once.
#[derive(Component)]
pub struct ChunkLight {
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

/// Interior-only breathing animation (ceiling/partition/pillars) keeping outer chunk shells 100% watertight!
#[derive(Component)]
pub struct BreathingInterior {
    pub base_y: f32,
    pub phase: f32,
}

/// Gaze-locked anomaly that silently slides closer or warps scale whenever outside your view!
#[derive(Component)]
pub struct WeepingProp {
    pub cooldown: f32,
    pub scale_warp: bool,
}

/// Analytic local-space OBB bounding box for rotation- and scale-accurate Lucid Camera raycasting.
#[derive(Component, Clone)]
pub struct InspectableTarget {
    pub chunk: ChunkCoord,
    pub prop_id: Option<String>,
    pub prop_kind: Option<PropKind>,
    pub anomaly: AnomalyKind,
    pub sign_text: Option<String>,
    pub flaw_hint: Option<String>,
    pub center_offset: Vec3,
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

/// Simple 2D XZ solid wall/furniture collider segment with explicit vertical occlusion height `max_y`.
#[derive(Component)]
pub struct WallCollider {
    pub min: Vec2,
    pub max: Vec2,
    pub max_y: f32,
}

struct ThemeMaterials {
    floor: Handle<StandardMaterial>,
    wall: Handle<StandardMaterial>,
    ceiling: Handle<StandardMaterial>,
}

struct SharedMeshes {
    floor_plane: Handle<Mesh>,
    ceiling_slab: Handle<Mesh>,
    pool_water_plane: Handle<Mesh>,
    coping_ns: Handle<Mesh>,
    coping_ew: Handle<Mesh>,
    partition_wall: Handle<Mesh>,
    partition_skirt: Handle<Mesh>,
    troffer_box: Handle<Mesh>,
    conduit_pipe: Handle<Mesh>,
    wall_solid_ns: Handle<Mesh>,
    wall_solid_ew: Handle<Mesh>,
    wall_seg_ns: Handle<Mesh>,
    wall_seg_ew: Handle<Mesh>,
    wall_lintel_ns: Handle<Mesh>,
    wall_lintel_ew: Handle<Mesh>,
    corbel_ns: Handle<Mesh>,
    corbel_ew: Handle<Mesh>,
    skirt_solid_ns: Handle<Mesh>,
    skirt_solid_ew: Handle<Mesh>,
    skirt_seg_ns: Handle<Mesh>,
    skirt_seg_ew: Handle<Mesh>,
    void_pylon: Handle<Mesh>,
    void_bar: Handle<Mesh>,
    weaving_trim: Handle<Mesh>,
    pillar: Handle<Mesh>,
    inverted_shadow: Handle<Mesh>,
    chair_seat: Handle<Mesh>,
    chair_back: Handle<Mesh>,
    chair_leg: Handle<Mesh>,
    desk_top: Handle<Mesh>,
    desk_leg: Handle<Mesh>,
    ladder_rail: Handle<Mesh>,
    ladder_rung: Handle<Mesh>,
    stair_steps: [Handle<Mesh>; 9],
    clock_face: Handle<Mesh>,
    clock_hour_hand: Handle<Mesh>,
    clock_min_hand: Handle<Mesh>,
    plaque_body: Handle<Mesh>,
    plaque_bar1: Handle<Mesh>,
    plaque_bar2: Handle<Mesh>,
    exit_sign: Handle<Mesh>,
    door_post: Handle<Mesh>,
    door_lintel: Handle<Mesh>,
    ceiling_light: Handle<Mesh>,
    pot_base: Handle<Mesh>,
    pot_foliage: Handle<Mesh>,
    terminal_base: Handle<Mesh>,
    terminal_screen: Handle<Mesh>,
    graffiti_panel: Handle<Mesh>,
    server_rack: Handle<Mesh>,
}

/// Shared procedural PBR textures, mipmapped materials, and reusable mesh pool (zero runtime leaks!).
#[derive(Resource)]
pub struct ProceduralAssets {
    theme_mats: HashMap<RoomTheme, ThemeMaterials>,
    meshes: SharedMeshes,
    pub pool_water_mat: Handle<StandardMaterial>,
    pub baseboard_mat: Handle<StandardMaterial>,
    pub hazard_mat: Handle<StandardMaterial>,
    pub weaving_mat: Handle<StandardMaterial>,
    pub void_beacon_mat: Handle<StandardMaterial>,
    pub metal_mat: Handle<StandardMaterial>,
    pub wood_mat: Handle<StandardMaterial>,
    pub clue_mat: Handle<StandardMaterial>,
    pub concrete_prop_mat: Handle<StandardMaterial>,
    pub clock_face_mat: Handle<StandardMaterial>,
    pub clock_face_clue_mat: Handle<StandardMaterial>,
    pub dark_hand_mat: Handle<StandardMaterial>,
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

impl ProceduralAssets {
    fn mats_for(&self, theme: RoomTheme) -> &ThemeMaterials {
        self.theme_mats
            .get(&theme)
            .unwrap_or_else(|| &self.theme_mats[&RoomTheme::Poolroom])
    }
}

impl FromWorld for ProceduralAssets {
    fn from_world(world: &mut World) -> Self {
        let (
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
        ) = {
            let mut images = world.resource_mut::<Assets<Image>>();
            (
                images.add(build_poolroom_tile_texture()),
                images.add(build_water_caustics_texture()),
                images.add(build_backrooms_wallpaper_texture()),
                images.add(build_backrooms_carpet_texture()),
                images.add(build_acoustic_ceiling_texture()),
                images.add(build_checker_texture(
                    [232, 228, 218, 255],
                    [58, 62, 68, 255],
                    32,
                )),
                images.add(build_concrete_texture()),
                images.add(build_hazard_stripe_texture()),
                images.add(build_server_panel_texture()),
                images.add(build_graffiti_texture()),
            )
        };

        let (
            theme_mats,
            pool_water_mat,
            baseboard_mat,
            hazard_mat,
            weaving_mat,
            void_beacon_mat,
            metal_mat,
            wood_mat,
            clue_mat,
            concrete_prop_mat,
            clock_face_mat,
            clock_face_clue_mat,
            dark_hand_mat,
            shadow_mat,
            light_panel_mat,
            warm_troffer_mat,
            plaque_mat,
            terminal_screen_mat,
            graffiti_mat,
            server_rack_mat,
            exit_mat,
            plant_mat,
        ) = {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            let floor_uv = Affine2::from_scale(Vec2::new(4.0, 4.0));
            let wall_uv = Affine2::from_scale(Vec2::new(3.5, 1.35));
            let ceil_uv = Affine2::from_scale(Vec2::new(4.0, 4.0));

            let mut theme_mats = HashMap::new();
            for theme in [
                RoomTheme::Poolroom,
                RoomTheme::FluorescentHall,
                RoomTheme::Stairwell,
                RoomTheme::OfficeLobby,
                RoomTheme::CheckeredAtrium,
                RoomTheme::FogCourtyard,
                RoomTheme::BackstageMaintenance,
                RoomTheme::ServerCore,
            ] {
                let (floor_tex, wall_tex, ceiling_tex, floor_rough) = match theme {
                    RoomTheme::Poolroom => (
                        Some(pool_tile_tex.clone()),
                        Some(pool_tile_tex.clone()),
                        Some(pool_tile_tex.clone()),
                        0.18,
                    ),
                    RoomTheme::FluorescentHall => (
                        Some(backrooms_carpet_tex.clone()),
                        Some(backrooms_wall_tex.clone()),
                        Some(backrooms_ceiling_tex.clone()),
                        0.90,
                    ),
                    RoomTheme::CheckeredAtrium => (
                        Some(checkered_tex.clone()),
                        Some(pool_tile_tex.clone()),
                        Some(backrooms_ceiling_tex.clone()),
                        0.35,
                    ),
                    RoomTheme::BackstageMaintenance => (
                        Some(concrete_tex.clone()),
                        Some(concrete_tex.clone()),
                        Some(concrete_tex.clone()),
                        0.85,
                    ),
                    RoomTheme::ServerCore => (
                        Some(concrete_tex.clone()),
                        Some(server_tex.clone()),
                        Some(concrete_tex.clone()),
                        0.55,
                    ),
                    _ => (
                        Some(concrete_tex.clone()),
                        None,
                        Some(backrooms_ceiling_tex.clone()),
                        0.70,
                    ),
                };
                let [fr, fg, fb] = theme.floor_rgb();
                let [wr, wg, wb] = theme.wall_rgb();
                let floor_tint = matches!(
                    theme,
                    RoomTheme::Stairwell | RoomTheme::OfficeLobby | RoomTheme::FogCourtyard
                );
                let floor = materials.add(StandardMaterial {
                    base_color: if floor_tex.is_some() && !floor_tint {
                        Color::WHITE
                    } else {
                        Color::srgb(fr, fg, fb)
                    },
                    base_color_texture: floor_tex,
                    uv_transform: floor_uv,
                    perceptual_roughness: floor_rough,
                    ..default()
                });
                let wall = materials.add(StandardMaterial {
                    base_color: if wall_tex.is_some() {
                        Color::WHITE
                    } else {
                        Color::srgb(wr, wg, wb)
                    },
                    base_color_texture: wall_tex,
                    uv_transform: wall_uv,
                    perceptual_roughness: if theme == RoomTheme::Poolroom {
                        0.20
                    } else {
                        0.78
                    },
                    ..default()
                });
                let ceiling = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    base_color_texture: ceiling_tex,
                    uv_transform: ceil_uv,
                    perceptual_roughness: 0.85,
                    ..default()
                });
                theme_mats.insert(
                    theme,
                    ThemeMaterials {
                        floor,
                        wall,
                        ceiling,
                    },
                );
            }

            let pool_water_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(0.32, 0.86, 0.90, 0.62),
                base_color_texture: Some(pool_water_tex),
                uv_transform: Affine2::from_scale(Vec2::new(2.5, 2.5)),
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
            let hazard_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(hazard_tex),
                uv_transform: Affine2::from_scale(Vec2::new(6.0, 0.25)),
                perceptual_roughness: 0.65,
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
            let clue_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.85, 0.88, 0.90),
                emissive: LinearRgba::new(0.022, 0.064, 0.078, 1.0),
                perceptual_roughness: 0.55,
                ..default()
            });
            let concrete_prop_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.78, 0.80, 0.82),
                base_color_texture: Some(concrete_tex),
                perceptual_roughness: 0.76,
                ..default()
            });
            let clock_face_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.96, 0.94),
                perceptual_roughness: 0.45,
                ..default()
            });
            let clock_face_clue_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.96, 0.94),
                emissive: LinearRgba::new(0.02, 0.06, 0.08, 1.0),
                perceptual_roughness: 0.45,
                ..default()
            });
            let dark_hand_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.12, 0.14, 0.18),
                perceptual_roughness: 0.5,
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
                base_color_texture: Some(graffiti_tex),
                emissive: LinearRgba::new(0.28, 0.04, 0.04, 1.0),
                perceptual_roughness: 0.85,
                ..default()
            });
            let server_rack_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(server_tex),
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

            (
                theme_mats,
                pool_water_mat,
                baseboard_mat,
                hazard_mat,
                weaving_mat,
                void_beacon_mat,
                metal_mat,
                wood_mat,
                clue_mat,
                concrete_prop_mat,
                clock_face_mat,
                clock_face_clue_mat,
                dark_hand_mat,
                shadow_mat,
                light_panel_mat,
                warm_troffer_mat,
                plaque_mat,
                terminal_screen_mat,
                graffiti_mat,
                server_rack_mat,
                exit_mat,
                plant_mat,
            )
        };

        let shared_meshes = {
            let mut m = world.resource_mut::<Assets<Mesh>>();
            let inner_ew = CHUNK_SIZE - 2.0 * WALL_THICK;
            let seg_len_ns = (CHUNK_SIZE - DOOR_WIDTH) * 0.5;
            let seg_len_ew = (inner_ew - DOOR_WIDTH) * 0.5;
            let stair_steps = std::array::from_fn(|step| {
                let h = 0.40 * (step as f32 + 1.0);
                m.add(Cuboid::new(1.5, h, 0.34))
            });
            SharedMeshes {
                floor_plane: m.add(Plane3d::default().mesh().size(CHUNK_SIZE, CHUNK_SIZE)),
                ceiling_slab: m.add(Cuboid::new(CHUNK_SIZE, 0.20, CHUNK_SIZE)),
                pool_water_plane: m.add(Plane3d::default().mesh().size(7.2, 7.2)),
                coping_ns: m.add(Cuboid::new(7.8, 0.14, 0.30)),
                coping_ew: m.add(Cuboid::new(0.30, 0.14, 7.2)),
                partition_wall: m.add(Cuboid::new(3.2, WALL_HEIGHT, 0.28)),
                partition_skirt: m.add(Cuboid::new(3.24, 0.16, 0.32)),
                troffer_box: m.add(Cuboid::new(1.3, 0.05, 2.4)),
                conduit_pipe: m.add(Cylinder::new(0.08, inner_ew)),
                wall_solid_ns: m.add(Cuboid::new(CHUNK_SIZE, WALL_HEIGHT, WALL_THICK)),
                wall_solid_ew: m.add(Cuboid::new(WALL_THICK, WALL_HEIGHT, inner_ew)),
                wall_seg_ns: m.add(Cuboid::new(seg_len_ns, WALL_HEIGHT, WALL_THICK)),
                wall_seg_ew: m.add(Cuboid::new(WALL_THICK, WALL_HEIGHT, seg_len_ew)),
                wall_lintel_ns: m.add(Cuboid::new(DOOR_WIDTH, 0.90, WALL_THICK)),
                wall_lintel_ew: m.add(Cuboid::new(WALL_THICK, 0.90, DOOR_WIDTH)),
                corbel_ns: m.add(Cuboid::new(0.50, 0.36, WALL_THICK + 0.03)),
                corbel_ew: m.add(Cuboid::new(WALL_THICK + 0.03, 0.36, 0.50)),
                // Inset EW skirts strictly inside NS skirt inner faces -> ZERO corner Z-fighting!
                skirt_solid_ns: m.add(Cuboid::new(inner_ew - 0.008, 0.18, 0.03)),
                skirt_solid_ew: m.add(Cuboid::new(0.03, 0.18, inner_ew - 0.072)),
                skirt_seg_ns: m.add(Cuboid::new(seg_len_ew - 0.004, 0.18, 0.03)),
                skirt_seg_ew: m.add(Cuboid::new(0.03, 0.18, seg_len_ew - 0.036)),
                void_pylon: m.add(Cuboid::new(0.22, 3.6, 0.22)),
                void_bar: m.add(Cuboid::new(CHUNK_SIZE - 0.5, 0.08, 0.14)),
                weaving_trim: m.add(Cuboid::new(0.12, WALL_HEIGHT, 0.12)),
                pillar: m.add(Cuboid::new(0.78, WALL_HEIGHT, 0.78)),
                inverted_shadow: m.add(Cuboid::new(0.70, 0.02, 2.4)),
                chair_seat: m.add(Cuboid::new(0.62, 0.08, 0.62)),
                chair_back: m.add(Cuboid::new(0.62, 0.56, 0.08)),
                chair_leg: m.add(Cuboid::new(0.07, 0.44, 0.07)),
                desk_top: m.add(Cuboid::new(1.45, 0.09, 0.78)),
                desk_leg: m.add(Cuboid::new(0.08, 0.715, 0.08)),
                ladder_rail: m.add(Cylinder::new(0.035, 2.2)),
                ladder_rung: m.add(Cylinder::new(0.025, 0.56)),
                stair_steps,
                clock_face: m.add(Cylinder::new(0.45, 0.06)),
                clock_hour_hand: m.add(Cuboid::new(0.055, 0.22, 0.018)),
                clock_min_hand: m.add(Cuboid::new(0.036, 0.34, 0.018)),
                plaque_body: m.add(Cuboid::new(1.55, 0.65, 0.05)),
                plaque_bar1: m.add(Cuboid::new(1.42, 0.08, 0.02)),
                plaque_bar2: m.add(Cuboid::new(1.15, 0.06, 0.02)),
                exit_sign: m.add(Cuboid::new(0.95, 0.34, 0.08)),
                door_post: m.add(Cuboid::new(0.16, 2.41, 0.22)),
                door_lintel: m.add(Cuboid::new(1.52, 0.18, 0.22)),
                ceiling_light: m.add(Cuboid::new(2.2, 0.06, 0.55)),
                pot_base: m.add(Cylinder::new(0.32, 0.48)),
                pot_foliage: m.add(Sphere::new(0.36)),
                terminal_base: m.add(Cuboid::new(0.75, 1.05, 0.55)),
                terminal_screen: m.add(Cuboid::new(0.62, 0.44, 0.06)),
                graffiti_panel: m.add(Cuboid::new(1.65, 0.92, 0.04)),
                server_rack: m.add(Cuboid::new(0.95, 2.45, 0.85)),
            }
        };

        Self {
            theme_mats,
            meshes: shared_meshes,
            pool_water_mat,
            baseboard_mat,
            hazard_mat,
            weaving_mat,
            void_beacon_mat,
            metal_mat,
            wood_mat,
            clue_mat,
            concrete_prop_mat,
            clock_face_mat,
            clock_face_clue_mat,
            dark_hand_mat,
            shadow_mat,
            light_panel_mat,
            warm_troffer_mat,
            plaque_mat,
            terminal_screen_mat,
            graffiti_mat,
            server_rack_mat,
            exit_mat,
            plant_mat,
        }
    }
}

/// Build a repeating procedural RGBA8 sRGB texture with a full box-filtered mipmap chain and
/// trilinear + 4x anisotropic sampling (eliminates rotational moiré shimmering on all 5 platforms!).
fn make_repeating_image(size: u32, base_rgba: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        base_rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );

    let mut cur_w = size as usize;
    let mut cur_h = size as usize;
    let mut prev = img.data.clone();
    let mut mip_count = 1u32;

    while cur_w > 1 || cur_h > 1 {
        let next_w = (cur_w / 2).max(1);
        let next_h = (cur_h / 2).max(1);
        let mut next = Vec::with_capacity(next_w * next_h * 4);
        for y in 0..next_h {
            let sy0 = (y * 2).min(cur_h - 1);
            let sy1 = (y * 2 + 1).min(cur_h - 1);
            for x in 0..next_w {
                let sx0 = (x * 2).min(cur_w - 1);
                let sx1 = (x * 2 + 1).min(cur_w - 1);
                let i00 = (sy0 * cur_w + sx0) * 4;
                let i10 = (sy0 * cur_w + sx1) * 4;
                let i01 = (sy1 * cur_w + sx0) * 4;
                let i11 = (sy1 * cur_w + sx1) * 4;
                for c in 0..4 {
                    let sum = prev[i00 + c] as u32
                        + prev[i10 + c] as u32
                        + prev[i01 + c] as u32
                        + prev[i11 + c] as u32;
                    next.push(((sum + 2) / 4) as u8);
                }
            }
        }
        img.data.extend_from_slice(&next);
        prev = next;
        cur_w = next_w;
        cur_h = next_h;
        mip_count += 1;
    }

    img.texture_descriptor.mip_level_count = mip_count;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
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

/// Synchronize dirty or newly nearby chunks from `DreamDirector` into live 3D meshes while
/// distance-culling chunks beyond Chebyshev distance 3 (zero entity/light bloat!).
pub fn sync_dream_chunks(
    mut commands: Commands,
    state: Res<State<GameState>>,
    mut session: ResMut<GameSession>,
    assets: Res<ProceduralAssets>,
    existing_roots: Query<(Entity, &ChunkRoot)>,
) {
    // Skip chunk streaming during Awakening (prevents same-frame respawn into Bedroom/Title!) & Bedroom.
    if matches!(*state.get(), GameState::Bedroom | GameState::Awakening) {
        return;
    }

    let center = session.current_chunk;

    let mut spawned: HashMap<ChunkCoord, Entity> = HashMap::new();
    for (entity, root) in &existing_roots {
        if root.coord.chebyshev_distance(center) > CHUNK_CULL_RADIUS {
            commands.entity(entity).despawn_recursive();
        } else {
            spawned.insert(root.coord, entity);
        }
    }

    let to_build: Vec<ChunkCoord> = session
        .director
        .chunks
        .values()
        .filter(|c| {
            c.coord.chebyshev_distance(center) <= CHUNK_CULL_RADIUS
                && (c.dirty_render || !spawned.contains_key(&c.coord))
        })
        .map(|c| c.coord)
        .collect();

    if to_build.is_empty() {
        return;
    }

    let hint_glow = session.config.difficulty.flaw_hint_glow();
    for coord in to_build {
        if let Some(old_entity) = spawned.remove(&coord) {
            commands.entity(old_entity).despawn_recursive();
        }
        if let Some(chunk) = session.director.chunks.get_mut(&coord) {
            chunk.dirty_render = false;
            let lifecycle = chunk.lifecycle;
            let bp = chunk.blueprint.clone();
            match bp {
                None => spawn_pending_void_chunk(&mut commands, coord, &assets),
                Some(blueprint) => spawn_blueprint_chunk(
                    &mut commands,
                    coord,
                    center,
                    lifecycle,
                    &blueprint,
                    hint_glow,
                    &assets,
                ),
            }
        }
    }
}

fn spawn_pending_void_chunk(commands: &mut Commands, coord: ChunkCoord, assets: &ProceduralAssets) {
    let [cx, cz] = coord.world_center();
    let half = CHUNK_SIZE * 0.5;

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
                    Mesh3d(assets.meshes.void_pylon.clone()),
                    MeshMaterial3d(assets.void_beacon_mat.clone()),
                    Transform::from_xyz(dx, 1.8, dz),
                    PendingVoidBeacon {
                        base_y: 1.8,
                        phase: i as f32 * 1.3,
                    },
                ));
            }
            parent.spawn((
                Mesh3d(assets.meshes.void_bar.clone()),
                MeshMaterial3d(assets.weaving_mat.clone()),
                Transform::from_xyz(0.0, 0.06, -half + 0.2),
            ));
            parent.spawn((
                Mesh3d(assets.meshes.void_bar.clone()),
                MeshMaterial3d(assets.weaving_mat.clone()),
                Transform::from_xyz(0.0, 0.06, half - 0.2),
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
                    center_offset: Vec3::ZERO,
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
    player_chunk: ChunkCoord,
    lifecycle: ChunkLifecycle,
    bp: &ChunkBlueprint,
    hint_glow: f32,
    assets: &ProceduralAssets,
) {
    let [cx, cz] = coord.world_center();
    let half = CHUNK_SIZE * 0.5;
    let is_weaving = matches!(lifecycle, ChunkLifecycle::Weaving { .. });
    let tm = assets.mats_for(bp.theme);

    let floor_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        tm.floor.clone()
    };
    let wall_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        tm.wall.clone()
    };
    let ceiling_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else {
        tm.ceiling.clone()
    };

    let initial_scale_y = match lifecycle {
        ChunkLifecycle::Weaving { progress } => 0.1 + progress * 0.9,
        _ => 1.0,
    };

    // Keep outer chunk shell 100% axis-aligned & watertight with adjacent chunks (ZERO skybox tears!).
    let mut root_entity = commands.spawn((
        DreamWorldEntity,
        ChunkRoot { coord },
        Transform::from_xyz(cx, 0.0, cz).with_scale(Vec3::new(1.0, initial_scale_y, 1.0)),
        Visibility::default(),
    ));
    if is_weaving {
        root_entity.insert(WeavingVisual { coord });
    }

    let is_breathing = !is_weaving && bp.non_euclidean == NonEuclideanEffect::BreathingStretch;
    let is_escher = !is_weaving && bp.non_euclidean == NonEuclideanEffect::EscherTilt;
    let breath_phase = (coord.x * 3 + coord.z * 5) as f32;

    root_entity.with_children(|parent| {
        // Floor slab
        parent.spawn((
            Mesh3d(assets.meshes.floor_plane.clone()),
            MeshMaterial3d(floor_mat),
        ));

        // Poolrooms Level 37 signature shallow glowing caustic water basin + coping ledges!
        if bp.theme == RoomTheme::Poolroom && !is_weaving {
            parent.spawn((
                Mesh3d(assets.meshes.pool_water_plane.clone()),
                MeshMaterial3d(assets.pool_water_mat.clone()),
                Transform::from_xyz(0.0, 0.10, 0.0),
                PoolWaterSurface {
                    base_y: 0.10,
                    phase: (coord.x + coord.z) as f32 * 0.8,
                },
            ));
            // Raised white tiled pool border coping (lifted 2mm off floor -> zero Z-fighting!)
            for (px, pz, mesh) in [
                (0.0, -3.75, assets.meshes.coping_ns.clone()),
                (0.0, 3.75, assets.meshes.coping_ns.clone()),
                (-3.75, 0.0, assets.meshes.coping_ew.clone()),
                (3.75, 0.0, assets.meshes.coping_ew.clone()),
            ] {
                parent.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(wall_mat.clone()),
                    Transform::from_xyz(px, 0.072, pz),
                ));
            }
        }

        // Backrooms Level 0 authentic offset partition wall & recessed 2x4 troffer lights!
        if bp.theme == RoomTheme::FluorescentHall && !is_weaving && !(coord.x == 0 && coord.z == 0)
        {
            parent.spawn((
                Mesh3d(assets.meshes.partition_wall.clone()),
                MeshMaterial3d(wall_mat.clone()),
                Transform::from_xyz(0.0, WALL_HEIGHT * 0.5, 0.6),
                WallCollider {
                    min: Vec2::new(cx - 1.6, cz + 0.46),
                    max: Vec2::new(cx + 1.6, cz + 0.74),
                    max_y: WALL_HEIGHT,
                },
            ));
            parent.spawn((
                Mesh3d(assets.meshes.partition_skirt.clone()),
                MeshMaterial3d(assets.baseboard_mat.clone()),
                Transform::from_xyz(0.0, 0.082, 0.6),
            ));
            for x_off in [-2.6, 2.6] {
                parent.spawn((
                    Mesh3d(assets.meshes.troffer_box.clone()),
                    MeshMaterial3d(assets.warm_troffer_mat.clone()),
                    // Strictly below BreathingInterior ceiling low bound (3.75m) -> ZERO clipping!
                    Transform::from_xyz(x_off, WALL_HEIGHT - 0.14, -1.6),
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
                    Mesh3d(assets.meshes.conduit_pipe.clone()),
                    MeshMaterial3d(assets.metal_mat.clone()),
                    Transform::from_xyz(px, WALL_HEIGHT - 0.34, 0.0)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
            }
        }

        // Ceiling slab: bottom sits at WALL_HEIGHT-0.05 (3.80m) so +-0.05m breathing stays strictly
        // within [3.75, 3.85] -> ZERO skybox gaps above outer walls and ZERO troffer clipping!
        if bp.theme != RoomTheme::FogCourtyard {
            let ceil_base_y = WALL_HEIGHT + 0.05;
            let mut ceil_ent = parent.spawn((
                Mesh3d(assets.meshes.ceiling_slab.clone()),
                MeshMaterial3d(ceiling_mat),
                Transform::from_xyz(0.0, ceil_base_y, 0.0),
            ));
            if is_breathing {
                ceil_ent.insert(BreathingInterior {
                    base_y: ceil_base_y,
                    phase: breath_phase,
                });
            }
        }

        let skirt_mat = if is_weaving {
            None
        } else {
            match bp.theme {
                RoomTheme::FluorescentHall => Some(assets.baseboard_mat.clone()),
                RoomTheme::BackstageMaintenance | RoomTheme::ServerCore => {
                    Some(assets.hazard_mat.clone())
                }
                _ => None,
            }
        };

        // Cardinal walls with walkable 3.4m doorways & ZERO corner Z-fighting!
        for (side, open) in [
            (0u8, bp.doors.north),
            (1u8, bp.doors.south),
            (2u8, bp.doors.east),
            (3u8, bp.doors.west),
        ] {
            spawn_cardinal_wall(
                parent,
                assets,
                wall_mat.clone(),
                skirt_mat.clone(),
                Vec2::new(cx, cz),
                side,
                open,
                bp.theme == RoomTheme::Poolroom,
            );
        }

        // Atmospheric light (range 12.5m; visibility toggled so <= 9 lights active at any time!)
        let [lr, lg, lb] = bp.light_rgb;
        let intensity = match bp.theme {
            RoomTheme::ServerCore => 650_000.0,
            RoomTheme::BackstageMaintenance => 880_000.0,
            RoomTheme::FluorescentHall => 1_150_000.0,
            _ => 1_350_000.0,
        };
        let initial_vis = if coord.chebyshev_distance(player_chunk) <= CHUNK_LIGHT_RADIUS {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        parent.spawn((
            ChunkLight { coord },
            PointLight {
                intensity,
                range: 12.5,
                shadows_enabled: false,
                color: Color::srgb(lr, lg, lb),
                ..default()
            },
            Transform::from_xyz(0.0, WALL_HEIGHT - 0.45, 0.0),
            initial_vis,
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
                    center_offset: Vec3::ZERO,
                    half_extents: Vec3::new(4.2, 2.0, 4.2),
                    is_bedroom_sixth_flaw: false,
                },
            ));
        }

        for (idx, prop) in bp.props.iter().enumerate() {
            spawn_prop_geometry(
                parent, coord, idx, prop, bp.theme, is_weaving, is_escher, hint_glow, assets,
            );
        }

        if is_weaving {
            for (dx, dz) in [
                (-half + 0.30, -half + 0.30),
                (half - 0.30, -half + 0.30),
                (-half + 0.30, half - 0.30),
                (half - 0.30, half - 0.30),
            ] {
                parent.spawn((
                    Mesh3d(assets.meshes.weaving_trim.clone()),
                    MeshMaterial3d(assets.void_beacon_mat.clone()),
                    Transform::from_xyz(dx, WALL_HEIGHT * 0.5, dz),
                ));
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_cardinal_wall(
    parent: &mut ChildBuilder,
    assets: &ProceduralAssets,
    mat: Handle<StandardMaterial>,
    skirt_mat: Option<Handle<StandardMaterial>>,
    chunk_center: Vec2,
    side: u8,
    has_door: bool,
    arched_pool_header: bool,
) {
    let half = CHUNK_SIZE * 0.5;
    let inner_ew = CHUNK_SIZE - 2.0 * WALL_THICK;
    let seg_len_ns = (CHUNK_SIZE - DOOR_WIDTH) * 0.5;
    let seg_off_ns = (DOOR_WIDTH + seg_len_ns) * 0.5;
    let seg_len_ew = (inner_ew - DOOR_WIDTH) * 0.5;
    let seg_off_ew = (DOOR_WIDTH + seg_len_ew) * 0.5;

    let spawn_box =
        |p: &mut ChildBuilder, mesh: Handle<Mesh>, local: Vec3, collider_size: Option<Vec2>| {
            let mut ent = p.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(local),
            ));
            if let Some(sz) = collider_size {
                let wx = chunk_center.x + local.x;
                let wz = chunk_center.y + local.z;
                ent.insert(WallCollider {
                    min: Vec2::new(wx - sz.x * 0.5, wz - sz.y * 0.5),
                    max: Vec2::new(wx + sz.x * 0.5, wz + sz.y * 0.5),
                    max_y: WALL_HEIGHT,
                });
            }
        };

    match side {
        0 | 1 => {
            // North / South walls span full CHUNK_SIZE along X.
            let z = if side == 0 {
                -half + WALL_THICK * 0.5
            } else {
                half - WALL_THICK * 0.5
            };
            let skirt_z = if side == 0 {
                -half + WALL_THICK + 0.017
            } else {
                half - WALL_THICK - 0.017
            };
            if has_door {
                spawn_box(
                    parent,
                    assets.meshes.wall_seg_ns.clone(),
                    Vec3::new(-seg_off_ns, WALL_HEIGHT * 0.5, z),
                    Some(Vec2::new(seg_len_ns, WALL_THICK)),
                );
                spawn_box(
                    parent,
                    assets.meshes.wall_seg_ns.clone(),
                    Vec3::new(seg_off_ns, WALL_HEIGHT * 0.5, z),
                    Some(Vec2::new(seg_len_ns, WALL_THICK)),
                );
                spawn_box(
                    parent,
                    assets.meshes.wall_lintel_ns.clone(),
                    Vec3::new(0.0, WALL_HEIGHT - 0.45, z),
                    None,
                );
                if let Some(sk) = &skirt_mat {
                    let skirt_seg_ns_off = DOOR_WIDTH * 0.5 + (seg_len_ew - 0.004) * 0.5;
                    for sx in [-skirt_seg_ns_off, skirt_seg_ns_off] {
                        parent.spawn((
                            Mesh3d(assets.meshes.skirt_seg_ns.clone()),
                            MeshMaterial3d(sk.clone()),
                            Transform::from_xyz(sx, 0.092, skirt_z),
                        ));
                    }
                }
                if arched_pool_header {
                    // Inset 1.5cm inward so corbels stay strictly within [-half, +half] chunk bounds!
                    let corbel_z = if side == 0 {
                        -half + (WALL_THICK + 0.03) * 0.5
                    } else {
                        half - (WALL_THICK + 0.03) * 0.5
                    };
                    for sx in [-1.45, 1.45] {
                        spawn_box(
                            parent,
                            assets.meshes.corbel_ns.clone(),
                            Vec3::new(sx, WALL_HEIGHT - 1.08, corbel_z),
                            None,
                        );
                    }
                }
            } else {
                spawn_box(
                    parent,
                    assets.meshes.wall_solid_ns.clone(),
                    Vec3::new(0.0, WALL_HEIGHT * 0.5, z),
                    Some(Vec2::new(CHUNK_SIZE, WALL_THICK)),
                );
                if let Some(sk) = &skirt_mat {
                    parent.spawn((
                        Mesh3d(assets.meshes.skirt_solid_ns.clone()),
                        MeshMaterial3d(sk.clone()),
                        Transform::from_xyz(0.0, 0.092, skirt_z),
                    ));
                }
            }
        }
        _ => {
            // East / West walls are INSET along Z by WALL_THICK at both ends -> ZERO corner Z-fighting!
            let x = if side == 2 {
                half - WALL_THICK * 0.5
            } else {
                -half + WALL_THICK * 0.5
            };
            let skirt_x = if side == 2 {
                half - WALL_THICK - 0.017
            } else {
                -half + WALL_THICK + 0.017
            };
            if has_door {
                spawn_box(
                    parent,
                    assets.meshes.wall_seg_ew.clone(),
                    Vec3::new(x, WALL_HEIGHT * 0.5, -seg_off_ew),
                    Some(Vec2::new(WALL_THICK, seg_len_ew)),
                );
                spawn_box(
                    parent,
                    assets.meshes.wall_seg_ew.clone(),
                    Vec3::new(x, WALL_HEIGHT * 0.5, seg_off_ew),
                    Some(Vec2::new(WALL_THICK, seg_len_ew)),
                );
                spawn_box(
                    parent,
                    assets.meshes.wall_lintel_ew.clone(),
                    Vec3::new(x, WALL_HEIGHT - 0.45, 0.0),
                    None,
                );
                if let Some(sk) = &skirt_mat {
                    let skirt_seg_ew_off = DOOR_WIDTH * 0.5 + (seg_len_ew - 0.036) * 0.5;
                    for sz in [-skirt_seg_ew_off, skirt_seg_ew_off] {
                        parent.spawn((
                            Mesh3d(assets.meshes.skirt_seg_ew.clone()),
                            MeshMaterial3d(sk.clone()),
                            Transform::from_xyz(skirt_x, 0.092, sz),
                        ));
                    }
                }
                if arched_pool_header {
                    let corbel_x = if side == 2 {
                        half - (WALL_THICK + 0.03) * 0.5
                    } else {
                        -half + (WALL_THICK + 0.03) * 0.5
                    };
                    for sz in [-1.45, 1.45] {
                        spawn_box(
                            parent,
                            assets.meshes.corbel_ew.clone(),
                            Vec3::new(corbel_x, WALL_HEIGHT - 1.08, sz),
                            None,
                        );
                    }
                }
            } else {
                spawn_box(
                    parent,
                    assets.meshes.wall_solid_ew.clone(),
                    Vec3::new(x, WALL_HEIGHT * 0.5, 0.0),
                    Some(Vec2::new(WALL_THICK, inner_ew)),
                );
                if let Some(sk) = &skirt_mat {
                    parent.spawn((
                        Mesh3d(assets.meshes.skirt_solid_ew.clone()),
                        MeshMaterial3d(sk.clone()),
                        Transform::from_xyz(skirt_x, 0.092, 0.0),
                    ));
                }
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
    theme: RoomTheme,
    is_weaving: bool,
    is_escher_room: bool,
    hint_glow: f32,
    assets: &ProceduralAssets,
) {
    let mut pos = Vec3::new(prop.pos[0], prop.pos[1], prop.pos[2]);
    let mut rot = Quat::from_rotation_y(prop.rot_y);
    if prop.anomaly == AnomalyKind::UpsideDownProp {
        rot *= Quat::from_rotation_z(PI);
        pos.y = pos.y.max(0.85);
    } else if is_escher_room
        && matches!(
            prop.kind,
            PropKind::ExitSign | PropKind::Chair | PropKind::Desk | PropKind::DoorFrame
        )
    {
        // Tilt interior furnishings subtly inside Escher rooms while keeping outer walls watertight!
        rot *= Quat::from_rotation_z(5.5_f32.to_radians());
    }

    let has_clue = prop.anomaly.is_flaw() && hint_glow > 0.01;
    let pick_mat = |normal: &Handle<StandardMaterial>| -> Handle<StandardMaterial> {
        if is_weaving {
            assets.weaving_mat.clone()
        } else {
            normal.clone()
        }
    };

    let base_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else if has_clue {
        assets.clue_mat.clone()
    } else {
        assets.wood_mat.clone()
    };
    let structural_mat = if is_weaving {
        assets.weaving_mat.clone()
    } else if has_clue {
        assets.clue_mat.clone()
    } else if matches!(
        theme,
        RoomTheme::Poolroom | RoomTheme::FluorescentHall | RoomTheme::CheckeredAtrium
    ) {
        assets.mats_for(theme).wall.clone()
    } else {
        assets.concrete_prop_mat.clone()
    };

    // Unscaled local-space center offset & half-extents (OBB raycast accounts for live rotation & scale!)
    let (center_offset, half_extents) = match prop.kind {
        PropKind::Pillar => (
            Vec3::new(0.0, WALL_HEIGHT * 0.5, 0.0),
            Vec3::new(0.55, WALL_HEIGHT * 0.5, 0.55),
        ),
        PropKind::Chair => (Vec3::new(0.0, 0.56, 0.0), Vec3::new(0.45, 0.62, 0.45)),
        PropKind::Desk => (Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.85, 0.52, 0.55)),
        PropKind::PoolLadder => (Vec3::new(0.0, 1.1, 0.0), Vec3::new(0.45, 1.15, 0.35)),
        PropKind::Staircase => (Vec3::new(0.0, 1.8, 0.0), Vec3::new(0.95, 1.85, 1.7)),
        PropKind::DoorFrame => (Vec3::new(0.0, 1.3, 0.0), Vec3::new(0.92, 1.35, 0.32)),
        PropKind::ServerRack => (Vec3::new(0.0, 1.225, 0.0), Vec3::new(0.62, 1.28, 0.55)),
        PropKind::Terminal => (Vec3::new(0.0, 0.82, 0.0), Vec3::new(0.52, 0.85, 0.45)),
        PropKind::PlantPot => (Vec3::new(0.0, 0.55, 0.0), Vec3::new(0.48, 0.60, 0.48)),
        PropKind::Plaque | PropKind::Graffiti => (Vec3::ZERO, Vec3::new(0.92, 0.55, 0.28)),
        PropKind::ExitSign => (Vec3::ZERO, Vec3::new(0.60, 0.30, 0.25)),
        PropKind::WallClock => (Vec3::ZERO, Vec3::new(0.54, 0.54, 0.25)),
        PropKind::CeilingLight => (Vec3::ZERO, Vec3::new(1.2, 0.22, 0.45)),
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
            center_offset,
            half_extents,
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

    let metal = pick_mat(&assets.metal_mat);

    holder.with_children(|p| match prop.kind {
        PropKind::Pillar => {
            p.spawn((
                Mesh3d(assets.meshes.pillar.clone()),
                MeshMaterial3d(structural_mat.clone()),
                Transform::from_xyz(0.0, WALL_HEIGHT * 0.5, 0.0),
            ));
            if prop.anomaly == AnomalyKind::InvertedShadow && !is_weaving {
                // Rotate chunk-space vector toward center light into local prop space by `-prop.rot_y`.
                let world_dir = Vec2::new(-pos.x, -pos.z).normalize_or(Vec2::X);
                let cos_r = prop.rot_y.cos();
                let sin_r = prop.rot_y.sin();
                let local_dir = Vec2::new(
                    world_dir.x * cos_r - world_dir.y * sin_r,
                    world_dir.x * sin_r + world_dir.y * cos_r,
                )
                .normalize_or(Vec2::X);
                let yaw = local_dir.x.atan2(local_dir.y);
                let (offset_len, z_scale) = if theme == RoomTheme::Poolroom {
                    // Keep Poolroom inverted shadow strictly on the dry tile apron clear of coping/water!
                    (0.58, 0.44)
                } else {
                    (1.3, 1.0)
                };
                p.spawn((
                    Mesh3d(assets.meshes.inverted_shadow.clone()),
                    MeshMaterial3d(assets.shadow_mat.clone()),
                    // 3cm off floor -> ZERO Z-fighting!
                    Transform::from_xyz(local_dir.x * offset_len, 0.03, local_dir.y * offset_len)
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(Vec3::new(1.0, 1.0, z_scale)),
                ));
            }
        }
        PropKind::Chair => {
            // Exact flush non-overlapping joints: legs [0..0.44], seat [0.44..0.52], back [0.52..1.08]
            p.spawn((
                Mesh3d(assets.meshes.chair_seat.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.48, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.meshes.chair_back.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.80, -0.27),
            ));
            for (lx, lz) in [(-0.26, -0.26), (0.26, -0.26), (-0.26, 0.26), (0.26, 0.26)] {
                p.spawn((
                    Mesh3d(assets.meshes.chair_leg.clone()),
                    MeshMaterial3d(metal.clone()),
                    Transform::from_xyz(lx, 0.22, lz),
                ));
            }
        }
        PropKind::Desk => {
            // Flush non-overlapping joints: legs [0..0.715], top [0.715..0.805]
            p.spawn((
                Mesh3d(assets.meshes.desk_top.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.76, 0.0),
            ));
            for (lx, lz) in [(-0.64, -0.32), (0.64, -0.32), (-0.64, 0.32), (0.64, 0.32)] {
                p.spawn((
                    Mesh3d(assets.meshes.desk_leg.clone()),
                    MeshMaterial3d(metal.clone()),
                    Transform::from_xyz(lx, 0.3575, lz),
                ));
            }
        }
        PropKind::PoolLadder => {
            for lx in [-0.28, 0.28] {
                p.spawn((
                    Mesh3d(assets.meshes.ladder_rail.clone()),
                    MeshMaterial3d(metal.clone()),
                    Transform::from_xyz(lx, 1.1, 0.0),
                ));
            }
            for step in 0..5 {
                let y = 0.35 + step as f32 * 0.36;
                p.spawn((
                    Mesh3d(assets.meshes.ladder_rung.clone()),
                    MeshMaterial3d(metal.clone()),
                    Transform::from_xyz(0.0, y, 0.0)
                        .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
            }
        }
        PropKind::Staircase => {
            for (step, step_mesh) in assets.meshes.stair_steps.iter().enumerate() {
                let h = 0.40 * (step as f32 + 1.0);
                let z = -1.4 + step as f32 * 0.342;
                p.spawn((
                    Mesh3d(step_mesh.clone()),
                    MeshMaterial3d(structural_mat.clone()),
                    Transform::from_xyz(0.0, h * 0.5, z),
                ));
            }
        }
        PropKind::WallClock => {
            let face_mat = if is_weaving {
                assets.weaving_mat.clone()
            } else if has_clue {
                assets.clock_face_clue_mat.clone()
            } else {
                assets.clock_face_mat.clone()
            };
            p.spawn((
                Mesh3d(assets.meshes.clock_face.clone()),
                MeshMaterial3d(face_mat),
                Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            let speed = if prop.anomaly == AnomalyKind::BackwardsClock {
                2.5
            } else {
                -0.55
            };
            // Asymmetric off-center hour & minute hands so CW vs CCW rotation is crystal-clear!
            p.spawn((
                Transform::from_xyz(0.0, 0.0, 0.042),
                Visibility::default(),
                BackwardsClockHand {
                    speed: speed * 0.16,
                },
            ))
            .with_children(|pivot| {
                pivot.spawn((
                    Mesh3d(assets.meshes.clock_hour_hand.clone()),
                    MeshMaterial3d(pick_mat(&assets.dark_hand_mat)),
                    Transform::from_xyz(0.0, 0.095, 0.0),
                ));
            });
            p.spawn((
                Transform::from_xyz(0.0, 0.0, 0.064),
                Visibility::default(),
                BackwardsClockHand { speed },
            ))
            .with_children(|pivot| {
                pivot.spawn((
                    Mesh3d(assets.meshes.clock_min_hand.clone()),
                    MeshMaterial3d(pick_mat(&assets.exit_mat)),
                    Transform::from_xyz(0.0, 0.15, 0.0),
                ));
            });
        }
        PropKind::Plaque => {
            p.spawn((
                Mesh3d(assets.meshes.plaque_body.clone()),
                MeshMaterial3d(pick_mat(&assets.plaque_mat)),
            ));
            // Accent bars placed strictly in front of body front face (z=0.025) -> ZERO Z-fighting!
            p.spawn((
                Mesh3d(assets.meshes.plaque_bar1.clone()),
                MeshMaterial3d(pick_mat(&assets.light_panel_mat)),
                Transform::from_xyz(0.0, 0.16, 0.036),
            ));
            p.spawn((
                Mesh3d(assets.meshes.plaque_bar2.clone()),
                MeshMaterial3d(metal.clone()),
                Transform::from_xyz(-0.1, -0.06, 0.036),
            ));
        }
        PropKind::ExitSign => {
            p.spawn((
                Mesh3d(assets.meshes.exit_sign.clone()),
                MeshMaterial3d(pick_mat(&assets.exit_mat)),
            ));
        }
        PropKind::DoorFrame => {
            // Exact flush non-overlapping corners: posts [0..2.41], lintel [2.41..2.59]
            p.spawn((
                Mesh3d(assets.meshes.door_post.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(-0.68, 1.205, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.meshes.door_post.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.68, 1.205, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.meshes.door_lintel.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 2.50, 0.0),
            ));
        }
        PropKind::CeilingLight => {
            p.spawn((
                Mesh3d(assets.meshes.ceiling_light.clone()),
                MeshMaterial3d(pick_mat(&assets.light_panel_mat)),
            ));
        }
        PropKind::PlantPot => {
            p.spawn((
                Mesh3d(assets.meshes.pot_base.clone()),
                MeshMaterial3d(base_mat.clone()),
                Transform::from_xyz(0.0, 0.24, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.meshes.pot_foliage.clone()),
                MeshMaterial3d(pick_mat(&assets.plant_mat)),
                Transform::from_xyz(0.0, 0.72, 0.0),
            ));
        }
        PropKind::Terminal => {
            p.spawn((
                Mesh3d(assets.meshes.terminal_base.clone()),
                MeshMaterial3d(pick_mat(&assets.plaque_mat)),
                Transform::from_xyz(0.0, 0.525, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.meshes.terminal_screen.clone()),
                MeshMaterial3d(pick_mat(&assets.terminal_screen_mat)),
                Transform::from_xyz(0.0, 1.32, 0.08).with_rotation(Quat::from_rotation_x(-0.22)),
            ));
        }
        PropKind::Graffiti => {
            p.spawn((
                Mesh3d(assets.meshes.graffiti_panel.clone()),
                MeshMaterial3d(pick_mat(&assets.graffiti_mat)),
            ));
        }
        PropKind::ServerRack => {
            p.spawn((
                Mesh3d(assets.meshes.server_rack.clone()),
                MeshMaterial3d(pick_mat(&assets.server_rack_mat)),
                Transform::from_xyz(0.0, 1.225, 0.0),
            ));
        }
    });
}

/// Animate weaving chunks, pool water caustics, breathing interior ceilings, floating props,
/// backwards clocks, per-chunk light culling (<= 9 active PointLights), and full Awakening collapse.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn animate_dream_world(
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut session: ResMut<GameSession>,
    mut lights_q: Query<(&ChunkLight, &mut Visibility)>,
    mut transforms: ParamSet<(
        Query<(&WeavingVisual, &mut Transform)>,
        Query<(&PendingVoidBeacon, &mut Transform)>,
        Query<(&FloatingAnomaly, &mut Transform)>,
        Query<(&BackwardsClockHand, &mut Transform)>,
        Query<(&PoolWaterSurface, &mut Transform)>,
        Query<(&BreathingInterior, &mut Transform)>,
        Query<(&ChunkRoot, &mut Transform)>,
    )>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    let center = session.current_chunk;

    // Keep at most 9 nearby chunk lights enabled to eliminate mobile GPU light-cluster popping!
    for (cl, mut vis) in &mut lights_q {
        let desired = if cl.coord.chebyshev_distance(center) <= CHUNK_LIGHT_RADIUS {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != desired {
            *vis = desired;
        }
    }

    let mut newly_settled = Vec::new();
    for (weave, mut tf) in &mut transforms.p0() {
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

    for (beacon, mut tf) in &mut transforms.p1() {
        tf.translation.y = beacon.base_y + (t * 2.8 + beacon.phase).sin() * 0.18;
    }

    for (floating, mut tf) in &mut transforms.p2() {
        tf.translation.y = floating.base_y + (t * 1.9 + floating.phase).sin() * 0.22;
        tf.rotate_y(dt * 0.35);
    }

    for (hand, mut tf) in &mut transforms.p3() {
        tf.rotate_z(dt * hand.speed);
    }

    for (water, mut tf) in &mut transforms.p4() {
        tf.translation.y = water.base_y + (t * 1.3 + water.phase).sin() * 0.025;
    }

    for (interior, mut tf) in &mut transforms.p5() {
        let wave = (t * 0.95 + interior.phase).sin();
        tf.translation.y = interior.base_y + wave * 0.05;
    }

    if *state.get() == GameState::Awakening {
        let peel = (session.awakening_timer * 0.55).clamp(0.0, 0.92);
        let is_breach = session.progress.ending == Some(EndingKind::VoidBreach);
        for (root, mut tf) in &mut transforms.p6() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_mipmapped_textures_have_exact_wgpu_byte_lengths() {
        let img256 = make_repeating_image(256, vec![128u8; 256 * 256 * 4]);
        assert_eq!(img256.texture_descriptor.mip_level_count, 9);
        assert_eq!(img256.data.len(), 349_524);

        let img128 = make_repeating_image(128, vec![64u8; 128 * 128 * 4]);
        assert_eq!(img128.texture_descriptor.mip_level_count, 8);
        assert_eq!(img128.data.len(), 87_380);
    }
}
