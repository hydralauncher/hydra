//! Profile images: their metadata, crops, and the still frame of an
//! animated one, with the `image` crate and libwebp.
//!
//! Crops are encoded as lossy WebP (quality 90) through libwebp, animated
//! ones as animated WebP with their frame timing.
//! The source's loop count isn't read (the image crate doesn't expose it):
//! crops loop forever, which is what animated avatars use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, RgbaImage};
use rayon::iter::{ParallelBridge, ParallelIterator};

const HEADER_BYTES: usize = 256 * 1024;

/// A profile image's type and whether it is animated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub mime_type: Option<String>,
    pub is_animated: bool,
}

/// The crop rectangle in source pixels (in the rotated orientation the user
/// sees), the output size, and the clockwise rotation (0/90/180/270).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub output_width: u32,
    pub output_height: u32,
    pub rotation: i32,
}

fn mime_by_extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "apng" => "image/apng",
        "gif" => "image/gif",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        _ => return None,
    })
}

fn read_header(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0u8; HEADER_BYTES];
    let mut read = 0;
    while read < buffer.len() {
        let n = file.read(&mut buffer[read..])?;
        if n == 0 {
            break;
        }
        read += n;
    }
    buffer.truncate(read);
    Ok(buffer)
}

fn skip_gif_sub_blocks(buffer: &[u8], mut offset: usize) -> Option<usize> {
    while offset < buffer.len() {
        let size = buffer[offset] as usize;
        offset += 1;
        if size == 0 {
            return Some(offset);
        }
        offset += size;
    }
    None
}

/// Animated when there is more than one image descriptor.
pub fn gif_is_animated(buffer: &[u8]) -> Option<bool> {
    if buffer.len() < 13 {
        return None;
    }
    let mut frames = 0;
    let mut offset = 13;
    let packed = buffer[10];
    if packed & 0x80 != 0 {
        offset += 3 * (1 << ((packed & 0x07) + 1));
    }
    while offset < buffer.len() {
        let marker = buffer[offset];
        offset += 1;
        match marker {
            0x2c => {
                frames += 1;
                if frames > 1 {
                    return Some(true);
                }
                if offset + 9 > buffer.len() {
                    return None;
                }
                let image_packed = buffer[offset + 8];
                offset += 9;
                if image_packed & 0x80 != 0 {
                    offset += 3 * (1 << ((image_packed & 0x07) + 1));
                }
                offset = skip_gif_sub_blocks(buffer, offset + 1)?;
            }
            0x21 => offset = skip_gif_sub_blocks(buffer, offset + 1)?,
            0x3b => return Some(false),
            _ => return None,
        }
    }
    None
}

/// Animated with the VP8X animation flag, or an ANIM chunk.
pub fn webp_is_animated(buffer: &[u8]) -> Option<bool> {
    if buffer.len() < 21 {
        return None;
    }
    if &buffer[0..4] != b"RIFF" || &buffer[8..12] != b"WEBP" {
        return Some(false);
    }
    let mut offset = 12;
    while offset + 8 <= buffer.len() {
        let kind = &buffer[offset..offset + 4];
        let size = u32::from_le_bytes(buffer[offset + 4..offset + 8].try_into().ok()?) as usize;
        let data = offset + 8;
        if kind == b"VP8X" {
            return Some(data < buffer.len() && buffer[data] & 0x02 != 0);
        }
        if kind == b"ANIM" {
            return Some(true);
        }
        offset = data + size + (size % 2);
    }
    None
}

/// Animated with an acTL chunk before the first IDAT.
pub fn png_is_animated(buffer: &[u8]) -> Option<bool> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if buffer.len() < SIGNATURE.len() + 12 {
        return None;
    }
    if buffer[..8] != SIGNATURE {
        return Some(false);
    }
    let mut offset = 8;
    while offset + 12 <= buffer.len() {
        let size = u32::from_be_bytes(buffer[offset..offset + 4].try_into().ok()?) as usize;
        let kind = &buffer[offset + 4..offset + 8];
        if kind == b"acTL" {
            return Some(true);
        }
        if kind == b"IDAT" || kind == b"IEND" {
            return Some(false);
        }
        offset += 12 + size;
    }
    None
}

