use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gpui::{App, RenderImage};
use hydra_media::images::{self as media, Source};
use image::imageops::FilterType;

use crate::app;

use super::super::model::{Notice, Picture, Pictures};

const PICTURE_SIDE: u32 = 192;
const FAN_SIDE: u32 = 160;
const THUMB_SIDE: u32 = 192;
const ART_SIDE: u32 = 288;
const SMALL_SIDE: u32 = 96;
const MAX_ASPECT: u32 = 6;

#[derive(Clone, Copy)]
pub enum Slot {
    Picture,
    Fan(usize),
    Thumb,
    Art,
    Other(usize),
    Rival(usize),
}

#[derive(Default)]
pub struct Loading {
    picture: Option<Arc<RenderImage>>,
    fan: Vec<Option<Arc<RenderImage>>>,
    thumb: Option<Arc<RenderImage>>,
    art: Option<Arc<RenderImage>>,
    others: Vec<Option<Arc<RenderImage>>>,
    rivals: Vec<Option<Arc<RenderImage>>>,
    pub pending: usize,
}

impl Loading {
    pub fn set(&mut self, slot: Slot, image: Option<Arc<RenderImage>>) {
        self.pending = self.pending.saturating_sub(1);
        let target = match slot {
            Slot::Picture => Some(&mut self.picture),
            Slot::Thumb => Some(&mut self.thumb),
            Slot::Art => Some(&mut self.art),
            Slot::Fan(i) => self.fan.get_mut(i),
            Slot::Other(i) => self.others.get_mut(i),
            Slot::Rival(i) => self.rivals.get_mut(i),
        };
        if let Some(target) = target {
            *target = image;
        }
    }

    pub fn finish(&self) -> Pictures {
        Pictures {
            picture: self.picture.clone(),
            fan: self.fan.iter().flatten().cloned().collect(),
            thumb: self.thumb.clone(),
            art: self.art.clone(),
            others: self.others.iter().flatten().cloned().collect(),
            rivals: self.rivals.clone(),
        }
    }
}

pub fn drop_all(pictures: Pictures, cx: &mut App) {
    let images = pictures
        .picture
        .into_iter()
        .chain(pictures.fan)
        .chain(pictures.thumb)
        .chain(pictures.art)
        .chain(pictures.others)
        .chain(pictures.rivals.into_iter().flatten());
    for image in images {
        cx.drop_image(image, None);
    }
}

pub fn load(
    notice: &Notice,
    deliver: impl Fn(Slot, Option<Arc<RenderImage>>, &mut App) + Send + Sync + 'static,
) -> Loading {
    let mut jobs: Vec<(Slot, Picture, u32)> = Vec::new();
    let single = [
        (Slot::Picture, &notice.picture, PICTURE_SIDE),
        (Slot::Thumb, &notice.thumb, THUMB_SIDE),
        (Slot::Art, &notice.art, ART_SIDE),
    ];
    for (slot, picture, side) in single {
        if let Some(picture) = picture {
            jobs.push((slot, picture.clone(), side));
        }
    }
    for (i, picture) in notice.fan.iter().enumerate() {
        jobs.push((Slot::Fan(i), picture.clone(), FAN_SIDE));
    }
    for (i, picture) in notice.others.iter().enumerate() {
        jobs.push((Slot::Other(i), picture.clone(), SMALL_SIDE));
    }
    for (i, rival) in notice.rivals.iter().enumerate() {
        if let Some(picture) = &rival.picture {
            jobs.push((Slot::Rival(i), picture.clone(), SMALL_SIDE));
        }
    }
    let loading = Loading {
        fan: vec![None; notice.fan.len()],
        others: vec![None; notice.others.len()],
        rivals: vec![None; notice.rivals.len()],
        pending: jobs.len(),
        ..Default::default()
    };
    let deliver = Arc::new(deliver);
    let sheet: Arc<OnceLock<Option<image::RgbaImage>>> = Arc::default();
    for (slot, picture, side) in jobs {
        let deliver = deliver.clone();
        let tiles = sheet.clone();
        app::loader().run(move |http| {
            let fetched = |source| media::fetch(http, &source).and_then(|b| decode(&b, side));
            let image = match picture {
                Picture::File(path) => fetched(Source::Path(path)),
                Picture::Url(url) => fetched(match url.strip_prefix("local:") {
                    Some(path) => Source::Path(PathBuf::from(path)),
                    None => Source::Url(url),
                }),
                Picture::Embedded(bytes) => decode(bytes, side),
                Picture::Tile { sheet, cell, index } => tiles
                    .get_or_init(|| Some(media::open_bytes(sheet)?.into_rgba8()))
                    .as_ref()
                    .and_then(|sheet| tile(sheet, cell, index)),
            };
            crate::ui_thread::invoke(move |cx| deliver(slot, image, cx));
        });
    }
    loading
}

fn tile(sheet: &image::RgbaImage, cell: u32, index: u32) -> Option<Arc<RenderImage>> {
    let columns = sheet.width() / cell;
    let (x, y) = (index % columns.max(1) * cell, index / columns.max(1) * cell);
    let fits = x + cell <= sheet.width() && y + cell <= sheet.height();
    fits.then(|| {
        let tile = image::imageops::crop_imm(sheet, x, y, cell, cell).to_image();
        crate::images::render_image(tile)
    })
}

fn decode(bytes: &[u8], side: u32) -> Option<Arc<RenderImage>> {
    if String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).contains("<svg") {
        return crate::images::rasterize_svg(bytes, side).map(crate::images::render_image);
    }
    let image = media::open_bytes(bytes)?;
    let (width, height) = (image.width().max(1), image.height().max(1));
    let shorter = width.min(height);
    let longer = width.max(height);
    let ratio = (side as f32 / shorter as f32)
        .min((side * MAX_ASPECT) as f32 / longer as f32)
        .min(1.0);
    let rgba = if ratio < 1.0 {
        let fit = |v: u32| ((v as f32 * ratio).round() as u32).max(1);
        hydra_anim::resize::resize_exact(&image, fit(width), fit(height), FilterType::CatmullRom)
            .into_rgba8()
    } else {
        image.into_rgba8()
    };
    Some(crate::images::render_image(rgba))
}
