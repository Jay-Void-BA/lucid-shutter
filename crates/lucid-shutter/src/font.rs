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
                        format!("failed to parse fallback sans font: {err:?}; using Bevy default"),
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

/// Minimum byte size for a genuine CJK sans-serif font (all real Chinese sans fonts such as
/// YaHei, PingFang, NotoSansSC, MiSans, HarmonyOS Sans, OPPOSans, vivoSans, and WenQuanYi are
/// 3.5 MB–30 MB, whereas Latin-only fonts like Android's `CarroisGothicSC-Regular.ttf` (~41 KB)
/// or `SegoeUI.ttf` (~960 KB) lack Chinese glyphs).
const MIN_CJK_FONT_BYTES: usize = 1_500_000;

fn load_os_system_sans_font() -> Option<(String, Font)> {
    let candidates: &[&str] = {
        #[cfg(target_os = "windows")]
        {
            &[
                r"C:\Windows\Fonts\msyh.ttc",
                r"C:\Windows\Fonts\msyh.ttf",
                r"C:\Windows\Fonts\Deng.ttf",
                r"C:\Windows\Fonts\simhei.ttf",
            ]
        }
        #[cfg(target_os = "macos")]
        {
            // Prefer Hiragino Sans GB (TTC index 0 is Simplified Chinese) over PingFang.ttc /
            // STHeiti Medium.ttc (whose TTC index 0 is Traditional HK/TC in ab_glyph); fallback is
            // embedded Noto Sans SC.
            &[
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            ]
        }
        #[cfg(target_os = "ios")]
        {
            // iOS PingFang.ttc / STHeiti-Medium.ttc have Traditional HK/TC at TTC face index 0;
            // when embedded single-face Noto Sans SC is bundled, prefer it cleanly!
            #[cfg(has_embedded_cjk_font)]
            {
                &[]
            }
            #[cfg(not(has_embedded_cjk_font))]
            {
                &[
                    "/System/Library/Fonts/LanguageSupport/PingFang.ttc",
                    "/System/Library/Fonts/Core/PingFang.ttc",
                    "/System/Library/Fonts/CoreUI/PingFang.ttc",
                    "/System/Library/Fonts/Core/STHeiti-Medium.ttc",
                ]
            }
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
            // Prefer Simplified Chinese single-face sans or WenQuanYi over JP-first NotoSansCJK.ttc.
            &[
                "/usr/share/fonts/opentype/noto/NotoSansSC-Regular.otf",
                "/usr/share/fonts/noto-cjk/NotoSansSC-Regular.otf",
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
    if bytes.len() < MIN_CJK_FONT_BYTES {
        return None;
    }
    Font::try_from_bytes(bytes).ok()
}

/// Strictly match genuine Simplified Chinese sans-serif single-face fonts on Android while
/// rejecting Latin Small Caps (`CarroisGothicSC-Regular.ttf`), TTC collections, Kai, and Serif.
#[allow(dead_code)]
pub(crate) fn is_android_cjk_sans_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let is_single_font = lower.ends_with(".ttf") || lower.ends_with(".otf");
    if !is_single_font {
        return false;
    }
    let is_cjk_sans_family = lower.starts_with("notosanssc")
        || lower.starts_with("notosanscjksc")
        || lower.starts_with("sourcehansanssc")
        || lower.starts_with("misans")
        || lower.starts_with("harmonyos_sans_sc")
        || lower.starts_with("harmonyossanssc")
        || lower.starts_with("opposans")
        || lower.starts_with("vivosans")
        || lower.starts_with("droidsansfallback");
    let is_excluded = lower.contains("kai")
        || lower.contains("serif")
        || lower.contains("song")
        || lower.contains("mono")
        || lower.contains("emoji")
        || lower.contains("bold")
        || lower.contains("italic")
        || lower.contains("thin")
        || lower.contains("light")
        || lower.contains("black")
        || lower.contains("heavy");
    is_cjk_sans_family && !is_excluded
}

#[cfg(target_os = "android")]
fn scan_android_system_cjk_sans(dir: &Path) -> Option<(String, Font)> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut matches: Vec<(bool, String, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if is_android_cjk_sans_filename(name) {
            let lower = name.to_ascii_lowercase();
            let is_regular = lower.contains("regular");
            matches.push((!is_regular, lower, path));
        }
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (_, _, path) in matches {
        if let Some(font) = try_read_font(&path) {
            return Some((path.display().to_string(), font));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_font_filter_rejects_carrois_gothic_sc_and_accepts_real_cjk_sans() {
        // Real-device Pixel 10 regression test: "SC" in CarroisGothicSC means Small Caps!
        assert!(!is_android_cjk_sans_filename("CarroisGothicSC-Regular.ttf"));
        assert!(!is_android_cjk_sans_filename("NotoSansCJK-Regular.ttc"));
        assert!(!is_android_cjk_sans_filename("NotoSerifSC-Regular.otf"));
        assert!(!is_android_cjk_sans_filename("STKaiti.ttf"));
        assert!(!is_android_cjk_sans_filename("Roboto-Regular.ttf"));
        assert!(!is_android_cjk_sans_filename("MiSans-Bold.ttf"));

        assert!(is_android_cjk_sans_filename("NotoSansSC-Regular.otf"));
        assert!(is_android_cjk_sans_filename("MiSans-Regular.ttf"));
        assert!(is_android_cjk_sans_filename(
            "HarmonyOS_Sans_SC_Regular.ttf"
        ));
        assert!(is_android_cjk_sans_filename("OPPOSans-Regular.ttf"));
        assert!(is_android_cjk_sans_filename("vivoSansSC-Regular.ttf"));
        assert!(is_android_cjk_sans_filename("DroidSansFallback.ttf"));
    }
}
