//! The collections' pictures: the light of the room, the bands and cards cut
//! from hero art, the concealed games' blurred covers and the consoles. Each
//! is made once at the size it is drawn, off the UI thread.

use hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets;
use hydra_core::library::Presentation;

use super::super::art::{self, Art, Canvas, Made, Premul};
use super::super::cards;

/// The room's light: up to three covers side by side, blurred.
const LIGHT_SIZE: (u32, u32) = (96, 54);
/// The light of a collection without art: greys and where they are.
const GREY_LIGHT: [([u8; 3], f32); 3] = [
    ([0x5a, 0x5a, 0x64], 0.),
    ([0x26, 0x26, 0x2c], 0.6),
    ([0x3c, 0x3c, 0x46], 1.),
];
const GREY_ANGLE: f32 = 135.;
const LIGHT_COVERS: usize = 3;
const LIGHT_BLUR: f32 = 10.;
const LIGHT_SATURATION: f32 = 1.35;
/// A concealed game's cover, small and blurred.
const VEIL_SIZE: (u32, u32) = (80, 120);
const VEIL_BLUR: f32 = 7.;
/// A gaussian reaches about this many times its sigma.
const BLUR_REACH: f32 = 3.;
/// Hero art shows its upper part when it is cropped.
pub const HERO_CROP_Y: f32 = 0.3;

const BAND_KEY: &str = "bp-collection-band:";
/// Bands held once they are off screen: the neighbours of the focus.
const BANDS_KEPT: usize = 5;

/// What the light and a card's art are made from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    /// The first covers, each with its fallbacks.
    covers: Vec<Vec<String>>,
    /// The first hero art of its games.
    hero: Option<String>,
}

impl Sources {
    pub fn of<'a>(rows: impl Iterator<Item = &'a Presentation>) -> Self {
        let mut sources = Sources::default();
        for row in rows {
            if sources.covers.len() < LIGHT_COVERS {
                sources.covers.push(cards::vertical_sources(&row.game));
            }
            if sources.hero.is_none() {
                let wide = |key| row.game.str(key).is_some_and(|url| !url.is_empty());
                if wide("customHeroImageUrl") || wide("libraryHeroImageUrl") {
                    let assets = resolve_preferred_game_assets(Some(&*row.game.0), None);
                    sources.hero = Some(assets.hero_src);
                }
            }
            if sources.covers.len() == LIGHT_COVERS && sources.hero.is_some() {
                break;
            }
        }
        sources
    }

    /// Without the hero art (a concealed game's never shows).
    pub fn veiled(mut self) -> Self {
        self.hero = None;
        self
    }

    pub fn has_hero(&self) -> bool {
        self.hero.is_some()
    }
}

/// The picture blurred by `sigma`, without darker edges.
fn blurred(image: &image::RgbaImage, (w, h): (u32, u32), sigma: f32) -> Canvas {
    let pad = (sigma * BLUR_REACH).ceil();
    let (pw, ph) = (w as f32 + 2. * pad, h as f32 + 2. * pad);
    let mut canvas = Canvas::new(pw as usize, ph as usize);
    canvas.draw_scaled(
        image,
        [0., 0., image.width() as f32, image.height() as f32],
        [0., 0., pw, ph],
    );
    canvas.blur(sigma);
    canvas.crop(pad as usize, pad as usize, w as usize, h as usize)
}

/// The room's light, grey without games.
pub fn light(sources: &Sources) -> Art {
    let covers = sources.covers.clone();
    let key = covers
        .iter()
        .filter_map(|urls| urls.first().map(String::as_str))
        .collect::<Vec<_>>()
        .join("|");
    art::art(&format!("bp-collection-light:{key}"), move |http| {
        let (w, h) = LIGHT_SIZE;
        let pictures: Vec<_> = covers
            .iter()
            .filter_map(|urls| urls.iter().find_map(|url| art::open(http, url)))
            .collect();
        if pictures.is_empty() {
            let stops = GREY_LIGHT.map(|([r, g, b], place)| (Premul::rgba(r, g, b, 1.), place));
            let grey = art::linear_gradient_image(w, h, GREY_ANGLE, &stops, &[None, None]);
            return Some(Made::from(grey));
        }
        let share = w.div_ceil(pictures.len() as u32);
        let mut row = image::RgbaImage::new(w, h);
        for (i, picture) in pictures.iter().enumerate() {
            let part = art::cover_fill(picture, share, h);
            image::imageops::replace(&mut row, &part, i64::from(i as u32 * share), 0);
        }
        let mut canvas = blurred(&row, LIGHT_SIZE, LIGHT_BLUR);
        canvas.saturate(LIGHT_SATURATION);
        Some(Made {
            color: hydra_core::dominant_color::dominant_color(&pictures[0]),
            image: canvas.to_image(),
        })
    })
}

