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

use crate::video::Picture;

/// How long a clip plays on after the UI last said it was visible.
const SEEN_FOR: Duration = Duration::from_millis(400);
const CLOSE_AFTER: Duration = Duration::from_secs(10);
const SEEK_MARGIN_SECS: f64 = 1.0;
const MICROS_PER_SECOND: f64 = 1e6;
const LOOK_EVERY: Duration = Duration::from_millis(50);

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
    frame: Mutex<Option<Picture>>,
    spare: Mutex<Option<Vec<u8>>>,
}

impl Shared {
    fn visible(&self) -> bool {
        let seen = self.seen.load(Ordering::Acquire);
        seen > 0 && self.started.elapsed() < Duration::from_millis(seen - 1) + SEEN_FOR
    }

    fn keep_spare(&self, frame: image::RgbaImage) {
        if let Ok(mut spare) = self.spare.lock() {
            *spare = Some(frame.into_raw());
        }
    }

    fn take_spare(&self) -> Option<Vec<u8>> {
        self.spare.lock().ok()?.take()
    }
}

/// A temp file holding `bytes` (FFmpeg opens paths), removed on drop.
struct TempFile(PathBuf);

impl TempFile {
    fn new(bytes: &[u8]) -> Option<TempFile> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "hydra-clip-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, bytes).ok()?;
        Some(TempFile(path))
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
    pub fn start(
        bytes: Vec<u8>,
        max_width: u32,
        on_gpu: bool,
        wake: impl Fn() + Send + 'static,
    ) -> Clip {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            started: Instant::now(),
            seen: AtomicU64::new(0),
            frame: Mutex::new(None),
            spare: Mutex::new(None),
        });
        let thread_shared = shared.clone();
        let _ = std::thread::Builder::new()
            .name("description-clip".into())
            .spawn(move || {
                if let Some(file) = TempFile::new(&bytes) {
                    drop(bytes);
                    let gpu = Gpu::new(on_gpu);
                    if let Err(error) = run(&file.0, max_width.max(1), gpu, &thread_shared, &wake) {
                        log::warn!("description clip: {error}");
                    }
                }
            });
        Clip { shared }
    }

    /// The clip is on screen now (call it each frame it's shown visible).
    pub fn seen(&self) {
        let ms = self.shared.started.elapsed().as_millis() as u64;
        self.shared.seen.store(ms + 1, Ordering::Release);
    }

    /// The newest frame since the last call (pixels are BGRA), if any.
    pub fn take_frame(&self) -> Option<Picture> {
        self.shared.frame.lock().ok()?.take()
    }

    pub fn reuse(&self, frame: image::RgbaImage) {
        self.shared.keep_spare(frame);
    }
}

const LUMA_STEP: i64 = 65536 * 255 / 219;
const LUMA_FRACTION: i32 = (LUMA_STEP - 65536) as i32;
const LUMA_BASE: i32 = (326 * LUMA_STEP - (400 << 16) + 0x8000) as i32;
const V_TO_RED: i32 = chroma_step(104597);
const U_TO_GREEN: i32 = chroma_step(-25675);
const V_TO_GREEN: i32 = chroma_step(-53279);
const U_TO_BLUE: i32 = chroma_step(132201);

const fn chroma_step(coefficient: i64) -> i32 {
    (((coefficient << 16) + 0x8000) / LUMA_STEP) as i32
}

#[inline(always)]
fn chroma<const STEP: i32>(value: u8) -> i16 {
    let whole = (STEP + 0x8000) >> 16;
    let fraction = STEP - (whole << 16);
    let value = value as i16;
    ((value as i32 * fraction) >> 16) as i16 + value * whole as i16 - (STEP >> 9) as i16
}

#[inline(always)]
fn level(luma: u8, chroma: i16) -> u32 {
    let index = luma as i16 + chroma;
    (((index as i32 * LUMA_FRACTION + LUMA_BASE) >> 16) as i16 + index).clamp(0, 255) as u32
}

