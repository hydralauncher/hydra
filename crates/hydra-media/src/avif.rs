//! AVIF stills decoded as Chromium decodes them: dav1d for the AV1 frame
//! (the `image` crate's own decoder, already in the tree), then libavif's
//! YUV to RGB through libyuv (`avifImageYUVToRGB` with
//! `AVIF_CHROMA_UPSAMPLING_AUTOMATIC`): the chroma planes upsampled
//! bilinearly (`I420ToARGBMatrixFilter` / `I422ToARGBMatrixFilter`,
//! `kFilterBilinear`), each pixel through libyuv's fixed-point constants.
//! The `image` crate's converter repeats chroma samples and maps SMPTE 170M
//! to the SMPTE 240M matrix, so its pictures differed from Chromium's on
//! every edge (mean channel delta 2.97, max 126, on Unsplash's AVIF).
//!
//! Only 8-bit pictures; anything else (10 / 12 bit, a matrix libyuv has no
//! constants for) returns None and the `image` crate decodes it.

use std::io::Cursor;

/// libyuv's `YuvConstants` for 8 bit: `UB VR UG VG` and `YG YB`
/// (`row_common.cc`, without `LIBYUV_UNLIMITED_DATA`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Constants {
    ub: i32,
    vr: i32,
    ug: i32,
    vg: i32,
    yg: i32,
    yb: i32,
}

/// kYuvI601Constants: BT.601, limited range.
const I601: Constants = Constants {
    ub: 128,
    vr: 102,
    ug: 25,
    vg: 52,
    yg: 18997,
    yb: -1160,
};
/// kYuvJPEGConstants: BT.601, full range.
const JPEG: Constants = Constants {
    ub: 113,
    vr: 90,
    ug: 22,
    vg: 46,
    yg: 16320,
    yb: 32,
};
/// kYuvH709Constants: BT.709, limited range.
const H709: Constants = Constants {
    ub: 128,
    vr: 115,
    ug: 14,
    vg: 34,
    yg: 18997,
    yb: -1160,
};
/// kYuvF709Constants: BT.709, full range.
const F709: Constants = Constants {
    ub: 119,
    vr: 101,
    ug: 12,
    vg: 30,
    yg: 16320,
    yb: 32,
};
/// kYuv2020Constants: BT.2020, limited range.
const U2020: Constants = Constants {
    ub: 128,
    vr: 103,
    ug: 11,
    vg: 40,
    yg: 19003,
    yb: -1160,
};
/// kYuvV2020Constants: BT.2020, full range.
const V2020: Constants = Constants {
    ub: 120,
    vr: 94,
    ug: 11,
    vg: 37,
    yg: 16320,
    yb: 32,
};

/// libavif's choice of libyuv constants for an 8-bit picture
/// (`avifImageYUVToRGBLibYUV8bpc`): the CICP matrix (BT.709, BT.470BG /
/// BT.601 / unspecified, BT.2020 NCL) and the range.
fn constants(matrix: u8, full_range: bool) -> Option<Constants> {
    Some(match (matrix, full_range) {
        (1, false) => H709,
        (1, true) => F709,
        (2 | 5 | 6, false) => I601,
        (2 | 5 | 6, true) => JPEG,
        (9, false) => U2020,
        (9, true) => V2020,
        _ => return None,
    })
}

