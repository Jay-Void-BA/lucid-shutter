use bevy::log::LogPlugin;
use bevy::prelude::*;
use dream_core::build_http_client;
use dream_core::logging::log_event;
use dream_core::logging::LogLevel;
use dream_core::logging::MaintenanceLogger;
use dream_core::stamina::HumanStamina;
use dream_core::Difficulty;

#[derive(Resource)]
struct SkeletonState {
    difficulty: Difficulty,
    stamina: HumanStamina,
    http_ready: bool,
}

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

/// Entry point shared across Windows, macOS, Linux, Android, and iOS.
pub fn run_app() {
    let min_level = MaintenanceLogger::global().min_level();
    let http_ready = build_http_client().is_ok();
    log_event(
        LogLevel::Info,
        "bootstrap",
        format!(
            "starting Lucid Shutter (log_level={}, http_tls_ready={})",
            min_level.label(),
            http_ready
        ),
    );
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.84, 0.87, 0.89)))
        .insert_resource(SkeletonState {
            difficulty: Difficulty::default(),
            stamina: HumanStamina::new(),
            http_ready,
        })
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
        .add_systems(Startup, setup_liminal_preview)
        .add_systems(Update, gentle_camera_breath)
        .run();
}

fn setup_liminal_preview(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    state: Res<SkeletonState>,
) {
    // Liminal poolroom-inspired preview room for Stage 1 five-platform smoke build.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(14.0, 14.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.76, 0.86, 0.88),
            perceptual_roughness: 0.35,
            ..default()
        })),
    ));

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.4, 2.8, 1.4))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.93, 0.90),
            perceptual_roughness: 0.65,
            ..default()
        })),
        Transform::from_xyz(0.0, 1.4, -4.0),
    ));

    commands.spawn((
        PointLight {
            intensity: 1_800_000.0,
            shadows_enabled: true,
            color: Color::srgb(0.95, 0.98, 1.0),
            ..default()
        },
        Transform::from_xyz(2.5, 4.5, 2.0),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 1.7, 4.2).looking_at(Vec3::new(0.0, 1.4, -4.0), Vec3::Y),
        DistanceFog {
            color: Color::srgba(0.84, 0.87, 0.89, 1.0),
            falloff: FogFalloff::Exponential { density: 0.045 },
            ..default()
        },
    ));

    let status = if state.http_ready { "ready" } else { "offline" };
    commands.spawn((
        Text::new(format!(
            "LUCID SHUTTER | {} | Stamina {:.0}% | TLS {}",
            state.difficulty.label(),
            state.stamina.current,
            status
        )),
        TextFont {
            font_size: 20.0,
            ..default()
        },
        TextColor(Color::srgb(0.12, 0.16, 0.20)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            left: Val::Px(16.0),
            ..default()
        },
    ));
}

fn gentle_camera_breath(time: Res<Time>, mut query: Query<&mut Transform, With<Camera3d>>) {
    let offset = (time.elapsed_secs() * 1.4).sin() * 0.03;
    for mut transform in &mut query {
        transform.translation.y = 1.7 + offset;
    }
}
