//! The classics bookmark's tv-effect.mp4 (each band plays the clip with an
//! overlay blend at 0.3). GPUI has no blend modes and can't turn raster
//! images, so the clip is decoded once per visit (only the rows a band
//! shows, at the band's device size) and a worker composites every frame
//! into one image of the bookmark's corner: only the pixels under the five
//! turned bands, with their colour, the inset highlight and the overlay. It
//! pauses while the hero is scrolled away or the window is inactive, and
//! composites a frame only once the last one was taken.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{RenderImage, WeakEntity};
use hydra_media::strips::{self, StripSpec};
use image::RgbaImage;

use super::GamePage;
use super::classics_hero::{BAND_HEIGHT, BANDS};
use crate::shared_frame::{SharedFrame, show_or_draw};

const CLIP: &[u8] = include_bytes!("../../../../assets/emulation/tv-effect.mp4");

/// The image covers the hero's top-right corner: `BOX_W` left of the right
/// edge, `BOX_H` down (every band's turned extent, clipped by the hero).
pub const BOX_W: f32 = 268.0;
pub const BOX_H: f32 = 292.0;

/// The running clip of one game page; the worker stops when it drops.
pub struct BookmarkVideo {
    stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    /// the worker may composite the next frame (the last one was taken)
    ready: Arc<AtomicBool>,
    pub current: Option<Arc<RenderImage>>,
    frame: SharedFrame,
}

impl Drop for BookmarkVideo {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl BookmarkVideo {
    /// Whether the clip should advance (the hero on screen, the window active).
    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Release);
    }

    /// A composited frame arrived: it replaces the shown one. False when the
    /// page has to draw to show it.
    pub fn take_frame(&mut self, image: RgbaImage, window: &mut gpui::Window) -> bool {
        self.frame.set(image);
        self.current = self.frame.image();
        let shown = self.frame.show(window);
        if shown {
            self.ready.store(true, Ordering::Release);
        }
        shown
    }

    /// The page drew: the worker may composite the next frame (a hidden
    /// window draws nothing, so the clip waits).
    pub fn drop_retired(&mut self, _window: &mut gpui::Window) {
        self.ready.store(true, Ordering::Release);
    }

    /// Leaving the page: stop and free every frame.
    pub fn release(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.current = None;
        self.frame.clear();
    }
}

fn clip_path() -> Option<PathBuf> {
    // Next to the image cache, not in it (its trimming would delete the clip).
    let path = hydra_media::images::cache_dir()?
        .parent()?
        .join("tv-effect.mp4");
    let current = std::fs::metadata(&path).is_ok_and(|m| m.len() == CLIP.len() as u64);
    if !current {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, CLIP).ok()?;
    }
    Some(path)
}

/// Standard normal CDF (Abramowitz–Stegun erf), for the 1px blurred inset highlight.
fn phi(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.3275911 * (x.abs() / std::f32::consts::SQRT_2));
    let y = 1.0
        - (((((1.061_405_4 * t - 1.453_152_1) * t) + 1.421_413_8) * t - 0.284_496_74) * t
            + 0.254_829_6)
            * t
            * (-(x * x) / 2.0).exp();
    if x >= 0.0 {
        0.5 * (1.0 + y)
    } else {
        0.5 * (1.0 - y)
    }
}

/// The strip each band samples: 0 for the 382px bands, 1 for the 500px one.
fn strip_of(width: f32) -> usize {
    if width > 400.0 { 1 } else { 0 }
}

