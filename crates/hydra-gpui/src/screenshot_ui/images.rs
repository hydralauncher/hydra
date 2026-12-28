//! The screenshot pictures: loaded on the loader's workers at the width they
//! are drawn, shown over the API's ThumbHash and faded in over 0.15s (at
//! once when they were already there, the `--instant` layer). Pictures no
//! view drew for a while leave the CPU cache and the GPU atlas.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{RenderImage, Window};
use hydra_media::images::{self as media, Source};
use image::imageops::FilterType;

/// The fade-in, in milliseconds.
pub const FADE_MS: f32 = 150.0;
/// A picture nobody drew for this long goes.
const IDLE: Duration = Duration::from_secs(20);

enum State {
    Loading,
    Ready(Arc<RenderImage>, (u32, u32)),
    Failed,
}

struct Slot {
    state: State,
    /// when it arrived, unless it was there before anyone drew it
    arrived: Option<Instant>,
    used: Instant,
    /// the device width it was decoded at
    width: u32,
}

/// A picture as a view draws it.
#[derive(Clone)]
pub struct Pic {
    pub image: Option<Arc<RenderImage>>,
    /// the layer's opacity (0..1)
    pub fade: f32,
    pub failed: bool,
    /// the decoded size (the viewer's aspect ratio)
    pub size: (u32, u32),
}

impl Pic {
    pub fn fading(&self) -> bool {
        self.image.is_some() && self.fade < 1.0
    }
}

#[derive(Default)]
pub struct Store {
    slots: HashMap<String, Slot>,
    hashes: HashMap<String, (Option<Arc<RenderImage>>, Instant)>,
    to_drop: Vec<Arc<RenderImage>>,
    last_sweep: Option<Instant>,
}

/// What `request` asks the hub to start.
pub struct Job {
    pub key: String,
    pub url: String,
    pub width: u32,
    /// a gaussian blur (sigma in decoded pixels) after the resize
    pub blur: Option<f32>,
}

impl Store {
    /// `url` at least `width` device pixels wide (aspect kept). Returns the
    /// picture and the job to start when it isn't there or on its way.
    pub fn get(
        &mut self,
        key: &str,
        url: &str,
        width: u32,
        blur: Option<f32>,
        now: Instant,
    ) -> (Pic, Option<Job>) {
        let key = key.to_string();
        let mut job = None;
        let slot = self.slots.entry(key.clone()).or_insert_with(|| {
            job = Some(Job {
                key: key.clone(),
                url: url.to_string(),
                width,
                blur,
            });
            Slot {
                state: State::Loading,
                arrived: None,
                used: now,
                width,
            }
        });
        slot.used = now;
        // drawn wider than it was decoded: decode it again (kept meanwhile)
        if job.is_none()
            && blur.is_none()
            && matches!(slot.state, State::Ready(..))
            && width > slot.width + slot.width / 4
        {
            slot.width = width;
            job = Some(Job {
                key,
                url: url.to_string(),
                width,
                blur,
            });
        }
        let pic = match &slot.state {
            State::Loading => Pic {
                image: None,
                fade: 0.0,
                failed: false,
                size: (0, 0),
            },
            State::Failed => Pic {
                image: None,
                fade: 0.0,
                failed: true,
                size: (0, 0),
            },
            State::Ready(image, size) => Pic {
                image: Some(image.clone()),
                fade: slot.arrived.map_or(1.0, |at| {
                    (now.duration_since(at).as_secs_f32() * 1000.0 / FADE_MS).min(1.0)
                }),
                failed: false,
                size: *size,
            },
        };
        (pic, job)
    }

    pub fn finish(&mut self, key: &str, result: Option<(Arc<RenderImage>, (u32, u32))>) {
        let Some(slot) = self.slots.get_mut(key) else {
            // forgotten meanwhile
            if let Some((image, _)) = result {
                self.to_drop.push(image);
            }
            return;
        };
        let was_ready = matches!(slot.state, State::Ready(..));
        match result {
            Some((image, size)) => {
                if let State::Ready(old, _) =
                    std::mem::replace(&mut slot.state, State::Ready(image, size))
                {
                    self.to_drop.push(old);
                }
                if !was_ready {
                    slot.arrived = Some(Instant::now());
                }
            }
            None if !was_ready => slot.state = State::Failed,
            None => {}
        }
    }

    /// The placeholder decoded from the API's ThumbHash (base64), cached.
    pub fn thumbhash(&mut self, hash: &str, now: Instant) -> Option<Arc<RenderImage>> {
        let entry = self
            .hashes
            .entry(hash.to_string())
            .or_insert_with(|| (crate::images::thumbhash_image(hash), now));
        entry.1 = now;
        entry.0.clone()
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.slots.values().any(|s| {
            s.arrived
                .is_some_and(|at| now.duration_since(at).as_secs_f32() * 1000.0 < FADE_MS)
        })
    }

    /// The pictures nobody drew lately leave the atlas. Call from render.
    pub fn sweep(&mut self, window: &mut Window, now: Instant) {
        if self
            .last_sweep
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(2))
            && self.to_drop.is_empty()
        {
            return;
        }
        self.last_sweep = Some(now);
        let idle: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, s)| {
                now.duration_since(s.used) > IDLE && !matches!(s.state, State::Loading)
            })
            .map(|(k, _)| k.clone())
            .collect();
        for key in idle {
            if let Some(slot) = self.slots.remove(&key)
                && let State::Ready(image, _) = slot.state
            {
                self.to_drop.push(image);
            }
        }
        let hashes: Vec<String> = self
            .hashes
            .iter()
            .filter(|(_, (_, used))| now.duration_since(*used) > IDLE)
            .map(|(k, _)| k.clone())
            .collect();
        for key in hashes {
            if let Some((Some(image), _)) = self.hashes.remove(&key) {
                self.to_drop.push(image);
            }
        }
        for image in self.to_drop.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}

/// Runs a job on the loader: the picture at most `width` device pixels wide.
pub fn load(
    job: Job,
    done: impl FnOnce(String, Option<(Arc<RenderImage>, (u32, u32))>, &mut gpui::App) + Send + 'static,
) {
    crate::app::loader().run(move |http| {
        let source: Source = match job.url.strip_prefix("local:") {
            Some(path) => std::path::PathBuf::from(path).into(),
            None if job.url.starts_with("http") => job.url.clone().into(),
            None => std::path::PathBuf::from(&job.url).into(),
        };
        let result = media::fetch(http, &source)
            .and_then(|bytes| media::open_bytes(&bytes))
            .map(|img| {
                let size = (img.width(), img.height());
                let img = if img.width() > job.width.max(1) {
                    hydra_anim::resize::resize(
                        &img,
                        job.width.max(1),
                        u32::MAX,
                        FilterType::CatmullRom,
                    )
                } else {
                    img
                };
                let rgba = match job.blur {
                    Some(sigma) => image::imageops::blur(&img.to_rgba8(), sigma.max(0.5)),
                    None => img.into_rgba8(),
                };
                (crate::images::render_image(rgba), size)
            });
        if result.is_none() {
            log::warn!(target: "renderer", "screenshot image failed to load: {}", job.key);
        }
        let key = job.key;
        crate::ui_thread::invoke(move |cx| done(key, result, cx));
    });
}