/// The image's type and whether it is animated. A file that can't be read
/// counts as animated.
pub fn metadata(path: &Path) -> Metadata {
    let header = read_header(path).unwrap_or_default();
    let mime = crate::profile::sniff_mime(&header).or_else(|| mime_by_extension(path));
    let can_animate = matches!(
        mime,
        Some("image/gif" | "image/apng" | "image/webp" | "image/png")
    );
    if !can_animate {
        return Metadata {
            mime_type: mime.map(str::to_string),
            is_animated: false,
        };
    }
    let animated = match mime {
        Some("image/gif") => gif_is_animated(&header),
        Some("image/webp") => webp_is_animated(&header),
        _ => png_is_animated(&header),
    };
    Metadata {
        mime_type: mime.map(str::to_string),
        is_animated: animated.unwrap_or(true),
    }
}

#[derive(Debug)]
pub enum CropError {
    TooLarge,
    FrameTooBig,
    Unsupported(String),
    Failed(String),
}

impl From<String> for CropError {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

impl std::fmt::Display for CropError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("output exceeds the size limit"),
            Self::FrameTooBig => f.write_str("frame dimensions exceed the limit"),
            Self::Unsupported(error) | Self::Failed(error) => f.write_str(error),
        }
    }
}

fn check_frame_size(width: u32, height: u32) -> Result<(), CropError> {
    if width > MAX_FRAME_SIDE
        || height > MAX_FRAME_SIDE
        || u64::from(width) * u64::from(height) > MAX_FRAME_PIXELS
    {
        return Err(CropError::FrameTooBig);
    }
    Ok(())
}

fn temp_path(suffix: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("hydra-temp-{stamp}-{unique}-{suffix}"))
}

fn rotate(image: DynamicImage, rotation: i32) -> DynamicImage {
    match rotation {
        90 => image.rotate90(),
        180 => image.rotate180(),
        270 => image.rotate270(),
        _ => image,
    }
}

/// The extract region, clamped to the rotated frame.
fn region(crop: &Crop, frame_width: u32, frame_height: u32) -> (u32, u32, u32, u32) {
    let clamp = |v: f64, lo: f64, hi: f64| v.max(lo).min(hi);
    let left = clamp(crop.left.round(), 0.0, frame_width as f64 - 1.0);
    let top = clamp(crop.top.round(), 0.0, frame_height as f64 - 1.0);
    let width = clamp(crop.width.round(), 1.0, frame_width as f64 - left);
    let height = clamp(crop.height.round(), 1.0, frame_height as f64 - top);
    (left as u32, top as u32, width as u32, height as u32)
}

fn crop_frame(image: DynamicImage, crop: &Crop, filter: FilterType) -> RgbaImage {
    let rotation = crop.rotation.rem_euclid(360);
    if rotation == 0 {
        let (left, top, width, height) = region(crop, image.width(), image.height());
        return image
            .crop_imm(left, top, width, height)
            .resize_exact(crop.output_width, crop.output_height, filter)
            .to_rgba8();
    }
    let rotated = rotate(image, rotation);
    let (left, top, width, height) = region(crop, rotated.width(), rotated.height());
    rotated
        .crop_imm(left, top, width, height)
        .resize_exact(crop.output_width, crop.output_height, filter)
        .to_rgba8()
}

pub const MAX_FRAME_SIDE: u32 = 16_384;
pub const MAX_FRAME_PIXELS: u64 = 268_402_689;
const RESERVED_THREADS: usize = 2;
const ANIMATED_WEBP_METHOD: i32 = 2;
const STILL_WEBP_METHOD: i32 = 4;
const FRAME_QUEUE_SLACK: usize = 2;

fn delay_ms(delay: image::Delay) -> u32 {
    let (numerator, denominator) = delay.numer_denom_ms();
    numerator.checked_div(denominator).unwrap_or(0)
}

fn frame_duration_ms(ms: u32) -> u32 {
    if ms <= 10 { 100 } else { ms }
}

fn source_area(crop: &Crop, width: u32, height: u32) -> (u32, u32, u32, u32) {
    let rotation = crop.rotation.rem_euclid(360);
    let quarter = rotation == 90 || rotation == 270;
    let (rotated_width, rotated_height) = if quarter {
        (height, width)
    } else {
        (width, height)
    };
    let (left, top, w, h) = region(crop, rotated_width, rotated_height);
    match rotation {
        90 => (top, height - (left + w), h, w),
        180 => (width - (left + w), height - (top + h), w, h),
        270 => (width - (top + h), left, h, w),
        _ => (left, top, w, h),
    }
}

