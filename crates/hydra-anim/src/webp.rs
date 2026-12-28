use std::io::{Read, SeekFrom};

use image::codecs::webp::WebPDecoder;
use image::{ColorType, Delay, DynamicImage, Frame, ImageDecoder, RgbImage, RgbaImage};
use libwebp_sys as webp;

use crate::Reading;

const BYTES: usize = 4;
const RIFF_HEADER: u64 = 12;
const CHUNK_HEADER: usize = 8;
const FRAME_HEADER: usize = 16;
const HAS_ALPHA: u8 = 0b0001_0000;
const KEEPS_CANVAS: u8 = 0b0000_0010;
const IS_DISPOSED: u8 = 0b0000_0001;

pub(crate) struct WebPFrames<R> {
    source: R,
    next: u64,
    canvas: RgbaImage,
    disposed: Option<Area>,
    has_alpha: bool,
    data: Vec<u8>,
    picture: Vec<u8>,
}

struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl<R: Reading> WebPFrames<R> {
    pub(crate) fn open(mut source: R) -> Option<Self> {
        source.seek(SeekFrom::Start(RIFF_HEADER)).ok()?;
        let (kind, size) = chunk(&mut source)?;
        let mut header = [0; 10];
        source.read_exact(&mut header).ok()?;
        if &kind != b"VP8X" {
            return None;
        }
        let mut next = RIFF_HEADER + CHUNK_HEADER as u64 + padded(size);
        loop {
            source.seek(SeekFrom::Start(next)).ok()?;
            match chunk(&mut source)? {
                (kind, _) if &kind == b"ANMF" => break,
                (_, size) => next += CHUNK_HEADER as u64 + padded(size),
            }
        }
        Some(WebPFrames {
            source,
            next,
            canvas: RgbaImage::new(read_u24(&header[4..]) + 1, read_u24(&header[7..]) + 1),
            disposed: None,
            has_alpha: header[0] & HAS_ALPHA != 0,
            data: Vec::new(),
            picture: Vec::new(),
        })
    }

    fn next_frame(&mut self) -> Option<Frame> {
        self.source.seek(SeekFrom::Start(self.next)).ok()?;
        let (kind, size) = chunk(&mut self.source)?;
        if &kind != b"ANMF" {
            return None;
        }
        self.next += CHUNK_HEADER as u64 + padded(size);
        self.data.clear();
        let read = self
            .source
            .by_ref()
            .take(size)
            .read_to_end(&mut self.data)
            .ok()?;
        if read as u64 != size || read < FRAME_HEADER {
            return None;
        }
        let header = &self.data[..FRAME_HEADER];
        let area = Area {
            x: read_u24(header) as usize * 2,
            y: read_u24(&header[3..]) as usize * 2,
            w: read_u24(&header[6..]) as usize + 1,
            h: read_u24(&header[9..]) as usize + 1,
        };
        let delay = read_u24(&header[12..]);
        let covers = header[15] & KEEPS_CANVAS != 0;
        let is_disposed = header[15] & IS_DISPOSED != 0;
        let (canvas_w, canvas_h) = (self.canvas.width() as usize, self.canvas.height() as usize);
        if area.x + area.w > canvas_w || area.y + area.h > canvas_h {
            return None;
        }
        let picture = &self.data[FRAME_HEADER..];
        let is_opaque = picture.starts_with(b"VP8 ");
        let stride = canvas_w * BYTES;
        if let Some(area) = self.disposed.take() {
            let start = area.y * stride + area.x * BYTES;
            let rows = self.canvas.as_mut()[start..].chunks_mut(stride);
            for row in rows.take(area.h) {
                row[..area.w * BYTES].fill(0);
            }
        }
        let start = area.y * stride + area.x * BYTES;
        let canvas = &mut self.canvas.as_mut()[start..];
        if is_opaque || covers {
            decode(picture, &area, canvas, stride, BYTES)?;
        } else {
            let row = area.w * BYTES;
            self.picture.resize(row * area.h, 0);
            decode(picture, &area, &mut self.picture, row, BYTES)?;
            let rows = canvas.chunks_mut(stride);
            for (under, over) in rows.zip(self.picture.chunks_exact(row)) {
                blend(over, &mut under[..row]);
            }
        }
        self.disposed = is_disposed.then_some(area);
        let mut shown = self.canvas.clone();
        if !self.has_alpha {
            for pixel in shown.as_chunks_mut::<BYTES>().0 {
                pixel[3] = u8::MAX;
            }
        }
        Some(Frame::from_parts(
            shown,
            0,
            0,
            Delay::from_numer_denom_ms(delay, 1),
        ))
    }
}

