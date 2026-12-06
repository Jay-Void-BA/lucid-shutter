use std::path::Path;

use bevy::prelude::*;
use dream_core::logging::{log_event, LogLevel};

/// Global UI font handle: prefers native OS system sans-serif fonts first (Microsoft YaHei,
/// PingFang, Android/Linux NotoSansCJK/MiSans/HarmonyOS Sans), falling back to embedded
/// Noto Sans SC sans-serif only if OS font directories are unavailable.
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

impl FromWorld for UiFont {
    fn from_world(world: &mut World) -> Self {
        let mut fonts = world.resource_mut::<Assets<Font>>();
        if let Some((path, font)) = load_os_system_sans_font() {
            log_event(
                LogLevel::Info,
                "font",
                format!("loaded native OS system font: {path}"),
            );
            let handle = fonts.add(font);
            return UiFont(handle);
        }

        #[cfg(has_embedded_cjk_font)]
        let handle = {
            let bytes = include_bytes!("../assets/fonts/cjk_sans.otf");
            match Font::try_from_bytes(bytes.to_vec()) {
                Ok(font) => {
                    log_event(
                        LogLevel::Info,
                        "font",
                        format!(
                            "loaded fallback Noto Sans SC sans-serif system font ({} bytes)",
                            bytes.len()
                        ),
                    );
                    fonts.add(font)
                }
                Err(err) => {
                    log_event(
                        LogLevel::Warn,
                        "font",
                        format!(
                            "failed to parse fallback sans font: {err:?}; using Bevy default"
                        ),
                    );
                    Handle::default()
                }
            }
        };

        #[cfg(not(has_embedded_cjk_font))]
        let handle = {
            log_event(
                LogLevel::Info,
                "font",
                "no OS CJK system font or fallback detected; using built-in Bevy font",
            );
            Handle::default()
        };

        UiFont(handle)
    }
}

fn load_os_system_sans_font() -> Option<(String, Font)> {
    let candidates: &[&str] = {
        #[cfg(target_os = "windows")]
        {
            &[
                r"C:\Windows\Fonts\msyh.ttc",
                r"C:\Windows\Fonts\msyh.ttf",
                r"C:\Windows\Fonts\Deng.ttf",
                r"C:\Windows\Fonts\simhei.ttf",
                r"C:\Windows\Fonts\segoeui.ttf",
            ]
        }
        #[cfg(target_os = "macos")]
        {
            &[
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/STHeiti Medium.ttc",
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            ]
        }
        #[cfg(target_os = "ios")]
        {
            &[
                "/System/Library/Fonts/LanguageSupport/PingFang.ttc",
                "/System/Library/Fonts/Core/PingFang.ttc",
                "/System/Library/Fonts/CoreUI/PingFang.ttc",
                "/System/Library/Fonts/Core/STHeiti-Medium.ttc",
            ]
        }
        #[cfg(target_os = "android")]
        {
            // Prefer Simplified Chinese single-face sans fonts over NotoSansCJK-Regular.ttc
            // (whose TTC index 0 is Japanese Kanji in ab_glyph).
            &[
                "/system/fonts/NotoSansSC-Regular.otf",
                "/system/fonts/NotoSansSC-Regular.ttf",
                "/system/fonts/MiSans-Regular.ttf",
                "/system/fonts/HarmonyOS_Sans_SC_Regular.ttf",
                "/system/fonts/OPPOSans-Regular.ttf",
                "/system/fonts/vivoSansSC-Regular.ttf",
                "/system/fonts/DroidSansFallback.ttf",
            ]
        }
        #[cfg(target_os = "linux")]
        {
            &[
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/noto/NotoSansSC-Regular.ttf",
                "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            ]
        }
        #[cfg(not(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "linux"
        )))]
        {
            &[]
        }
    };

    for path in candidates {
        if let Some(font) = try_read_font(Path::new(path)) {
            return Some(((*path).to_string(), font));
        }
    }

    #[cfg(target_os = "android")]
    {
        for dir in ["/system/fonts", "/product/fonts"] {
            if let Some(found) = scan_android_system_cjk_sans(Path::new(dir)) {
                return Some(found);
            }
        }
    }

    None
}

fn try_read_font(path: &Path) -> Option<Font> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 4096 {
        return None;
    }
    Font::try_from_bytes(bytes).ok()
}

#[cfg(target_os = "android")]
fn scan_android_system_cjk_sans(dir: &Path) -> Option<(String, Font)> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        // Skip .ttc collections (Japanese index 0); fall back to embedded Noto Sans SC instead.
        let is_single_font = matches!(ext.as_deref(), Some("ttf" | "otf"));
        let is_sc_sans = lower.contains("sc")
            || lower.contains("misans")
            || lower.contains("harmony")
            || lower.contains("opposans")
            || lower.contains("vivosans")
            || lower.contains("fallback");
        let is_excluded = lower.contains("kai")
            || lower.contains("serif")
            || lower.contains("song")
            || lower.contains("mono")
            || lower.contains("emoji");
        if is_single_font && is_sc_sans && !is_excluded {
            if let Some(font) = try_read_font(&path) {
                return Some((path.display().to_string(), font));
            }
        }
    }
    None
}