struct RawFrame {
    index: usize,
    image: RgbaImage,
    duration: u32,
}

type FrameMessage = Result<RawFrame, CropError>;

struct WebpAnimDecoder {
    raw: *mut libwebp_sys::WebPAnimDecoder,
    _data: Vec<u8>,
    width: u32,
    height: u32,
    frame_count: u32,
}

unsafe impl Send for WebpAnimDecoder {}

impl WebpAnimDecoder {
    fn open(data: Vec<u8>) -> Result<Self, String> {
        use libwebp_sys as webp;
        unsafe {
            let mut options = std::mem::MaybeUninit::<webp::WebPAnimDecoderOptions>::uninit();
            if webp::WebPAnimDecoderOptionsInit(options.as_mut_ptr()) == 0 {
                return Err("WebPAnimDecoderOptionsInit failed".into());
            }
            let mut options = options.assume_init();
            options.color_mode = webp::WEBP_CSP_MODE::MODE_RGBA;
            options.use_threads = 1;
            let webp_data = webp::WebPData {
                bytes: data.as_ptr(),
                size: data.len(),
            };
            let raw = webp::WebPAnimDecoderNew(&webp_data, &options);
            if raw.is_null() {
                return Err("WebPAnimDecoderNew failed".into());
            }
            let mut info = webp::WebPAnimInfo::default();
            if webp::WebPAnimDecoderGetInfo(raw, &mut info) == 0 {
                webp::WebPAnimDecoderDelete(raw);
                return Err("WebPAnimDecoderGetInfo failed".into());
            }
            Ok(Self {
                raw,
                _data: data,
                width: info.canvas_width,
                height: info.canvas_height,
                frame_count: info.frame_count,
            })
        }
    }

    fn next(&mut self) -> Option<Result<(&[u8], i32), String>> {
        use libwebp_sys as webp;
        unsafe {
            if webp::WebPAnimDecoderHasMoreFrames(self.raw) == 0 {
                return None;
            }
            let mut buffer: *mut u8 = std::ptr::null_mut();
            let mut timestamp: i32 = 0;
            if webp::WebPAnimDecoderGetNext(self.raw, &mut buffer, &mut timestamp) == 0
                || buffer.is_null()
            {
                return Some(Err("WebP frame failed to decode".into()));
            }
            let len = self.width as usize * self.height as usize * 4;
            Some(Ok((std::slice::from_raw_parts(buffer, len), timestamp)))
        }
    }
}

impl Drop for WebpAnimDecoder {
    fn drop(&mut self) {
        unsafe { libwebp_sys::WebPAnimDecoderDelete(self.raw) };
    }
}

enum FrameSource {
    Webp(WebpAnimDecoder),
    Frames(Arc<[u8]>),
}

struct Extractor<'a> {
    crop: &'a Crop,
    area: Option<(u32, u32, u32, u32)>,
    size: (u32, u32),
    index: usize,
}

impl Extractor<'_> {
    fn take(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        duration: u32,
    ) -> Result<RawFrame, CropError> {
        check_frame_size(width, height)?;
        let (left, top, w, h) = match self.area {
            Some(area) => area,
            None => {
                let area = source_area(self.crop, width, height);
                self.size = (width, height);
                self.area = Some(area);
                area
            }
        };
        if self.size != (width, height) || data.len() < width as usize * height as usize * 4 {
            return Err(CropError::Failed("frames differ in size".into()));
        }
        let stride = width as usize * 4;
        let row_bytes = w as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * h as usize);
        for row in top..top + h {
            let start = row as usize * stride + left as usize * 4;
            pixels.extend_from_slice(&data[start..start + row_bytes]);
        }
        let image = RgbaImage::from_raw(w, h, pixels)
            .ok_or_else(|| CropError::Failed("frame buffer mismatch".into()))?;
        let index = self.index;
        self.index += 1;
        Ok(RawFrame {
            index,
            image,
            duration: frame_duration_ms(duration),
        })
    }
}