fn clamp(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// libyuv's `YuvPixel`: one pixel, 6-bit fixed point.
fn yuv_pixel(y: u8, u: u8, v: u8, k: &Constants) -> [u8; 3] {
    let bb = k.ub * 128 - k.yb;
    let bg = k.ug * 128 + k.vg * 128 + k.yb;
    let br = k.vr * 128 - k.yb;
    let y1 = ((u32::from(y) * 0x0101 * k.yg as u32) >> 16) as i32;
    let (u, v) = (i32::from(u), i32::from(v));
    let b = clamp((y1 + u * k.ub - bb) >> 6);
    let g = clamp((y1 - (u * k.ug + v * k.vg) + bg) >> 6);
    let r = clamp((y1 + v * k.vr - br) >> 6);
    [r, g, b]
}

/// libyuv's `ScaleRowUp2_Linear_Any_C`: one chroma row to `width`
/// samples (centre-sited, 3:1 between neighbours, the edges copied).
fn up2_linear(src: &[u8], width: usize, out: &mut [u8]) {
    out[0] = src[0];
    let work = (width.saturating_sub(1)) & !1;
    for x in 0..work / 2 {
        let (a, b) = (u32::from(src[x]), u32::from(src[x + 1]));
        out[2 * x + 1] = ((a * 3 + b + 2) >> 2) as u8;
        out[2 * x + 2] = ((a + b * 3 + 2) >> 2) as u8;
    }
    if width.is_multiple_of(2) {
        out[width - 1] = src[(width - 1) / 2];
    }
}

/// libyuv's `ScaleRowUp2_Bilinear_Any_C`: two chroma rows (`s` nearer the
/// first output row) to two rows of `width` samples (9:3:3:1).
fn up2_bilinear(s: &[u8], t: &[u8], width: usize, d: &mut [u8], e: &mut [u8]) {
    let (s0, t0) = (u32::from(s[0]), u32::from(t[0]));
    d[0] = ((3 * s0 + t0 + 2) >> 2) as u8;
    e[0] = ((s0 + 3 * t0 + 2) >> 2) as u8;
    let work = (width.saturating_sub(1)) & !1;
    for x in 0..work / 2 {
        let (a, b) = (u32::from(s[x]), u32::from(s[x + 1]));
        let (c, f) = (u32::from(t[x]), u32::from(t[x + 1]));
        d[2 * x + 1] = ((a * 9 + b * 3 + c * 3 + f + 8) >> 4) as u8;
        d[2 * x + 2] = ((a * 3 + b * 9 + c + f * 3 + 8) >> 4) as u8;
        e[2 * x + 1] = ((a * 3 + b + c * 9 + f * 3 + 8) >> 4) as u8;
        e[2 * x + 2] = ((a + b * 3 + c * 3 + f * 9 + 8) >> 4) as u8;
    }
    if width.is_multiple_of(2) {
        let i = (width - 1) / 2;
        let (a, c) = (u32::from(s[i]), u32::from(t[i]));
        d[width - 1] = ((3 * a + c + 2) >> 2) as u8;
        e[width - 1] = ((a + 3 * c + 2) >> 2) as u8;
    }
}

/// The YUV planes of an 8-bit picture, borrowed.
struct Planes<'a> {
    y: &'a [u8],
    y_stride: usize,
    u: &'a [u8],
    v: &'a [u8],
    uv_stride: usize,
    width: usize,
    height: usize,
}

fn row<'a>(plane: &'a [u8], stride: usize, index: usize) -> &'a [u8] {
    &plane[index * stride..]
}

/// `I444ToARGBRow` for one output row.
fn convert_row(y: &[u8], u: &[u8], v: &[u8], k: &Constants, out: &mut [u8]) {
    for x in 0..out.len() / 4 {
        let [r, g, b] = yuv_pixel(y[x], u[x], v[x], k);
        out[x * 4..x * 4 + 4].copy_from_slice(&[r, g, b, 255]);
    }
}