#[cfg(target_arch = "x86_64")]
fn yuv422_block_to_bgra(luma: &[u8; 16], us: &[u8; 8], vs: &[u8; 8], out: &mut [u8; 64]) {
    use std::arch::x86_64::{
        __m128i, _mm_add_epi16, _mm_cmpgt_epi16, _mm_loadl_epi64, _mm_loadu_si128, _mm_mulhi_epi16,
        _mm_mullo_epi16, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_setzero_si128,
        _mm_storeu_si128, _mm_sub_epi16, _mm_unpackhi_epi8, _mm_unpackhi_epi16, _mm_unpacklo_epi8,
        _mm_unpacklo_epi16, _mm_xor_si128,
    };

    const CARRIES_FROM: i32 = 0x1_0000 - (LUMA_BASE & 0xffff);

    #[inline(always)]
    unsafe fn offsets<const STEP: i32>(values: __m128i) -> __m128i {
        unsafe {
            let whole = (STEP + 0x8000) >> 16;
            let fraction = STEP - (whole << 16);
            let high = _mm_mulhi_epi16(values, _mm_set1_epi16(fraction as i16));
            let low = _mm_mullo_epi16(values, _mm_set1_epi16(whole as i16));
            let middle = _mm_set1_epi16((STEP >> 9) as i16);
            _mm_sub_epi16(_mm_add_epi16(high, low), middle)
        }
    }

    #[inline(always)]
    unsafe fn half(luma: __m128i, offsets: __m128i) -> __m128i {
        unsafe {
            let index = _mm_add_epi16(luma, offsets);
            let fraction = _mm_set1_epi16(LUMA_FRACTION as i16);
            let flip = _mm_set1_epi16(i16::MIN);
            let low = _mm_xor_si128(_mm_mullo_epi16(index, fraction), flip);
            let below = _mm_set1_epi16((CARRIES_FROM - 1 - 0x8000) as i16);
            let carry = _mm_cmpgt_epi16(low, below);
            let base = _mm_set1_epi16((LUMA_BASE >> 16) as i16);
            let high = _mm_add_epi16(_mm_mulhi_epi16(index, fraction), base);
            _mm_add_epi16(_mm_sub_epi16(high, carry), index)
        }
    }

    #[inline(always)]
    unsafe fn levels(luma: [__m128i; 2], offsets: __m128i) -> __m128i {
        unsafe {
            _mm_packus_epi16(
                half(luma[0], _mm_unpacklo_epi16(offsets, offsets)),
                half(luma[1], _mm_unpackhi_epi16(offsets, offsets)),
            )
        }
    }

    unsafe {
        let zero = _mm_setzero_si128();
        let us = _mm_unpacklo_epi8(_mm_loadl_epi64(us.as_ptr().cast()), zero);
        let vs = _mm_unpacklo_epi8(_mm_loadl_epi64(vs.as_ptr().cast()), zero);
        let luma = _mm_loadu_si128(luma.as_ptr().cast());
        let luma = [_mm_unpacklo_epi8(luma, zero), _mm_unpackhi_epi8(luma, zero)];
        let green = _mm_add_epi16(offsets::<U_TO_GREEN>(us), offsets::<V_TO_GREEN>(vs));
        let blue = levels(luma, offsets::<U_TO_BLUE>(us));
        let green = levels(luma, green);
        let red = levels(luma, offsets::<V_TO_RED>(vs));
        let alpha = _mm_set1_epi8(-1);
        let (bg_low, bg_high) = (
            _mm_unpacklo_epi8(blue, green),
            _mm_unpackhi_epi8(blue, green),
        );
        let (ra_low, ra_high) = (_mm_unpacklo_epi8(red, alpha), _mm_unpackhi_epi8(red, alpha));
        let pixels = [
            _mm_unpacklo_epi16(bg_low, ra_low),
            _mm_unpackhi_epi16(bg_low, ra_low),
            _mm_unpacklo_epi16(bg_high, ra_high),
            _mm_unpackhi_epi16(bg_high, ra_high),
        ];
        for (out, pixels) in out.chunks_exact_mut(16).zip(pixels) {
            _mm_storeu_si128(out.as_mut_ptr().cast(), pixels);
        }
    }
}