fn decode_frames(
    source: FrameSource,
    crop: &Crop,
    stop: &AtomicBool,
    sender: &mpsc::SyncSender<FrameMessage>,
) {
    let mut extractor = Extractor {
        crop,
        area: None,
        size: (0, 0),
        index: 0,
    };
    let emit = |message: FrameMessage| -> bool {
        let failed = message.is_err();
        sender.send(message).is_ok() && !failed && !stop.load(Ordering::Relaxed)
    };
    match source {
        FrameSource::Webp(mut decoder) => {
            let (width, height) = (decoder.width, decoder.height);
            let mut previous = 0;
            while let Some(next) = decoder.next() {
                let message = next
                    .map_err(CropError::Unsupported)
                    .and_then(|(data, timestamp)| {
                        let duration = timestamp.saturating_sub(previous).max(0) as u32;
                        previous = timestamp;
                        extractor.take(width, height, data, duration)
                    });
                if !emit(message) {
                    return;
                }
            }
        }
        FrameSource::Frames(bytes) => {
            let Some(frames) = hydra_anim::open_frames(&bytes) else {
                let _ = sender.send(Err(CropError::Unsupported(
                    "animation could not be opened".into(),
                )));
                return;
            };
            for frame in frames {
                let message = frame
                    .map_err(|e| CropError::Unsupported(e.to_string()))
                    .and_then(|frame| {
                        let duration = delay_ms(frame.delay());
                        let buffer = frame.into_buffer();
                        extractor.take(buffer.width(), buffer.height(), buffer.as_raw(), duration)
                    });
                if !emit(message) {
                    return;
                }
            }
        }
    }
}

fn finish_frame(mut frame: RawFrame, crop: &Crop) -> RawFrame {
    let rotation = crop.rotation.rem_euclid(360);
    let quarter = rotation == 90 || rotation == 270;
    let (width, height) = if quarter {
        (crop.output_height, crop.output_width)
    } else {
        (crop.output_width, crop.output_height)
    };
    if frame.image.dimensions() != (width, height) {
        frame.image = DynamicImage::ImageRgba8(frame.image)
            .resize_exact(width, height, FilterType::Triangle)
            .into_rgba8();
    }
    if rotation != 0 {
        frame.image = rotate(DynamicImage::ImageRgba8(frame.image), rotation).into_rgba8();
    }
    frame
}

fn open_animation(source: &Path, mime: Option<&str>) -> Result<Option<FrameSource>, CropError> {
    let bytes = std::fs::read(source).map_err(|e| CropError::Failed(e.to_string()))?;
    if mime == Some("image/webp") {
        let decoder = WebpAnimDecoder::open(bytes).map_err(CropError::Unsupported)?;
        if decoder.frame_count < 2 {
            return Ok(None);
        }
        check_frame_size(decoder.width, decoder.height)?;
        return Ok(Some(FrameSource::Webp(decoder)));
    }
    let bytes: Arc<[u8]> = Arc::from(bytes);
    Ok(hydra_anim::maybe_animated(&bytes).then_some(FrameSource::Frames(bytes)))
}

fn crop_animation(
    frames: FrameSource,
    crop: &Crop,
    destination: &Path,
    max_bytes: Option<u64>,
) -> Result<u64, CropError> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .saturating_sub(RESERVED_THREADS)
        .max(1);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| CropError::Failed(e.to_string()))?;
    let mut writer = WebpWriter::new(
        crop.output_width,
        crop.output_height,
        0,
        ANIMATED_WEBP_METHOD,
    )?;
    let stop = AtomicBool::new(false);
    let (raw_sender, raw_receiver) =
        mpsc::sync_channel::<FrameMessage>(threads + FRAME_QUEUE_SLACK);
    let (out_sender, out_receiver) =
        mpsc::sync_channel::<FrameMessage>(threads * FRAME_QUEUE_SLACK);
    let stop = &stop;
    let written = std::thread::scope(|scope| -> Result<usize, CropError> {
        scope.spawn(move || decode_frames(frames, crop, stop, &raw_sender));
        scope.spawn(|| {
            pool.install(|| {
                raw_receiver.into_iter().par_bridge().for_each_with(
                    out_sender,
                    |sender, message| {
                        let message = match message {
                            Ok(_) if stop.load(Ordering::Relaxed) => return,
                            Ok(frame) => Ok(finish_frame(frame, crop)),
                            Err(error) => Err(error),
                        };
                        let _ = sender.send(message);
                    },
                );
            });
        });
        let mut pending = BTreeMap::new();
        let mut next = 0usize;
        let result = (|| {
            for message in out_receiver.iter() {
                let frame = message?;
                pending.insert(frame.index, frame);
                while let Some(frame) = pending.remove(&next) {
                    writer.add(&frame.image, frame.duration)?;
                    next += 1;
                }
            }
            Ok(next)
        })();
        if result.is_err() {
            stop.store(true, Ordering::Relaxed);
        }
        drop(out_receiver);
        result
    })?;
    if written == 0 {
        return Err(CropError::Failed("image has no frames".into()));
    }
    writer.finish(destination, max_bytes)
}

