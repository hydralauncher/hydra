//! Icons, images and fonts embedded in the binary: the octicons and Noto
//! Sans faces the app draws with (assets/).

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

// Every file under assets/icons and assets/images, from build.rs.
include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

static INLINE: &[(&str, &str)] = &[
    (
        "caption-minimize",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10"><path d="M0 5.5H10" stroke="#fff" stroke-width="1" fill="none"/></svg>"##,
    ),
    (
        "caption-maximize",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10"><path d="M0.5 0.5H9.5V9.5H0.5Z" stroke="#fff" stroke-width="1" fill="none"/></svg>"##,
    ),
    (
        "caption-restore",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10"><path d="M2.5 0.5H9.5V7.5M0.5 2.5H7.5V9.5H0.5Z" stroke="#fff" stroke-width="1" fill="none"/></svg>"##,
    ),
    (
        "caption-close",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10"><path d="M0 0L10 10M10 0L0 10" stroke="#fff" stroke-width="1" fill="none"/></svg>"##,
    ),
    (
        // the top border of a 22px, 2px ring (local-screenshot-tile__spinner's
        // border-top-color)
        "ring-arc-22",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="22" height="22" viewBox="0 0 22 22"><path d="M3.93 3.93A10 10 0 0 1 18.07 3.93" stroke="#fff" stroke-width="2" fill="none"/></svg>"##,
    ),
    (
        "download-idle",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M1.75 9.75V12.25C1.75 12.802 2.198 13.25 2.75 13.25H13.25C13.802 13.25 14.25 12.802 14.25 12.25V9.75"/><path d="M8 2V9.5M4.75 6.25L8 9.5L11.25 6.25"/></svg>"##,
    ),
];

pub static FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Medium.ttf"),
    include_bytes!("../assets/fonts/NotoSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
    // Big Picture (`@fontsource/space-grotesk` 300 to 700: static
    // instances of Space Grotesk 2.000, the same outlines and metrics)
    include_bytes!("../assets/fonts/SpaceGrotesk-Light.ttf"),
    include_bytes!("../assets/fonts/SpaceGrotesk-Regular.ttf"),
    include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf"),
    include_bytes!("../assets/fonts/SpaceGrotesk-SemiBold.ttf"),
    include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf"),
];

macro_rules! emulators {
    ($($name:literal),* $(,)?) => {
        &[$(include_bytes!(concat!("../assets/images/emulators/", $name, ".png"))),*]
    };
}

/// 1 duckstation, 2 pcsx2, 3 rpcs3, 4 ppsspp, 5 dolphin, 6 retroarch,
/// 7 shadps4 (index - 1).
pub static EMULATORS: &[&[u8]] = emulators![
    "duckstation",
    "pcsx2",
    "rpcs3",
    "ppsspp",
    "dolphin",
    "retroarch",
    "shadps4"
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = EMBEDDED.iter().find(|(n, _)| *n == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        let name = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
            .unwrap_or(path);
        if let Some((_, svg)) = INLINE.iter().find(|(n, _)| *n == name) {
            return Ok(Some(Cow::Borrowed(svg.as_bytes())));
        }
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(EMBEDDED
            .iter()
            .map(|(n, _)| SharedString::from(*n))
            .chain(
                INLINE
                    .iter()
                    .map(|(n, _)| SharedString::from(format!("icons/{n}.svg"))),
            )
            .collect())
    }
}

/// The path GPUI's `svg()` element asks the asset source for.
pub fn icon(name: &str) -> SharedString {
    SharedString::from(format!("icons/{name}.svg"))
}

pub fn octicon(name: &str) -> Option<&'static str> {
    static NAMES: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> =
        std::sync::OnceLock::new();
    NAMES
        .get_or_init(|| {
            EMBEDDED
                .iter()
                .filter_map(|(path, _)| {
                    let name = path.strip_prefix("icons/octicons/")?.strip_suffix(".svg")?;
                    let full = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
                    Some((name, full))
                })
                .collect()
        })
        .get(name)
        .copied()
}

/// Raw bytes of an embedded asset (`images/flags/br.svg`).
pub fn bytes(path: &str) -> Option<&'static [u8]> {
    EMBEDDED.iter().find(|(n, _)| *n == path).map(|(_, b)| *b)
}
