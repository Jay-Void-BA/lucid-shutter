use bevy::prelude::*;
use dream_core::logging::{log_event, LogLevel};

/// Global UI font handle (embedded open-source CJK TTF when built by CI, default fallback otherwise).
#[derive(Resource, Clone)]
pub struct UiFont(pub Handle<Font>);

impl UiFont {
    pub fn style(&self, size: f32) -> TextFont {
        TextFont {
            font: self.0.clone(),
            font_size: size,
            ..default()
        }
    }
}

pub fn setup_ui_font(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    #[cfg(has_embedded_cjk_font)]
    let handle = {
        let bytes = include_bytes!("../assets/fonts/cjk.ttf");
        match Font::try_from_bytes(bytes.to_vec()) {
            Ok(font) => {
                log_event(
                    LogLevel::Info,
                    "font",
                    format!("loaded embedded CJK UI font ({} bytes)", bytes.len()),
                );
                fonts.add(font)
            }
            Err(err) => {
                log_event(
                    LogLevel::Warn,
                    "font",
                    format!("failed to parse embedded CJK font: {err:?}; using default font"),
                );
                Handle::default()
            }
        }
    };

    #[cfg(not(has_embedded_cjk_font))]
    let handle = {
        let _ = &mut fonts;
        log_event(
            LogLevel::Info,
            "font",
            "no embedded CJK font detected; using built-in Bevy font",
        );
        Handle::default()
    };

    commands.insert_resource(UiFont(handle));
}