impl<R: Reading> Iterator for WebPFrames<R> {
    type Item = image::ImageResult<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_frame().map(Ok)
    }
}

fn read_u24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn padded(size: u64) -> u64 {
    size + (size & 1)
}

fn chunk(source: &mut impl Read) -> Option<([u8; 4], u64)> {
    let mut header = [0; CHUNK_HEADER];
    source.read_exact(&mut header).ok()?;
    let [kind, size] =
        [0, 4].map(|at| [header[at], header[at + 1], header[at + 2], header[at + 3]]);
    Some((kind, u32::from_le_bytes(size).into()))
}

pub struct Still {
    pub image: DynamicImage,
    pub icc: Option<Vec<u8>>,
}

pub fn still(bytes: &[u8], before_decoding: impl FnOnce(usize)) -> Option<Still> {
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WEBP") {
        return None;
    }
    let mut header = WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    if header.has_animation() {
        return None;
    }
    let (w, h) = header.dimensions();
    let has_alpha = header.color_type() == ColorType::Rgba8;
    let icc = header.icc_profile().ok().flatten();
    let channels = if has_alpha { BYTES } else { BYTES - 1 };
    let area = Area {
        x: 0,
        y: 0,
        w: w as usize,
        h: h as usize,
    };
    let row = area.w * channels;
    before_decoding(row * area.h);
    let mut pixels = vec![0; row * area.h];
    decode(bytes, &area, &mut pixels, row, channels)?;
    let image = if has_alpha {
        RgbaImage::from_raw(w, h, pixels)?.into()
    } else {
        RgbImage::from_raw(w, h, pixels)?.into()
    };
    Some(Still { image, icc })
}

fn decode(
    picture: &[u8],
    area: &Area,
    out: &mut [u8],
    stride: usize,
    channels: usize,
) -> Option<()> {
    let needed = stride * (area.h - 1) + area.w * channels;
    if out.len() < needed {
        return None;
    }
    let mut config = webp::WebPDecoderConfig::new().ok()?;
    let ok = webp::VP8StatusCode::VP8_STATUS_OK;
    unsafe {
        if webp::WebPGetFeatures(picture.as_ptr(), picture.len(), &mut config.input) != ok
            || (config.input.width as usize, config.input.height as usize) != (area.w, area.h)
        {
            return None;
        }
        config.output.colorspace = if channels == BYTES {
            webp::WEBP_CSP_MODE::MODE_RGBA
        } else {
            webp::WEBP_CSP_MODE::MODE_RGB
        };
        config.output.is_external_memory = 1;
        config.output.u.RGBA = webp::WebPRGBABuffer {
            rgba: out.as_mut_ptr(),
            stride: stride as i32,
            size: out.len(),
        };
        let status = webp::WebPDecode(picture.as_ptr(), picture.len(), &mut config);
        webp::WebPFreeDecBuffer(&mut config.output);
        (status == ok).then_some(())
    }
}

fn blend(over: &[u8], under: &mut [u8]) {
    let pixels = over.as_chunks::<BYTES>().0;
    for (over, under) in pixels.iter().zip(under.as_chunks_mut::<BYTES>().0) {
        match over[3] {
            u8::MAX => *under = *over,
            0 => {}
            _ => *under = blended(*over, *under),
        }
    }
}