fn yuv422_row_to_bgra(luma: &[u8], us: &[u8], vs: &[u8], out: &mut [u8]) {
    #[cfg(target_arch = "x86_64")]
    let (luma, us, vs, out) = {
        let (lumas, luma) = luma.as_chunks::<16>();
        let (u_blocks, us) = us.as_chunks::<8>();
        let (v_blocks, vs) = vs.as_chunks::<8>();
        let (outs, out) = out.as_chunks_mut::<64>();
        for (((out, luma), us), vs) in outs.iter_mut().zip(lumas).zip(u_blocks).zip(v_blocks) {
            yuv422_block_to_bgra(luma, us, vs, out);
        }
        (luma, us, vs, out)
    };
    yuv422_pairs_to_bgra(luma, us, vs, out);
}

fn yuv422_pairs_to_bgra(luma: &[u8], us: &[u8], vs: &[u8], out: &mut [u8]) {
    let pairs = out.chunks_exact_mut(8).zip(luma.chunks_exact(2));
    for (((out, luma), &u), &v) in pairs.zip(us).zip(vs) {
        let red = chroma::<V_TO_RED>(v);
        let green = chroma::<U_TO_GREEN>(u) + chroma::<V_TO_GREEN>(v);
        let blue = chroma::<U_TO_BLUE>(u);
        let pixel = |y: u8| {
            (level(y, blue) | level(y, green) << 8 | level(y, red) << 16 | 0xff << 24).to_le_bytes()
        };
        out[..4].copy_from_slice(&pixel(luma[0]));
        out[4..].copy_from_slice(&pixel(luma[1]));
    }
}

struct Scaler {
    context: ff::software::scaling::Context,
    scaled: ff::frame::Video,
}

impl Scaler {
    fn new(format: ff::format::Pixel, from: (u32, u32), to: (u32, u32)) -> Result<Self, ff::Error> {
        let planar = cfg!(all(target_env = "msvc", not(debug_assertions)))
            && format == ff::format::Pixel::YUV420P
            && to.0.is_multiple_of(2)
            && to.1 as u64 * 101 <= from.1 as u64 * 100;
        Self::into_format(format, from, to, planar)
    }

    fn into_format(
        format: ff::format::Pixel,
        from: (u32, u32),
        to: (u32, u32),
        planar: bool,
    ) -> Result<Self, ff::Error> {
        use ff::software::scaling::Flags;
        let (output, flags) = if planar {
            let flags = Flags::BILINEAR | Flags::ACCURATE_RND;
            (ff::format::Pixel::YUV422P, flags)
        } else {
            (ff::format::Pixel::BGRA, Flags::BILINEAR)
        };
        let context =
            ff::software::scaling::Context::get(format, from.0, from.1, output, to.0, to.1, flags)?;
        Ok(Scaler {
            context,
            scaled: ff::frame::Video::empty(),
        })
    }

    fn bgra(&mut self, frame: &ff::frame::Video, spare: Option<Vec<u8>>) -> Option<Vec<u8>> {
        self.context.run(frame, &mut self.scaled).ok()?;
        let (w, h) = (self.scaled.width() as usize, self.scaled.height() as usize);
        let line = |plane: usize, y: usize, len: usize| {
            let start = y * self.scaled.stride(plane);
            &self.scaled.data(plane)[start..start + len]
        };
        let mut pixels = spare
            .filter(|spare| spare.len() == w * 4 * h)
            .unwrap_or_else(|| vec![0; w * 4 * h]);
        if self.scaled.format() != ff::format::Pixel::YUV422P {
            for (y, out) in pixels.chunks_exact_mut(w * 4).enumerate() {
                out.copy_from_slice(line(0, y, w * 4));
            }
            return Some(pixels);
        }
        for (y, out) in pixels.chunks_exact_mut(w * 4).enumerate() {
            yuv422_row_to_bgra(line(0, y, w), line(1, y, w / 2), line(2, y, w / 2), out);
        }
        Some(pixels)
    }
}