/// `I420ToARGBMatrixFilter(.., kFilterBilinear)`
fn i420(p: &Planes, k: &Constants, out: &mut [u8]) {
    let (w, h) = (p.width, p.height);
    let mut u1 = vec![0u8; w];
    let mut u2 = vec![0u8; w];
    let mut v1 = vec![0u8; w];
    let mut v2 = vec![0u8; w];
    let line = w * 4;
    // the first row: chroma row 0 alone
    let (u0, v0) = (row(p.u, p.uv_stride, 0), row(p.v, p.uv_stride, 0));
    up2_bilinear(u0, u0, w, &mut u1, &mut u2);
    up2_bilinear(v0, v0, w, &mut v1, &mut v2);
    convert_row(row(p.y, p.y_stride, 0), &u1, &v1, k, &mut out[..line]);
    let mut y = 1;
    let mut c = 0;
    while y + 1 < h {
        let (us, ut) = (row(p.u, p.uv_stride, c), row(p.u, p.uv_stride, c + 1));
        let (vs, vt) = (row(p.v, p.uv_stride, c), row(p.v, p.uv_stride, c + 1));
        up2_bilinear(us, ut, w, &mut u1, &mut u2);
        up2_bilinear(vs, vt, w, &mut v1, &mut v2);
        convert_row(
            row(p.y, p.y_stride, y),
            &u1,
            &v1,
            k,
            &mut out[y * line..(y + 1) * line],
        );
        convert_row(
            row(p.y, p.y_stride, y + 1),
            &u2,
            &v2,
            k,
            &mut out[(y + 1) * line..(y + 2) * line],
        );
        y += 2;
        c += 1;
    }
    // an even height: the last row from the last chroma row alone
    if y < h {
        let (ul, vl) = (row(p.u, p.uv_stride, c), row(p.v, p.uv_stride, c));
        up2_bilinear(ul, ul, w, &mut u1, &mut u2);
        up2_bilinear(vl, vl, w, &mut v1, &mut v2);
        convert_row(
            row(p.y, p.y_stride, y),
            &u1,
            &v1,
            k,
            &mut out[y * line..(y + 1) * line],
        );
    }
}

/// `I422ToARGBMatrixFilter(.., kFilterBilinear)`: horizontal only.
fn i422(p: &Planes, k: &Constants, out: &mut [u8]) {
    let w = p.width;
    let mut u = vec![0u8; w];
    let mut v = vec![0u8; w];
    for y in 0..p.height {
        up2_linear(row(p.u, p.uv_stride, y), w, &mut u);
        up2_linear(row(p.v, p.uv_stride, y), w, &mut v);
        convert_row(
            row(p.y, p.y_stride, y),
            &u,
            &v,
            k,
            &mut out[y * w * 4..(y + 1) * w * 4],
        );
    }
}

/// `I444ToARGBMatrix`
fn i444(p: &Planes, k: &Constants, out: &mut [u8]) {
    let w = p.width;
    for y in 0..p.height {
        convert_row(
            row(p.y, p.y_stride, y),
            row(p.u, p.uv_stride, y),
            row(p.v, p.uv_stride, y),
            k,
            &mut out[y * w * 4..(y + 1) * w * 4],
        );
    }
}