fn blended(over: [u8; BYTES], under: [u8; BYTES]) -> [u8; BYTES] {
    let alpha = u32::from(over[3]);
    let kept = u32::from(under[3]) * (255 - alpha);
    let kept = (((kept + 0x80) >> 8) + kept + 0x80) >> 8;
    let total = alpha + kept;
    let scale = (1 << 24) / total;
    let channel = |i: usize| {
        let sum = u32::from(over[i]) * alpha + u32::from(under[i]) * kept;
        ((sum * scale) >> 24) as u8
    };
    [channel(0), channel(1), channel(2), total as u8]
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::AnimationDecoder;

    use super::*;

    const W: u32 = 64;
    const H: u32 = 40;

    fn picture(w: u32, h: u32, seed: u32, alphas: &[u8], quality: f32) -> Vec<u8> {
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let alpha = alphas[((x / 7 + y / 5) as usize) % alphas.len()];
                [
                    (x * 4 + seed) as u8,
                    (y * 6) as u8,
                    (seed * 31) as u8,
                    alpha,
                ]
            })
            .collect();
        let mut encoded = std::ptr::null_mut();
        let bytes = unsafe {
            let (w, h, stride) = (w as i32, h as i32, (w * 4) as i32);
            let size = if quality > 0. {
                webp::WebPEncodeRGBA(pixels.as_ptr(), w, h, stride, quality, &mut encoded)
            } else {
                webp::WebPEncodeLosslessRGBA(pixels.as_ptr(), w, h, stride, &mut encoded)
            };
            let bytes = std::slice::from_raw_parts(encoded, size).to_vec();
            webp::WebPFree(encoded.cast());
            bytes
        };
        let mut chunks = &bytes[RIFF_HEADER as usize..];
        let mut kept = Vec::new();
        while chunks.len() >= CHUNK_HEADER {
            let size = u32::from_le_bytes(chunks[4..8].try_into().expect("four bytes"));
            let (chunk, rest) = chunks.split_at(CHUNK_HEADER + padded(size.into()) as usize);
            if !chunk.starts_with(b"VP8X") {
                kept.extend_from_slice(chunk);
            }
            chunks = rest;
        }
        kept
    }

    fn animation(flags: u8, frames: &[(u32, u32, u32, u32, u8, Vec<u8>)]) -> Vec<u8> {
        let u24 = |value: u32| value.to_le_bytes()[..3].to_vec();
        let chunk = |kind: &[u8; 4], body: &[u8]| {
            let mut chunk = kind.to_vec();
            chunk.extend((body.len() as u32).to_le_bytes());
            chunk.extend(body);
            if body.len() % 2 == 1 {
                chunk.push(0);
            }
            chunk
        };
        let mut body = b"WEBP".to_vec();
        let header = [vec![flags | 2, 0, 0, 0], u24(W - 1), u24(H - 1)].concat();
        body.extend(chunk(b"VP8X", &header));
        body.extend(chunk(b"ANIM", &[9, 9, 9, 9, 0, 0]));
        for (i, (x, y, w, h, how, picture)) in frames.iter().enumerate() {
            let mut frame = [u24(x / 2), u24(y / 2), u24(w - 1), u24(h - 1)].concat();
            frame.extend(u24(40 + i as u32));
            frame.push(*how);
            frame.extend(picture);
            body.extend(chunk(b"ANMF", &frame));
        }
        chunk(b"RIFF", &body)
    }

    #[test]
    fn frames_match_the_image_crate() {
        let some = [255, 255, 0, 120, 30];
        let files = [
            (0, vec![255], 80.),
            (HAS_ALPHA, some.to_vec(), 80.),
            (HAS_ALPHA, some.to_vec(), 0.),
            (0, vec![255], 0.),
        ];
        for (flags, alphas, quality) in files {
            let part = |w, h, seed| picture(w, h, seed, &alphas, quality);
            let bytes = animation(
                flags,
                &[
                    (0, 0, W, H, 2, part(W, H, 1)),
                    (8, 6, 30, 20, 0, part(30, 20, 2)),
                    (0, 0, W, H, 0, part(W, H, 3)),
                    (34, 20, 30, 20, 0, part(30, 20, 4)),
                    (2, 2, 11, 9, 2, part(11, 9, 5)),
                ],
            );
            let expected = WebPDecoder::new(Cursor::new(bytes.clone()))
                .expect("a WebP")
                .into_frames();
            let ours = WebPFrames::open(Cursor::new(bytes)).expect("an animation");
            let (mut count, mut furthest) = (0, 0);
            for (ours, expected) in ours.zip(expected) {
                let (ours, expected) = (ours.expect("a frame"), expected.expect("a frame"));
                assert_eq!(ours.delay(), expected.delay());
                let pairs = ours.buffer().iter().zip(expected.buffer().iter());
                furthest = pairs.map(|(a, b)| a.abs_diff(*b)).fold(furthest, u8::max);
                count += 1;
            }
            assert_eq!(count, 5);
            assert!(furthest <= 1, "{flags} {quality}: {furthest}");
        }
    }

    #[test]
    fn a_disposed_frame_is_cleared_before_the_next() {
        let part = |w, h, seed| picture(w, h, seed, &[255], 0.);
        let frames = |how| {
            let parts = [
                (0, 0, W, H, 2, part(W, H, 1)),
                (34, 20, 30, 20, how, part(30, 20, 2)),
                (2, 2, 11, 9, 0, part(11, 9, 3)),
            ];
            let bytes = animation(HAS_ALPHA, &parts);
            WebPFrames::open(Cursor::new(bytes))
                .expect("an animation")
                .map(|frame| frame.expect("a frame").into_buffer())
                .collect::<Vec<_>>()
        };
        for how in [0, 2] {
            let (kept, disposed) = (frames(how), frames(how | IS_DISPOSED));
            assert_eq!(kept.len(), 3);
            assert_eq!(kept[..2], disposed[..2]);
            for (x, y, pixel) in disposed[2].enumerate_pixels() {
                let expected = if x >= 34 && y >= 20 {
                    [0; BYTES]
                } else {
                    kept[2].get_pixel(x, y).0
                };
                assert_eq!(pixel.0, expected, "{x} {y}");
            }
        }
    }

    #[test]
    fn stills_match_the_image_crate_to_the_byte() {
        let riff = |chunks: &[u8]| {
            let mut file = b"RIFF".to_vec();
            file.extend((chunks.len() as u32 + 4).to_le_bytes());
            file.extend(b"WEBP");
            file.extend(chunks);
            file
        };
        for (w, h) in [(1, 1), (2, 3), (17, 16), (33, 47), (200, 121)] {
            for (seed, quality) in [(1, 0.), (2, 5.), (3, 50.), (4, 80.), (5, 100.)] {
                let bytes = riff(&picture(w, h, seed, &[255], quality));
                let expected = image::load_from_memory(&bytes).expect("a WebP");
                let ours = still(&bytes, drop).expect("a still");
                assert_eq!(ours.image, expected, "{w}x{h} {quality}");
                assert!(still(&bytes[..bytes.len() / 2], drop).is_none());
            }
            let bytes = riff(&picture(w, h, 6, &[255, 0, 120], 0.));
            let expected = image::load_from_memory(&bytes).expect("a WebP");
            assert_eq!(still(&bytes, drop).expect("a still").image, expected);
        }
        assert!(still(b"RIFF", drop).is_none());
        assert!(
            still(
                &animation(0, &[(0, 0, W, H, 2, picture(W, H, 1, &[255], 80.))]),
                drop
            )
            .is_none()
        );
    }

    #[test]
    fn a_cut_file_ends_early() {
        let part = |seed| picture(W, H, seed, &[255], 80.);
        let frames = [(0, 0, W, H, 2, part(1)), (0, 0, W, H, 2, part(2))];
        let mut bytes = animation(0, &frames);
        bytes.truncate(bytes.len() - 9);
        let frames = WebPFrames::open(Cursor::new(bytes)).expect("an animation");
        assert_eq!(frames.count(), 1);
    }
}