#[cfg(windows)]
#[derive(Default)]
struct Gpu {
    is_wanted: bool,
    device: Option<crate::video::HardwareDevice>,
    pool: Option<crate::gpu_frames::Pool>,
}

#[cfg(windows)]
impl Gpu {
    fn new(is_wanted: bool) -> Gpu {
        Gpu {
            is_wanted: is_wanted && crate::video::hands_over_textures(),
            ..Gpu::default()
        }
    }

    fn attach(&mut self, context: &mut ff::codec::context::Context) -> bool {
        self.is_wanted && crate::video::attach_hardware(context, &mut self.device).is_some()
    }

    fn share(&mut self, frame: &ff::frame::Video) -> Option<Picture> {
        if frame.color_range() == ff::util::color::Range::JPEG {
            return None;
        }
        let mut picture = crate::gpu_frames::share(&mut self.pool, frame)?;
        picture.color = crate::gpu_frames::ColorSpace::Bt601Limited;
        Some(Picture::Gpu(picture))
    }

    fn close(&mut self) {
        self.device = None;
        self.pool = None;
    }

    fn give_up(&mut self) {
        *self = Gpu::default();
    }
}

#[cfg(not(windows))]
struct Gpu;

#[cfg(not(windows))]
impl Gpu {
    fn new(_is_wanted: bool) -> Gpu {
        Gpu
    }

    fn attach(&mut self, _context: &mut ff::codec::context::Context) -> bool {
        false
    }

    fn share(&mut self, _frame: &ff::frame::Video) -> Option<Picture> {
        None
    }

    fn close(&mut self) {}

    fn give_up(&mut self) {}
}

struct Paused {
    since: Instant,
    pts: Option<i64>,
    first_pts: Option<i64>,
    index: u64,
}

impl Paused {
    fn reached(&self, pts: Option<i64>, index: u64) -> bool {
        match (pts, self.pts) {
            (Some(pts), Some(paused)) => pts >= paused,
            _ => index >= self.index,
        }
    }
}

enum Next {
    Decode,
    Stop,
    Close(Paused),
    InSoftware,
}

struct Shown {
    pts: Option<i64>,
    index: u64,
    secs: f64,
}

struct Frames {
    decoded: ff::frame::Video,
    scaler: Scaler,
    size: (u32, u32),
    on_gpu: bool,
    time_base: f64,
    frame_secs: f64,
    first_pts: Option<i64>,
    count: u64,
    last_secs: f64,
}

impl Frames {
    fn next(&mut self, decoder: &mut ff::decoder::Video) -> Option<Shown> {
        decoder.receive_frame(&mut self.decoded).ok()?;
        let pts = self.decoded.timestamp().or(self.decoded.pts());
        let index = self.count;
        let secs = match pts {
            Some(pts) if self.time_base > 0.0 => {
                let first = *self.first_pts.get_or_insert(pts);
                (pts - first).max(0) as f64 * self.time_base
            }
            _ => index as f64 * self.frame_secs,
        };
        self.count += 1;
        self.last_secs = secs;
        Some(Shown { pts, index, secs })
    }

    fn picture(&mut self, gpu: &mut Gpu, shared: &Shared) -> Result<Option<Picture>, Next> {
        if self.on_gpu {
            return gpu.share(&self.decoded).map(Some).ok_or(Next::InSoftware);
        }
        let (w, h) = self.size;
        Ok(self
            .scaler
            .bgra(&self.decoded, shared.take_spare())
            .and_then(|pixels| image::RgbaImage::from_raw(w, h, pixels))
            .map(Picture::Pixels))
    }
}

struct Pass {
    input: ff::format::context::Input,
    index: usize,
    decoder: ff::decoder::Video,
    frames: Frames,
}