/// Lossy WebP (quality 90) through libwebp's animation encoder, which
/// writes a plain still image when there is one frame. Frames are added one
/// at a time, all the same size; `loop_count` 0 loops forever.
pub struct WebpWriter {
    encoder: *mut libwebp_sys::WebPAnimEncoder,
    config: libwebp_sys::WebPConfig,
    width: u32,
    height: u32,
    timestamp: i32,
}

impl WebpWriter {
    pub fn new(width: u32, height: u32, loop_count: i32, method: i32) -> Result<Self, String> {
        use libwebp_sys as webp;
        unsafe {
            let mut config = std::mem::MaybeUninit::<webp::WebPConfig>::uninit();
            if webp::WebPConfigInitInternal(
                config.as_mut_ptr(),
                webp::WebPPreset::WEBP_PRESET_DEFAULT,
                90.0,
                webp::WEBP_ENCODER_ABI_VERSION as i32,
            ) == 0
            {
                return Err("WebPConfigInit failed".into());
            }
            let mut config = config.assume_init();
            config.quality = 90.0;
            config.method = method;
            config.thread_level = 1;
            config.lossless = 0;

            let mut options = std::mem::MaybeUninit::<webp::WebPAnimEncoderOptions>::uninit();
            if webp::WebPAnimEncoderOptionsInitInternal(
                options.as_mut_ptr(),
                webp::WEBP_MUX_ABI_VERSION as i32,
            ) == 0
            {
                return Err("WebPAnimEncoderOptionsInit failed".into());
            }
            let mut options = options.assume_init();
            options.anim_params.loop_count = loop_count;
            let encoder = webp::WebPAnimEncoderNewInternal(
                width as i32,
                height as i32,
                &options,
                webp::WEBP_MUX_ABI_VERSION as i32,
            );
            if encoder.is_null() {
                return Err("WebPAnimEncoderNew failed".into());
            }
            Ok(Self {
                encoder,
                config,
                width,
                height,
                timestamp: 0,
            })
        }
    }

    fn error(&self, message: &str) -> String {
        let detail = unsafe { libwebp_sys::WebPAnimEncoderGetError(self.encoder) };
        let detail = if detail.is_null() {
            String::new()
        } else {
            unsafe { std::ffi::CStr::from_ptr(detail) }
                .to_string_lossy()
                .into_owned()
        };
        format!("{message}: {detail}")
    }

    pub fn add(&mut self, pixels: &RgbaImage, duration_ms: u32) -> Result<(), String> {
        use libwebp_sys as webp;
        if pixels.dimensions() != (self.width, self.height) {
            return Err("frames differ in size".into());
        }
        let added = unsafe {
            let mut picture = std::mem::MaybeUninit::<webp::WebPPicture>::uninit();
            if !webp::WebPPictureInit(picture.as_mut_ptr()) {
                return Err("WebPPictureInit failed".into());
            }
            let mut picture = picture.assume_init();
            picture.use_argb = 1;
            picture.width = self.width as i32;
            picture.height = self.height as i32;
            let imported = webp::WebPPictureImportRGBA(
                &mut picture,
                pixels.as_raw().as_ptr(),
                (self.width * 4) as i32,
            );
            let added = imported != 0
                && webp::WebPAnimEncoderAdd(
                    self.encoder,
                    &mut picture,
                    self.timestamp,
                    &self.config,
                ) != 0;
            webp::WebPPictureFree(&mut picture);
            added
        };
        if !added {
            return Err(self.error("WebPAnimEncoderAdd failed"));
        }
        self.timestamp = self.timestamp.saturating_add(duration_ms as i32);
        Ok(())
    }