/// One frame: every band's pixels, `color` + `inset 0 -1px 1px
/// rgba(255,255,255,0.25)` with the video blended in with `overlay` at 0.3,
/// its edges anti-aliased.
fn composite(frames: [&[u8]; 2], sizes: [(u32, u32); 2], scale: f32) -> RgbaImage {
    let (w, h) = ((BOX_W * scale).ceil() as u32, (BOX_H * scale).ceil() as u32);
    let mut out = RgbaImage::new(w, h);
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let reach = (BAND_HEIGHT / 2.0 + 1.0) / c;
    for band in BANDS.iter() {
        let strip = strip_of(band.width);
        let (sw, sh) = sizes[strip];
        let video = frames[strip];
        // the band's centre in the image (x from the box's left edge)
        let (cx, cy) = (BOX_W - band.dx, band.cy);
        let half = band.width / 2.0;
        let rgb = [
            ((band.color >> 16) & 0xff) as f32 / 255.0,
            ((band.color >> 8) & 0xff) as f32 / 255.0,
            (band.color & 0xff) as f32 / 255.0,
        ];
        for py in 0..h {
            let y = (py as f32 + 0.5) / scale;
            // the band's span on this row: |ly| <= H/2 + 1
            let x0 = ((cx + (y - cy) - reach) * scale).floor().max(0.0) as u32;
            let x1 = (((cx + (y - cy) + reach) * scale).ceil() as u32).min(w);
            for px in x0..x1 {
                let x = (px as f32 + 0.5) / scale;
                let (dx, dy) = (x - cx, y - cy);
                // undo rotate(45deg)
                let u = dx * c + dy * s + half;
                let v = -dx * s + dy * c + BAND_HEIGHT / 2.0;
                let edge = u.min(band.width - u).min(v).min(BAND_HEIGHT - v);
                let coverage = (edge * scale + 0.5).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                // the inset highlight along the band's bottom
                let d = BAND_HEIGHT - v;
                let highlight = 0.25 * phi((1.0 - d) / 0.5);
                let vx = ((u * scale) as u32).min(sw.saturating_sub(1));
                let vy = ((v * scale) as u32).min(sh.saturating_sub(1));
                let i = ((vy * sw + vx) * 3) as usize;
                let mix = |k: usize| {
                    let b = rgb[k] * (1.0 - highlight) + highlight;
                    let sv = video.get(i + k).copied().unwrap_or(0) as f32 / 255.0;
                    let overlay = if b <= 0.5 {
                        2.0 * b * sv
                    } else {
                        1.0 - 2.0 * (1.0 - b) * (1.0 - sv)
                    };
                    ((b * 0.7 + overlay * 0.3) * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                let p = out.get_pixel_mut(px, py);
                let alpha = (coverage * 255.0).round() as u8;
                // bands don't overlap; keep the more covering one at a seam
                if alpha > p.0[3] {
                    *p = image::Rgba([mix(0), mix(1), mix(2), alpha]);
                }
            }
        }
    }
    out
}

/// The worker's clock: which frame is next and when it is due.
struct Player {
    scale: f32,
    sizes: [(u32, u32); 2],
    interval: Duration,
    next: Instant,
    frame: usize,
    stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    page: WeakEntity<GamePage>,
}

impl Player {
    /// Composite the next frame when it is due (on screen, the last one
    /// taken). `complete`: every frame is decoded, so the clip loops; until
    /// then a frame the decoder hasn't reached waits for it. False once the
    /// page let go of the clip.
    fn tick(&mut self, frames: &[[Vec<u8>; 2]], complete: bool) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        let now = Instant::now();
        if now < self.next {
            return true;
        }
        if !self.visible.load(Ordering::Acquire) {
            self.next = now + Duration::from_millis(100);
            return true;
        }
        if self.frame >= frames.len() {
            if !complete {
                return true;
            }
            self.frame = 0;
        }
        self.next += self.interval;
        if self.next < now {
            self.next = now;
        }
        // the last frame isn't on screen yet
        if !self.ready.swap(false, Ordering::AcqRel) {
            return true;
        }
        let [a, b] = &frames[self.frame];
        let mut image = composite([a, b], self.sizes, self.scale);
        self.frame += 1;
        hydra_anim::to_bgra(&mut image);
        let page = self.page.clone();
        crate::ui_thread::invoke(move |cx| {
            show_or_draw(
                crate::shell::main_window(cx),
                &page,
                |page, window| page.on_bookmark_frame(image, window),
                cx,
            );
        });
        true
    }
}

/// Decode the clip and composite its frames for this page, at `scale`. The
/// clip plays as it decodes, so the bands have it while they slide in (the
/// whole clip decodes far faster than it plays), then it loops.
pub fn start(scale: f32, page: WeakEntity<GamePage>) -> BookmarkVideo {
    let stop = Arc::new(AtomicBool::new(false));
    let visible = Arc::new(AtomicBool::new(true));
    let ready = Arc::new(AtomicBool::new(true));
    let mut player = Player {
        scale,
        sizes: [(0, 0); 2],
        interval: Duration::from_millis(33),
        next: Instant::now(),
        frame: 0,
        stop: stop.clone(),
        visible: visible.clone(),
        ready: ready.clone(),
        page,
    };
    std::thread::Builder::new()
        .name("classics-bookmark".into())
        .spawn(move || {
            let Some(path) = clip_path() else { return };
            let specs = |w: u32, h: u32| {
                vec![
                    StripSpec::cover(w, h, 382.0, BAND_HEIGHT, scale),
                    StripSpec::cover(w, h, 500.0, BAND_HEIGHT, scale),
                ]
            };
            let sizes = std::cell::Cell::new([(0u32, 0u32); 2]);
            let mut frames: Vec<[Vec<u8>; 2]> = Vec::new();
            let decoded = strips::decode_each(
                &path,
                |w, h| {
                    let list = specs(w, h);
                    sizes.set([
                        (list[0].width, list[0].height),
                        (list[1].width, list[1].height),
                    ]);
                    list
                },
                |fps, strips| {
                    let Ok([a, b]) = <[Vec<u8>; 2]>::try_from(strips) else {
                        return false;
                    };
                    if frames.is_empty() {
                        player.sizes = sizes.get();
                        player.interval = Duration::from_secs_f64(1.0 / fps.clamp(1.0, 60.0));
                    }
                    frames.push([a, b]);
                    player.tick(&frames, false)
                },
            );
            match decoded {
                Ok(count) if count > 0 && !frames.is_empty() => eprintln!(
                    "classics bookmark: {count} frames, strips {:?}",
                    player.sizes
                ),
                Ok(_) => return,
                Err(error) => {
                    log::error!("classics bookmark: {error}");
                    return;
                }
            }
            loop {
                let now = Instant::now();
                if player.next > now {
                    std::thread::sleep(player.next - now);
                }
                if !player.tick(&frames, true) {
                    break;
                }
            }
        })
        .ok();
    BookmarkVideo {
        stop,
        visible,
        ready,
        current: None,
        frame: SharedFrame::default(),
    }
}