impl Pass {
    fn open(
        path: &PathBuf,
        max_width: u32,
        gpu: &mut Gpu,
        paused: Option<&Paused>,
    ) -> Result<Option<Pass>, String> {
        let mut input = ff::format::input(path).map_err(|e| e.to_string())?;
        let stream = input
            .streams()
            .best(ff::media::Type::Video)
            .ok_or("no video stream")?;
        let index = stream.index();
        let (time_base, frame_secs) = timing(&stream);
        let mut context = ff::codec::context::Context::from_parameters(stream.parameters())
            .map_err(|e| e.to_string())?;
        let on_gpu = gpu.attach(&mut context);
        let decoder = match context.decoder().video() {
            Ok(decoder) => decoder,
            Err(_) if on_gpu => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let from = (decoder.width().max(1), decoder.height().max(1));
        let size = fitted(from, max_width);
        let scaler = Scaler::new(decoder.format(), from, size).map_err(|e| e.to_string())?;
        if let Some(pts) = paused.and_then(|paused| paused.pts) {
            let to = ((pts as f64 * time_base - SEEK_MARGIN_SECS) * MICROS_PER_SECOND) as i64;
            if to > 0 && input.seek(to, ..to).is_err() {
                input = ff::format::input(path).map_err(|e| e.to_string())?;
            }
        }
        let frames = Frames {
            decoded: ff::frame::Video::empty(),
            scaler,
            size,
            on_gpu,
            time_base,
            frame_secs,
            first_pts: paused.and_then(|paused| paused.first_pts),
            count: 0,
            last_secs: 0.0,
        };
        Ok(Some(Pass {
            input,
            index,
            decoder,
            frames,
        }))
    }
}

fn timing(stream: &ff::format::stream::Stream) -> (f64, f64) {
    let time_base = stream.time_base();
    let time_base = if time_base.denominator() != 0 {
        time_base.numerator() as f64 / time_base.denominator() as f64
    } else {
        0.0
    };
    let rate = stream.avg_frame_rate();
    let frame_secs = if rate.numerator() > 0 && rate.denominator() > 0 {
        rate.denominator() as f64 / rate.numerator() as f64
    } else {
        1.0 / 30.0
    };
    (time_base, frame_secs)
}

fn fitted((w, h): (u32, u32), max_width: u32) -> (u32, u32) {
    if w <= max_width {
        return (w, h);
    }
    let height = (h as u64 * max_width as u64 / w as u64) as u32;
    (max_width, height.max(1))
}

struct Player<'a> {
    shared: &'a Shared,
    wake: &'a dyn Fn(),
    close_after: Duration,
    // where the current pass started (pts 0), moved on by pauses and loops
    origin: Option<Instant>,
    paused: Option<Paused>,
}