    pub fn finish(self, path: &Path, max_bytes: Option<u64>) -> Result<u64, CropError> {
        use libwebp_sys as webp;
        unsafe {
            if webp::WebPAnimEncoderAdd(
                self.encoder,
                std::ptr::null_mut(),
                self.timestamp,
                std::ptr::null(),
            ) == 0
            {
                return Err(CropError::Failed(
                    self.error("WebPAnimEncoderAdd(end) failed"),
                ));
            }
            let mut data = webp::WebPData::default();
            if webp::WebPAnimEncoderAssemble(self.encoder, &mut data) == 0 {
                return Err(CropError::Failed(
                    self.error("WebPAnimEncoderAssemble failed"),
                ));
            }
            let size = data.size as u64;
            let written = if max_bytes.is_some_and(|max| size > max) {
                Err(CropError::TooLarge)
            } else {
                std::fs::write(path, std::slice::from_raw_parts(data.bytes, data.size))
                    .map(|_| size)
                    .map_err(|e| CropError::Failed(e.to_string()))
            };
            webp::WebPDataClear(&mut data);
            written
        }
    }
}

impl Drop for WebpWriter {
    fn drop(&mut self) {
        unsafe { libwebp_sys::WebPAnimEncoderDelete(self.encoder) };
    }
}

/// Rotate, crop, resize to the output size, as WebP (quality 90), and the
/// file's size. Animated sources keep their frames and timing; their frames
/// are decoded, resized and encoded in a pipeline across threads.
pub fn crop(
    source: &Path,
    crop: &Crop,
    max_bytes: Option<u64>,
) -> Result<(PathBuf, u64), CropError> {
    let meta = metadata(source);
    let output = temp_path("profile-crop.webp");
    let reader = ImageReader::open(source)
        .map_err(|e| CropError::Failed(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| CropError::Unsupported(e.to_string()))?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| CropError::Unsupported(e.to_string()))?;
    check_frame_size(width, height)?;
    if meta.is_animated
        && let Some(frames) = open_animation(source, meta.mime_type.as_deref())?
    {
        return match crop_animation(frames, crop, &output, max_bytes) {
            Ok(length) => Ok((output, length)),
            Err(error) => {
                let _ = std::fs::remove_file(&output);
                Err(error)
            }
        };
    }
    let image = ImageReader::open(source)
        .map_err(|e| CropError::Failed(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| CropError::Unsupported(e.to_string()))?
        .decode()
        .map_err(|e| CropError::Unsupported(e.to_string()))?;
    let mut writer = WebpWriter::new(crop.output_width, crop.output_height, 0, STILL_WEBP_METHOD)?;
    writer.add(&crop_frame(image, crop, FilterType::Lanczos3), 0)?;
    match writer.finish(&output, max_bytes) {
        Ok(length) => Ok((output, length)),
        Err(error) => {
            let _ = std::fs::remove_file(&output);
            Err(error)
        }
    }
}

/// An animated image becomes its first frame as WebP (avatars of
/// non-subscribers); others pass through.
pub fn process(source: &Path) -> Result<PathBuf, CropError> {
    if !metadata(source).is_animated {
        return Ok(source.to_path_buf());
    }
    let (width, height) = ImageReader::open(source)
        .map_err(|e| CropError::Failed(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| CropError::Unsupported(e.to_string()))?
        .into_dimensions()
        .map_err(|e| CropError::Unsupported(e.to_string()))?;
    check_frame_size(width, height)?;
    let image = ImageReader::open(source)
        .map_err(|e| CropError::Failed(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| CropError::Unsupported(e.to_string()))?
        .decode()
        .map_err(|e| CropError::Unsupported(e.to_string()))?;
    let output = temp_path("profile.webp");
    image
        .save_with_format(&output, ImageFormat::WebP)
        .map_err(|e| CropError::Failed(e.to_string()))?;
    Ok(output)
}

/// `source` scaled to fit within `bounds`, keeping its aspect ratio.
pub fn fit_within(source: (f64, f64), bounds: (f64, f64)) -> (f64, f64) {
    if source.0 <= 0.0 || source.1 <= 0.0 || bounds.0 <= 0.0 || bounds.1 <= 0.0 {
        return bounds;
    }
    let source_ratio = source.0 / source.1;
    let bounds_ratio = bounds.0 / bounds.1;
    if source_ratio >= bounds_ratio {
        (bounds.0, (bounds.0 / source_ratio).round().max(1.0))
    } else {
        ((bounds.1 * source_ratio).round().max(1.0), bounds.1)
    }
}