/// A concealed game's cover: only ever blurred.
pub fn veil(row: &Presentation) -> Art {
    let urls = cards::vertical_sources(&row.game);
    let key = urls.first().cloned().unwrap_or_default();
    art::art(&format!("bp-collection-veil:{key}"), move |http| {
        let picture = urls.iter().find_map(|url| art::open(http, url))?;
        let small = art::cover_fill(&picture, VEIL_SIZE.0, VEIL_SIZE.1);
        Some(Made::from(blurred(&small, VEIL_SIZE, VEIL_BLUR).to_image()))
    })
}

/// Hero art covering `w` x `h`, its upper part kept.
fn hero_crop(picture: &image::DynamicImage, w: u32, h: u32) -> image::RgbaImage {
    let (iw, ih) = (picture.width() as f32, picture.height() as f32);
    let scale = (w as f32 / iw).max(h as f32 / ih);
    let (cw, ch) = ((w as f32 / scale).min(iw), (h as f32 / scale).min(ih));
    let part = picture.crop_imm(
        ((iw - cw) / 2.) as u32,
        ((ih - ch) * HERO_CROP_Y) as u32,
        cw.round().max(1.) as u32,
        ch.round().max(1.) as u32,
    );
    art::cover_fill(&part, w, h)
}

fn band_key(url: &str, (w, h): (u32, u32)) -> String {
    format!("{BAND_KEY}{w}x{h}:{url}")
}

/// The window's band if it was made before.
pub fn band_ready(sources: &Sources, size: (u32, u32)) -> Option<Art> {
    art::peek(&band_key(sources.hero.as_ref()?, size))
}

/// Hero art at the size of the window's band.
pub fn band(sources: &Sources, (w, h): (u32, u32)) -> Option<Art> {
    let url = sources.hero.as_ref()?;
    Some(art::picture(&band_key(url, (w, h)), url, move |picture| {
        Made::from(hero_crop(&picture, w, h))
    }))
}

/// Hero art at the size of a card.
pub fn card(sources: &Sources, (w, h): (u32, u32)) -> Option<Art> {
    let url = sources.hero.as_ref()?;
    Some(art::picture(
        &format!("bp-collection-card:{w}x{h}:{url}"),
        url,
        move |picture| Made::from(hero_crop(&picture, w, h)),
    ))
}

/// Lets go of the bands far from the focus.
pub fn release_bands() {
    art::trim(BAND_KEY, BANDS_KEPT);
}

/// The picture file of a console, for the ones that have one.
pub fn console_picture(platform: &str) -> Option<&'static str> {
    match crate::data::classics_badge("launchbox", Some(platform)).0? {
        "PS" => Some("ps1"),
        "PS2" => Some("ps2"),
        "PS3" => Some("ps3"),
        "PS4" => Some("ps4"),
        "PSP" => Some("psp"),
        "GC" => Some("gamecube"),
        "Wii" => Some("wii"),
        _ => None,
    }
}

/// A console's picture inside `w` x `h`.
pub fn console(name: &'static str, (w, h): (u32, u32)) -> Art {
    art::art(&format!("bp-console:{name}:{w}x{h}"), move |_| {
        let bytes = crate::assets::bytes(&format!("images/emulation/{name}.png"))?;
        let picture = image::load_from_memory(bytes).ok()?;
        Some(Made::from(art::contain_fit(&picture, w, h)))
    })
}
