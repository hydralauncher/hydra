//! A looping muted clip: a description's `<video autoplay muted loop
//! playsinline>` (Steam's animated images). A thread decodes the downloaded
//! file with FFmpeg, scales each frame to the size it is drawn (BGRA, what
//! GPUI's atlas takes), shows it at its timestamp and keeps the latest one
//! for the UI; at the end it starts over. It only advances while the UI
//! keeps saying the clip is on screen (Chromium pauses muted autoplay videos
//! that aren't visible): a clip not seen for 400ms waits (after asking the
//! UI for one more frame).

use ffmpeg_next as ff;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a clip plays on after the UI last said it was visible.
const SEEN_FOR: Duration = Duration::from_millis(400);
const TEMP_FILE_ATTEMPTS: usize = 8;

/// An AVIF image sequence: the `ftyp` box's major brand is `avis`, which is
/// when libavif (Chromium's AVIF decoder, `AVIF_DECODER_SOURCE_AUTO`) plays
/// the file's track instead of showing its primary item. FFmpeg's mov
/// demuxer reads that track, so `Clip` plays it like a video.
pub fn is_avif_sequence(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"avis"
}

struct Shared {
    stop: AtomicBool,
    started: Instant,
    /// Milliseconds after `started` the clip was last seen on screen + 1
    /// (0: never).
    seen: AtomicU64,
    frame: Mutex<Option<image::RgbaImage>>,
}

impl Shared {
    fn visible(&self) -> bool {
        let seen = self.seen.load(Ordering::Acquire);
        seen > 0 && self.started.elapsed() < Duration::from_millis(seen - 1) + SEEN_FOR
    }
}

/// A temp file holding `bytes` (FFmpeg opens paths), removed on drop.
pub(crate) struct TempFile(pub(crate) PathBuf);