impl Player<'_> {
    fn is_stopped(&self) -> bool {
        self.shared.stop.load(Ordering::Acquire)
    }

    fn move_on(&mut self, by: Duration) {
        if let Some(origin) = self.origin.as_mut() {
            *origin += by;
        }
    }

    fn rest_while_closed(&self) {
        while self.paused.is_some() && !self.shared.visible() && !self.is_stopped() {
            std::thread::sleep(LOOK_EVERY);
        }
    }

    fn play(&mut self, pass: &mut Pass, gpu: &mut Gpu) -> Next {
        let Pass {
            input,
            index,
            decoder,
            frames,
        } = pass;
        for (stream, packet) in input.packets() {
            if stream.index() == *index && decoder.send_packet(&packet).is_ok() {
                match self.show(decoder, frames, gpu) {
                    Next::Decode => {}
                    next => return next,
                }
            }
            if self.is_stopped() {
                return Next::Stop;
            }
        }
        let _ = decoder.send_eof();
        self.show(decoder, frames, gpu)
    }

    fn show(
        &mut self,
        decoder: &mut ff::decoder::Video,
        frames: &mut Frames,
        gpu: &mut Gpu,
    ) -> Next {
        while let Some(shown) = frames.next(decoder) {
            if let Some(paused) = &self.paused {
                if self.is_stopped() {
                    return Next::Stop;
                }
                if !paused.reached(shown.pts, shown.index) {
                    continue;
                }
                let since = paused.since;
                self.move_on(since.elapsed());
                self.paused = None;
            }
            if let Err(next) = self.wait_for(&shown, frames) {
                return next;
            }
            match frames.picture(gpu, self.shared) {
                Ok(Some(picture)) => self.hand_over(picture),
                Ok(None) => {}
                Err(next) => return next,
            }
        }
        Next::Decode
    }

    // wait for its time, holding still while off screen; the
    // first frame shows right away, as a video's does without a
    // poster (the UI only says it's on screen once it draws one)
    fn wait_for(&mut self, shown: &Shown, frames: &Frames) -> Result<(), Next> {
        loop {
            if self.is_stopped() {
                return Err(Next::Stop);
            }
            if self.origin.is_some() && !self.shared.visible() {
                self.hold(shown, frames)?;
                continue;
            }
            let start = *self.origin.get_or_insert_with(Instant::now);
            let due = start + Duration::from_secs_f64(shown.secs);
            let now = Instant::now();
            if due <= now {
                return Ok(());
            }
            std::thread::sleep((due - now).min(LOOK_EVERY));
        }
    }

    fn hold(&mut self, shown: &Shown, frames: &Frames) -> Result<(), Next> {
        let since = Instant::now();
        // the UI only says so while it draws: ask for a
        // frame once, so a clip still on screen whose last
        // draw is older than SEEN_FOR (a slow first frame,
        // an animated image's long frame) goes on
        (self.wake)();
        while !self.shared.visible() {
            if self.is_stopped() {
                return Err(Next::Stop);
            }
            if since.elapsed() >= self.close_after {
                self.shared.take_spare();
                return Err(Next::Close(Paused {
                    since,
                    pts: shown.pts.filter(|_| frames.time_base > 0.0),
                    first_pts: frames.first_pts,
                    index: shown.index,
                }));
            }
            std::thread::sleep(LOOK_EVERY);
        }
        self.move_on(since.elapsed());
        Ok(())
    }

    fn hand_over(&self, picture: Picture) {
        let Ok(mut slot) = self.shared.frame.lock() else {
            return;
        };
        let missed = slot.replace(picture);
        drop(slot);
        if let Some(Picture::Pixels(missed)) = missed {
            self.shared.keep_spare(missed);
        }
        (self.wake)();
    }
}

/// Decodes and shows the clip, from the start again at the end, until it stops.
fn run(
    path: &PathBuf,
    max_width: u32,
    gpu: Gpu,
    shared: &Shared,
    wake: &dyn Fn(),
) -> Result<(), String> {
    run_closing(path, max_width, gpu, shared, wake, CLOSE_AFTER)
}

fn run_closing(
    path: &PathBuf,
    max_width: u32,
    mut gpu: Gpu,
    shared: &Shared,
    wake: &dyn Fn(),
    close_after: Duration,
) -> Result<(), String> {
    ff::init().map_err(|e| e.to_string())?;
    let mut player = Player {
        shared,
        wake,
        close_after,
        origin: None,
        paused: None,
    };
    loop {
        player.rest_while_closed();
        if player.is_stopped() {
            return Ok(());
        }
        let Some(mut pass) = Pass::open(path, max_width, &mut gpu, player.paused.as_ref())? else {
            gpu.give_up();
            continue;
        };
        match player.play(&mut pass, &mut gpu) {
            Next::Decode => {}
            Next::Stop => return Ok(()),
            Next::Close(at) => {
                player.paused = Some(at);
                gpu.close();
                continue;
            }
            Next::InSoftware => {
                gpu.give_up();
                (player.origin, player.paused) = (None, None);
                continue;
            }
        }
        if player.paused.take().is_some() {
            player.origin = None;
            continue;
        }
        let frames = &pass.frames;
        if frames.count == 0 && frames.on_gpu {
            gpu.give_up();
            continue;
        }
        if frames.count == 0 {
            return Err("no frames decoded".into());
        }
        // loop: the next pass starts one frame after this one's last frame
        player.move_on(Duration::from_secs_f64(
            frames.last_secs + frames.frame_secs,
        ));
    }
}

#[cfg(all(test, any(target_env = "msvc", target_os = "linux")))]
mod tests {
    use super::*;

