use std::sync::Arc;
use std::time::Duration;

use ff::ffi::AVPacketSideDataType::AV_PKT_DATA_MATROSKA_BLOCKADDITIONAL;
use ff::packet::Ref;
use ffmpeg_next as ff;
use image::{Delay, Frame, Frames, ImageError, RgbaImage};

use crate::clip::TempFile;

const EBML_MAGIC: [u8; 4] = [0x1a, 0x45, 0xdf, 0xa3];
const ALPHA_BLOCK_ID: u64 = 1;
const BLOCK_ADD_ID_LEN: usize = size_of::<u64>();
const FALLBACK_DELAY: Duration = Duration::from_millis(33);
const MIN_DELAY: Duration = Duration::from_millis(8);
const MAX_DELAY: Duration = Duration::from_secs(10);
const MAX_SIDE: i64 = 2048;
const MAX_PIXELS: i64 = MAX_SIDE * MAX_SIDE;
const HD_HEIGHT: u32 = 720;
const SWS_FIXED_ONE: i32 = 1 << 16;
const RGB_FULL_RANGE: i32 = 1;
const NO_BRIGHTNESS: i32 = 0;
const RGBA_BYTES: usize = 4;
const MAX_UNITS: usize = 3600;

fn delay_of(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds)
        .map_or(FALLBACK_DELAY, |delay| delay.clamp(MIN_DELAY, MAX_DELAY))
}

pub fn is_webm(bytes: &[u8]) -> bool {
    bytes.starts_with(&EBML_MAGIC)
}

struct Unit {
    color: Vec<u8>,
    alpha: Option<Vec<u8>>,
    delay: Duration,
}

pub struct Webm {
    codec: ff::codec::Id,
    width: u32,
    height: u32,
    alpha: bool,
    units: Vec<Unit>,
}

fn alpha_payload(packet: &ff::Packet) -> Option<Vec<u8>> {
    unsafe {
        let raw = packet.as_ptr();
        let count = (*raw).side_data_elems.max(0) as usize;
        if (*raw).side_data.is_null() {
            return None;
        }
        std::slice::from_raw_parts((*raw).side_data, count)
            .iter()
            .filter(|entry| entry.type_ == AV_PKT_DATA_MATROSKA_BLOCKADDITIONAL)
            .filter(|entry| !entry.data.is_null() && entry.size > BLOCK_ADD_ID_LEN)
            .find_map(|entry| {
                let bytes = std::slice::from_raw_parts(entry.data, entry.size);
                let id = u64::from_be_bytes(bytes[..BLOCK_ADD_ID_LEN].try_into().ok()?);
                (id == ALPHA_BLOCK_ID).then(|| bytes[BLOCK_ADD_ID_LEN..].to_vec())
            })
    }
}

fn seconds(ticks: i64, base: ff::Rational) -> f64 {
    if base.denominator() == 0 {
        return 0.0;
    }
    ticks as f64 * f64::from(base.numerator()) / f64::from(base.denominator())
}