/// `I400ToARGBMatrix`: grey, chroma at 128.
fn i400(p: &Planes, k: &Constants, out: &mut [u8]) {
    let w = p.width;
    for y in 0..p.height {
        let src = row(p.y, p.y_stride, y);
        for x in 0..w {
            let [r, g, b] = yuv_pixel(src[x], 128, 128, k);
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
}

/// mp4parse's `NclxColourInformation` (`#[repr(C)]`, fields private).
#[repr(C)]
struct Nclx {
    colour_primaries: u8,
    transfer_characteristics: u8,
    matrix_coefficients: u8,
    full_range_flag: bool,
}

fn decode_av1(data: &[u8]) -> Option<dav1d::Picture> {
    let mut decoder = dav1d::Decoder::new().ok()?;
    decoder.send_data(data.to_vec(), None, None, None).ok()?;
    loop {
        match decoder.get_picture() {
            Ok(picture) => return Some(picture),
            Err(dav1d::Error::Again) => match decoder.send_pending_data() {
                Ok(()) | Err(dav1d::Error::Again) => {}
                Err(_) => {
                    let _ = decoder.flush();
                    return decoder.get_picture().ok();
                }
            },
            Err(_) => return None,
        }
    }
}

/// A decoded AVIF still and its embedded ICC profile, if any.
pub struct Decoded {
    pub image: image::RgbaImage,
    pub icc: Option<Vec<u8>>,
    /// The CICP matrix and full-range flag the conversion used.
    pub matrix: (u8, bool),
}

/// An AVIF still (major brand `avif`), decoded as Chromium decodes it;
/// None for anything this path doesn't cover.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    use dav1d::{PixelLayout, PlanarImageComponent as C};
    let ctx =
        mp4parse::read_avif(&mut Cursor::new(bytes), mp4parse::ParseStrictness::Normal).ok()?;
    let picture = decode_av1(ctx.primary_item_coded_data()?)?;
    if picture.bit_depth() != 8 {
        return None;
    }
    // the container's nclx wins over the sequence header's CICP (libavif)
    let nclx = ctx
        .nclx_colour_information_ptr()
        .and_then(Result::ok)
        .map(|ptr| {
            // SAFETY: mp4parse hands out a pointer into the context, which lives
            // for this function; the struct is #[repr(C)] with the layout above.
            let nclx = unsafe { &*(ptr as *const Nclx) };
            (nclx.matrix_coefficients, nclx.full_range_flag)
        });
    let (matrix, full_range) = nclx.unwrap_or_else(|| {
        use dav1d::pixel::MatrixCoefficients as M;
        // the CICP values (dav1d folds BT.470BG and BT.601 into one)
        let matrix = match picture.matrix_coefficients() {
            M::BT709 => 1,
            M::Unspecified => 2,
            M::BT470BG => 6,
            M::BT2020NonConstantLuminance => 9,
            _ => 255,
        };
        (
            matrix,
            picture.color_range() == dav1d::pixel::YUVRange::Full,
        )
    });
    let k = constants(matrix, full_range)?;
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let layout = picture.pixel_layout();
    let y_plane = picture.plane(C::Y);
    let (u_plane, v_plane) = if layout == PixelLayout::I400 {
        (y_plane.clone(), y_plane.clone())
    } else {
        (picture.plane(C::U), picture.plane(C::V))
    };
    let planes = Planes {
        y: y_plane.as_ref(),
        y_stride: picture.stride(C::Y) as usize,
        u: u_plane.as_ref(),
        v: v_plane.as_ref(),
        uv_stride: if layout == PixelLayout::I400 {
            0
        } else {
            picture.stride(C::U) as usize
        },
        width,
        height,
    };
    let mut out = vec![0u8; width * height * 4];
    match layout {
        PixelLayout::I420 => i420(&planes, &k, &mut out),
        PixelLayout::I422 => i422(&planes, &k, &mut out),
        PixelLayout::I444 => i444(&planes, &k, &mut out),
        PixelLayout::I400 => i400(&planes, &k, &mut out),
    }
    // the alpha item: its luma plane, full range as stored
    if let Some(alpha) = ctx.alpha_item_coded_data().filter(|a| !a.is_empty()) {
        let alpha = decode_av1(alpha)?;
        if alpha.bit_depth() != 8
            || alpha.width() as usize != width
            || alpha.height() as usize != height
        {
            return None;
        }
        let plane = alpha.plane(C::Y);
        let stride = alpha.stride(C::Y) as usize;
        let limited = alpha.color_range() == dav1d::pixel::YUVRange::Limited;
        for y in 0..height {
            for x in 0..width {
                let a = plane[y * stride + x];
                // avifLimitedToFullY
                out[(y * width + x) * 4 + 3] = if limited {
                    clamp(((i32::from(a) - 16) * 255 + 109) / 219)
                } else {
                    a
                };
            }
        }
    }
    let icc = ctx
        .icc_colour_information()
        .and_then(Result::ok)
        .map(<[u8]>::to_vec);
    Some(Decoded {
        image: image::RgbaImage::from_raw(width as u32, height as u32, out)?,
        icc,
        matrix: (matrix, full_range),
    })
}

/// An AVIF still: an ISO BMFF `ftyp` whose major brand is `avif`.
pub fn is_avif_still(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"avif"
}