    fn numbered_gif(frames: u8) -> TempFile {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..frames {
                encoder
                    .encode_frame(image::Frame::from_parts(
                        image::RgbaImage::from_pixel(
                            32,
                            32,
                            image::Rgba([i * 4, i * 4, i * 4, 255]),
                        ),
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(30, 1),
                    ))
                    .unwrap();
            }
        }
        TempFile::new(&out).unwrap()
    }

    fn play_with_pauses(path: &PathBuf, pauses: &[usize], until: usize) -> Vec<Vec<u8>> {
        let shared = Shared {
            stop: AtomicBool::new(false),
            started: Instant::now(),
            seen: AtomicU64::new(0),
            frame: Mutex::new(None),
            spare: Mutex::new(None),
        };
        let see = |shared: &Shared| {
            let ms = shared.started.elapsed().as_millis() as u64;
            shared.seen.store(ms + 1, Ordering::Release);
        };
        let shown = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            let (shared, shown) = (&shared, &shown);
            scope.spawn(move || {
                let mut resumed = 0;
                while !shared.stop.load(Ordering::Acquire) {
                    let count = shown.lock().unwrap().len();
                    if pauses.contains(&count) && resumed != count {
                        std::thread::sleep(Duration::from_millis(900));
                        resumed = count;
                    }
                    if resumed == count || !pauses.contains(&count) {
                        see(shared);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            let wake = || {
                if let Some(Picture::Pixels(frame)) = shared.frame.lock().unwrap().take() {
                    let mut shown = shown.lock().unwrap();
                    shown.push(frame.into_raw());
                    if pauses.contains(&shown.len()) {
                        shared.seen.store(0, Ordering::Release);
                    }
                    if shown.len() == until {
                        shared.stop.store(true, Ordering::Release);
                    }
                }
            };
            run_closing(
                path,
                4096,
                Gpu::new(false),
                shared,
                &wake,
                Duration::from_millis(100),
            )
            .unwrap();
        });
        shown.into_inner().unwrap()
    }

    #[test]
    fn a_closed_clip_goes_on_at_its_frame() {
        ff::init().unwrap();
        let file = numbered_gif(60);
        let straight = play_with_pauses(&file.0, &[], 65);
        assert!(straight[10] != straight[11] && straight[60] == straight[0]);
        assert!(play_with_pauses(&file.0, &[10, 45, 60], 65) == straight);
    }

    #[cfg(target_env = "msvc")]
    #[test]
    fn planar_scaling_matches_swscale_to_the_bit() {
        ff::init().unwrap();
        let from = (640, 360);
        let mut frame = ff::frame::Video::new(ff::format::Pixel::YUV420P, from.0, from.1);
        let mut state = 0x2545_f491u32;
        for plane in 0..3 {
            for (i, value) in frame.data_mut(plane).iter_mut().enumerate() {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                *value = if i % 7 < 3 {
                    state as u8
                } else {
                    (i / 5) as u8
                };
            }
        }
        for to in [(632, 355), (600, 337), (500, 281), (320, 180), (126, 70)] {
            let scale = |planar| {
                Scaler::into_format(ff::format::Pixel::YUV420P, from, to, planar)
                    .unwrap()
                    .bgra(&frame, None)
                    .unwrap()
            };
            assert!(scale(true) == scale(false), "{to:?}");
        }
    }

    #[test]
    fn a_row_of_every_color_matches_its_pairs() {
        let luma: Vec<u8> = (0..=255).collect();
        let (mut row, mut pairs) = (vec![0; 1024], vec![0; 1024]);
        for u in 0..=255u8 {
            for v in 0..=255u8 {
                let us: Vec<u8> = (0..128).map(|i| u ^ (i % 3)).collect();
                let vs: Vec<u8> = (0..128).map(|i| v ^ (i % 5)).collect();
                yuv422_row_to_bgra(&luma, &us, &vs, &mut row);
                yuv422_pairs_to_bgra(&luma, &us, &vs, &mut pairs);
                assert!(row == pairs, "{u} {v}");
            }
        }
    }
}