impl TempFile {
    pub(crate) fn new(bytes: &[u8]) -> Option<TempFile> {
        use std::hash::{BuildHasher, Hasher, RandomState};
        use std::io::Write;
        for _ in 0..TEMP_FILE_ATTEMPTS {
            let random = RandomState::new().build_hasher().finish();
            let path = std::env::temp_dir()
                .join(format!("hydra-clip-{}-{random:016x}", std::process::id()));
            let Ok(mut file) = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            else {
                continue;
            };
            if file.write_all(bytes).is_err() {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return None;
            }
            return Some(TempFile(path));
        }
        None
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The first frame of a clip (RGBA): what an AVIF sequence shows before
/// it plays, since the image crate's AVIF decoder reads still images only.
pub fn first_frame(bytes: &[u8]) -> Option<image::RgbaImage> {
    let file = TempFile::new(bytes)?;
    first_frame_of_file(&file.0)
}

/// The first frame of a video file on disk (RGBA): a picked video's poster.
pub fn first_frame_of_file(path: &std::path::Path) -> Option<image::RgbaImage> {
    ff::init().ok()?;
    let mut input = ff::format::input(path).ok()?;
    let stream = input.streams().best(ff::media::Type::Video)?;
    let index = stream.index();
    let mut decoder = ff::codec::context::Context::from_parameters(stream.parameters())
        .ok()?
        .decoder()
        .video()
        .ok()?;
    let mut decoded = ff::frame::Video::empty();
    let mut got = false;
    for (s, packet) in input.packets() {
        if s.index() == index && decoder.send_packet(&packet).is_ok() {
            got = decoder.receive_frame(&mut decoded).is_ok();
            if got {
                break;
            }
        }
    }
    if !got {
        let _ = decoder.send_eof();
        decoder.receive_frame(&mut decoded).ok()?;
    }
    let (w, h) = (decoded.width().max(1), decoded.height().max(1));
    let mut scaler = ff::software::scaling::Context::get(
        decoded.format(),
        w,
        h,
        ff::format::Pixel::RGBA,
        w,
        h,
        ff::software::scaling::Flags::BILINEAR,
    )
    .ok()?;
    let mut rgba = ff::frame::Video::empty();
    scaler.run(&decoded, &mut rgba).ok()?;
    let (stride, row) = (rgba.stride(0), w as usize * 4);
    let data = rgba.data(0);
    let mut pixels = Vec::with_capacity(row * h as usize);
    for y in 0..h as usize {
        pixels.extend_from_slice(&data[y * stride..y * stride + row]);
    }
    image::RgbaImage::from_raw(w, h, pixels)
}

/// A playing clip; the thread stops (and removes its file) when it drops.
pub struct Clip {
    shared: Arc<Shared>,
}

impl Drop for Clip {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

impl Clip {
    /// Plays `bytes` (a WebM / MP4 file) at most `max_width` pixels wide.
    /// `wake` runs on the decode thread whenever a new frame is ready.
    pub fn start(bytes: Vec<u8>, max_width: u32, wake: impl Fn() + Send + 'static) -> Clip {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            started: Instant::now(),
            seen: AtomicU64::new(0),
            frame: Mutex::new(None),
        });
        let thread_shared = shared.clone();
        let _ = std::thread::Builder::new()
            .name("description-clip".into())
            .spawn(move || {
                if let Some(file) = TempFile::new(&bytes) {
                    drop(bytes);
                    if let Err(error) = run(&file.0, max_width.max(1), &thread_shared, &wake) {
                        log::warn!("description clip: {error}");
                    }
                }
            });
        Clip { shared }
    }

    /// The clip is on screen now (call it each frame it's drawn visible).
    pub fn seen(&self) {
        let ms = self.shared.started.elapsed().as_millis() as u64;
        self.shared.seen.store(ms + 1, Ordering::Release);
    }

    /// The newest frame since the last call (BGRA), if any.
    pub fn take_frame(&self) -> Option<image::RgbaImage> {
        self.shared.frame.lock().ok()?.take()
    }
}

/// Decodes and shows the clip, from the start again at the end, until it stops.
fn run(path: &PathBuf, max_width: u32, shared: &Shared, wake: &dyn Fn()) -> Result<(), String> {
    ff::init().map_err(|e| e.to_string())?;
    // where the current pass started (pts 0), moved on by pauses and loops
    let mut origin: Option<Instant> = None;
    loop {
        let mut input = ff::format::input(path).map_err(|e| e.to_string())?;
        let stream = input
            .streams()
            .best(ff::media::Type::Video)
            .ok_or("no video stream")?;
        let index = stream.index();
        let tb = stream.time_base();
        let tb = if tb.denominator() != 0 {
            tb.numerator() as f64 / tb.denominator() as f64
        } else {
            0.0
        };
        let rate = stream.avg_frame_rate();
        let frame_secs = if rate.numerator() > 0 && rate.denominator() > 0 {
            rate.denominator() as f64 / rate.numerator() as f64
        } else {
            1.0 / 30.0
        };
        let mut decoder = ff::codec::context::Context::from_parameters(stream.parameters())
            .map_err(|e| e.to_string())?
            .decoder()
            .video()
            .map_err(|e| e.to_string())?;
        let (w, h) = (decoder.width().max(1), decoder.height().max(1));
        let (ow, oh) = if w > max_width {
            (
                max_width,
                ((h as u64 * max_width as u64 / w as u64) as u32).max(1),
            )
        } else {
            (w, h)
        };
        let mut scaler = ff::software::scaling::Context::get(
            decoder.format(),
            w,
            h,
            ff::format::Pixel::BGRA,
            ow,
            oh,
            ff::software::scaling::Flags::BILINEAR,
        )
        .map_err(|e| e.to_string())?;
        let mut decoded = ff::frame::Video::empty();
        let mut bgra = ff::frame::Video::empty();
        let mut first_pts: Option<i64> = None;
        let mut count = 0u64;
        let mut last_secs = 0.0f64;
        // false once the clip stopped
        let mut show = |decoder: &mut ff::decoder::Video, origin: &mut Option<Instant>| -> bool {
            while decoder.receive_frame(&mut decoded).is_ok() {
                let secs = match decoded.timestamp().or(decoded.pts()) {
                    Some(pts) if tb > 0.0 => {
                        let first = *first_pts.get_or_insert(pts);
                        (pts - first).max(0) as f64 * tb
                    }
                    _ => count as f64 * frame_secs,
                };
                count += 1;
                last_secs = secs;
                // wait for its time, holding still while off screen; the
                // first frame shows right away, as a video's does without a
                // poster (the UI only says it's on screen once it draws one)
                loop {
                    if shared.stop.load(Ordering::Acquire) {
                        return false;
                    }
                    if origin.is_some() && !shared.visible() {
                        let paused = Instant::now();
                        // the UI only says so while it draws: ask for a
                        // frame once, so a clip still on screen whose last
                        // draw is older than SEEN_FOR (a slow first frame,
                        // an animated image's long frame) goes on
                        wake();
                        while !shared.visible() {
                            if shared.stop.load(Ordering::Acquire) {
                                return false;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        if let Some(o) = origin.as_mut() {
                            *o += paused.elapsed();
                        }
                        continue;
                    }
                    let start = *origin.get_or_insert_with(Instant::now);
                    let due = start + Duration::from_secs_f64(secs);
                    let now = Instant::now();
                    if due <= now {
                        break;
                    }
                    std::thread::sleep((due - now).min(Duration::from_millis(50)));
                }
                if scaler.run(&decoded, &mut bgra).is_err() {
                    continue;
                }
                let stride = bgra.stride(0);
                let row = ow as usize * 4;
                let data = bgra.data(0);
                let mut pixels = Vec::with_capacity(row * oh as usize);
                for y in 0..oh as usize {
                    pixels.extend_from_slice(&data[y * stride..y * stride + row]);
                }
                if let Some(image) = image::RgbaImage::from_raw(ow, oh, pixels)
                    && let Ok(mut slot) = shared.frame.lock()
                {
                    *slot = Some(image);
                    wake();
                }
            }
            true
        };
        for (s, packet) in input.packets() {
            if s.index() == index
                && decoder.send_packet(&packet).is_ok()
                && !show(&mut decoder, &mut origin)
            {
                return Ok(());
            }
            if shared.stop.load(Ordering::Acquire) {
                return Ok(());
            }
        }
        let _ = decoder.send_eof();
        if !show(&mut decoder, &mut origin) {
            return Ok(());
        }
        if count == 0 {
            return Err("no frames decoded".into());
        }
        // loop: the next pass starts one frame after this one's last frame
        if let Some(o) = origin.as_mut() {
            *o += Duration::from_secs_f64(last_secs + frame_secs);
        }
    }
}