impl Webm {
    pub fn parse(bytes: &[u8]) -> Option<Arc<Webm>> {
        if !is_webm(bytes) {
            return None;
        }
        ff::init().ok()?;
        let file = TempFile::new(bytes)?;
        let mut input = ff::format::input(&file.0).ok()?;
        let stream = input.streams().best(ff::media::Type::Video)?;
        let index = stream.index();
        let codec = stream.parameters().id();
        if !matches!(codec, ff::codec::Id::VP8 | ff::codec::Id::VP9) {
            return None;
        }
        let base = stream.time_base();
        let stream_end = seconds(stream.duration().max(0), base);
        let (width, height) = unsafe {
            let parameters = stream.parameters().as_ptr();
            ((*parameters).width, (*parameters).height)
        };
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > MAX_PIXELS {
            return None;
        }
        let (width, height) = (width as u32, height as u32);
        let mut units = Vec::new();
        let mut times = Vec::new();
        let mut last_duration = 0.0;
        for (s, packet) in input.packets() {
            if s.index() != index {
                continue;
            }
            let Some(color) = packet.data() else { continue };
            if units.len() >= MAX_UNITS {
                break;
            }
            let time = packet.pts().or(packet.dts()).map_or_else(
                || times.last().copied().unwrap_or(0.0),
                |ticks| seconds(ticks, base),
            );
            times.push(time);
            last_duration = seconds(packet.duration().max(0), base);
            units.push(Unit {
                color: color.to_vec(),
                alpha: alpha_payload(&packet),
                delay: FALLBACK_DELAY,
            });
        }
        if units.is_empty() {
            return None;
        }
        for i in 0..units.len() - 1 {
            let gap = times[i + 1] - times[i];
            if gap > 0.0 {
                units[i].delay = delay_of(gap);
            }
        }
        let last = units.len() - 1;
        let tail = if last_duration > 0.0 {
            last_duration
        } else {
            stream_end - times[last]
        };
        units[last].delay = if tail > 0.0 {
            delay_of(tail)
        } else if last > 0 {
            units[last - 1].delay
        } else {
            FALLBACK_DELAY
        };
        let alpha = units.iter().any(|unit| unit.alpha.is_some());
        Some(Arc::new(Webm {
            codec,
            width,
            height,
            alpha,
            units,
        }))
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn has_alpha(&self) -> bool {
        self.alpha
    }

    pub fn duration(&self) -> Duration {
        self.units.iter().fold(Duration::ZERO, |total, unit| {
            total.saturating_add(unit.delay)
        })
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn frames(self: &Arc<Self>) -> Option<Frames<'static>> {
        let color = decoder(self.codec)?;
        let alpha = if self.has_alpha() {
            Some(decoder(self.codec)?)
        } else {
            None
        };
        Some(Frames::new(Box::new(Pass {
            webm: self.clone(),
            color,
            alpha,
            scaler: None,
            alpha_plane: None,
            broken: false,
            next: 0,
        })))
    }
}

pub fn first_frame(bytes: &[u8]) -> Option<RgbaImage> {
    let webm = Webm::parse(bytes)?;
    let frame = webm.frames()?.next()?.ok()?;
    Some(frame.into_buffer())
}

fn decoder(codec: ff::codec::Id) -> Option<ff::decoder::Video> {
    let mut context = ff::codec::context::Context::new_with_codec(ff::decoder::find(codec)?);
    unsafe {
        (*context.as_mut_ptr()).max_pixels = MAX_PIXELS;
    }
    context.decoder().video().ok()
}

fn is_8_bit_luma(format: ff::format::Pixel) -> bool {
    use ff::format::Pixel;
    matches!(
        format,
        Pixel::YUV420P
            | Pixel::YUV422P
            | Pixel::YUV444P
            | Pixel::YUVJ420P
            | Pixel::YUVJ422P
            | Pixel::YUVJ444P
            | Pixel::GRAY8
    )
}

struct Scaler {
    context: ff::software::scaling::Context,
    format: ff::format::Pixel,
    size: (u32, u32),
}

struct Pass {
    webm: Arc<Webm>,
    color: ff::decoder::Video,
    alpha: Option<ff::decoder::Video>,
    scaler: Option<Scaler>,
    alpha_plane: Option<Vec<u8>>,
    broken: bool,
    next: usize,
}

fn feed(decoder: &mut ff::decoder::Video, data: &[u8], out: &mut ff::frame::Video) -> bool {
    decoder.send_packet(&ff::Packet::copy(data)).is_ok() && decoder.receive_frame(out).is_ok()
}

fn coefficients(frame: &ff::frame::Video) -> (i32, i32) {
    use ff::color::{Range, Space};
    let matrix = match frame.color_space() {
        Space::BT709 => ff::ffi::SWS_CS_ITU709,
        Space::BT2020NCL | Space::BT2020CL => ff::ffi::SWS_CS_BT2020,
        Space::SMPTE240M => ff::ffi::SWS_CS_SMPTE240M,
        Space::Unspecified if frame.height() >= HD_HEIGHT => ff::ffi::SWS_CS_ITU709,
        _ => ff::ffi::SWS_CS_ITU601,
    };
    let full = i32::from(frame.color_range() == Range::JPEG);
    (matrix as _, full)
}

impl Pass {
    fn convert(
        &mut self,
        color: &ff::frame::Video,
        alpha: Option<&ff::frame::Video>,
    ) -> Option<RgbaImage> {
        let (w, h) = (color.width(), color.height());
        if (w, h) != self.webm.size() {
            return None;
        }
        let wanted = (color.format(), (w, h));
        if self
            .scaler
            .as_ref()
            .is_none_or(|s| (s.format, s.size) != wanted)
        {
            let mut context = ff::software::scaling::Context::get(
                color.format(),
                w,
                h,
                ff::format::Pixel::RGBA,
                w,
                h,
                ff::software::scaling::Flags::BILINEAR,
            )
            .ok()?;
            let (matrix, full) = coefficients(color);
            unsafe {
                let table = ff::ffi::sws_getCoefficients(matrix);
                ff::ffi::sws_setColorspaceDetails(
                    context.as_mut_ptr(),
                    table,
                    full,
                    table,
                    RGB_FULL_RANGE,
                    NO_BRIGHTNESS,
                    SWS_FIXED_ONE,
                    SWS_FIXED_ONE,
                );
            }
            self.scaler = Some(Scaler {
                context,
                format: color.format(),
                size: (w, h),
            });
        }
        let mut rgba = ff::frame::Video::empty();
        self.scaler.as_mut()?.context.run(color, &mut rgba).ok()?;
        let (stride, row) = (rgba.stride(0), w as usize * RGBA_BYTES);
        let data = rgba.data(0);
        let mut pixels = Vec::with_capacity(row * h as usize);
        for y in 0..h as usize {
            pixels.extend_from_slice(&data[y * stride..y * stride + row]);
        }
        if self.webm.has_alpha() {
            if let Some(alpha) = alpha {
                let (stride, luma) = (alpha.stride(0), alpha.data(0));
                let mut plane = Vec::with_capacity(w as usize * h as usize);
                for y in 0..h as usize {
                    plane.extend_from_slice(&luma[y * stride..y * stride + w as usize]);
                }
                self.alpha_plane = Some(plane);
            }
            match &self.alpha_plane {
                Some(plane) => {
                    for (pixel, value) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(plane) {
                        pixel[3] = *value;
                    }
                }
                None => {
                    for pixel in pixels.as_chunks_mut::<4>().0 {
                        pixel[3] = 0;
                    }
                }
            }
        }
        RgbaImage::from_raw(w, h, pixels)
    }
}

impl Iterator for Pass {
    type Item = Result<Frame, ImageError>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.broken && self.next < self.webm.units.len() {
            let webm = self.webm.clone();
            let unit = &webm.units[self.next];
            self.next += 1;
            let mut color = ff::frame::Video::empty();
            let shown = feed(&mut self.color, &unit.color, &mut color);
            let mut alpha = ff::frame::Video::empty();
            let mut alpha_shown = match (&mut self.alpha, &unit.alpha) {
                (Some(decoder), Some(data)) => feed(decoder, data, &mut alpha),
                _ => false,
            };
            if alpha_shown && !is_8_bit_luma(alpha.format()) {
                self.broken = true;
                return None;
            }
            if alpha_shown && (alpha.width(), alpha.height()) != (color.width(), color.height()) {
                alpha_shown = false;
            }
            if !shown {
                continue;
            }
            let Some(image) = self.convert(&color, alpha_shown.then_some(&alpha)) else {
                continue;
            };
            return Some(Ok(Frame::from_parts(
                image,
                0,
                0,
                Delay::from_saturating_duration(unit.delay),
            )));
        }
        None
    }
}
