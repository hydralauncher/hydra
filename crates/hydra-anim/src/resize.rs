use image::imageops::FilterType;
use image::{
    DynamicImage, GenericImageView, ImageBuffer, Luma, LumaA, Pixel, Primitive, Rgb, RgbImage,
    Rgba, RgbaImage,
};

const TRIANGLE_SUPPORT: f32 = 1.0;
const CATMULL_ROM_SUPPORT: f32 = 2.0;
const LANCZOS_SUPPORT: f32 = 3.0;
const LANES: usize = 4;
const GROUP: usize = 2;
#[cfg(target_arch = "x86_64")]
const PAIR: usize = 2;

pub fn resize_exact(image: &DynamicImage, w: u32, h: u32, filter: FilterType) -> DynamicImage {
    region(image, (w, h), (0, 0, w, h), filter)
}

pub fn resize(image: &DynamicImage, w: u32, h: u32, filter: FilterType) -> DynamicImage {
    if (w, h) == image.dimensions() {
        return image.clone();
    }
    let (w, h) = fitted(image.dimensions(), (w, h), f64::min);
    resize_exact(image, w, h, filter)
}

pub fn resize_to_fill(image: &DynamicImage, w: u32, h: u32, filter: FilterType) -> DynamicImage {
    let (fw, fh) = fitted(image.dimensions(), (w, h), f64::max);
    let wide = u64::from(fw) * u64::from(h);
    let tall = u64::from(w) * u64::from(fh);
    let (x, y) = if tall > wide {
        (0, (fh - h) / 2)
    } else {
        ((fw - w) / 2, 0)
    };
    region(
        image,
        (fw, fh),
        (x, y, w.min(fw - x), h.min(fh - y)),
        filter,
    )
}

pub fn resize_rgba(image: &RgbaImage, w: u32, h: u32, filter: FilterType) -> RgbaImage {
    resize_buffer::<Rgba<u8>, 4>(image, w, h, filter)
}

pub fn resize_rgb(image: &RgbImage, w: u32, h: u32, filter: FilterType) -> RgbImage {
    resize_buffer::<Rgb<u8>, 3>(image, w, h, filter)
}

fn resize_buffer<P: Pixel<Subpixel: Level> + 'static, const CHANNELS: usize>(
    image: &Pixels<P>,
    w: u32,
    h: u32,
    filter: FilterType,
) -> Pixels<P> {
    let to = (w, h);
    if to == image.dimensions() {
        return image.clone();
    }
    kernel(filter)
        .filter(|_| !is_empty(image.dimensions()) && !is_empty(to))
        .and_then(|kernel| sampled::<P, CHANNELS>(image, to, (0, 0, w, h), kernel))
        .unwrap_or_else(|| image::imageops::resize(image, w, h, filter))
}

fn is_empty((w, h): (u32, u32)) -> bool {
    w == 0 || h == 0
}

fn kernel(filter: FilterType) -> Option<Kernel> {
    match filter {
        FilterType::Triangle => Some((triangle, TRIANGLE_SUPPORT)),
        FilterType::CatmullRom => Some((catmull_rom, CATMULL_ROM_SUPPORT)),
        FilterType::Lanczos3 => Some((lanczos, LANCZOS_SUPPORT)),
        _ => None,
    }
}

fn fitted((w, h): (u32, u32), (nw, nh): (u32, u32), pick: fn(f64, f64) -> f64) -> (u32, u32) {
    let ratio = pick(
        f64::from(nw) / f64::from(w.max(1)),
        f64::from(nh) / f64::from(h.max(1)),
    );
    let side = |side: u32| ((f64::from(side) * ratio).round() as u32).max(1);
    (side(w), side(h))
}

pub(crate) fn region(
    image: &DynamicImage,
    to: (u32, u32),
    crop: (u32, u32, u32, u32),
    filter: FilterType,
) -> DynamicImage {
    let from = image.dimensions();
    let whole = crop == (0, 0, to.0, to.1);
    if from == to {
        return image.crop_imm(crop.0, crop.1, crop.2, crop.3);
    }
    if let Some(kernel) = kernel(filter)
        && !is_empty(from)
        && !is_empty((crop.2, crop.3))
    {
        let sampled = match image {
            DynamicImage::ImageRgb8(pixels) => {
                sampled::<Rgb<u8>, 3>(pixels, to, crop, kernel).map(DynamicImage::ImageRgb8)
            }
            DynamicImage::ImageRgba8(pixels) => {
                sampled::<Rgba<u8>, 4>(pixels, to, crop, kernel).map(DynamicImage::ImageRgba8)
            }
            DynamicImage::ImageLuma8(pixels) => {
                sampled::<Luma<u8>, 1>(pixels, to, crop, kernel).map(DynamicImage::ImageLuma8)
            }
            DynamicImage::ImageLumaA8(pixels) => {
                sampled::<LumaA<u8>, 2>(pixels, to, crop, kernel).map(DynamicImage::ImageLumaA8)
            }
            DynamicImage::ImageRgb16(pixels) => {
                sampled::<Rgb<u16>, 3>(pixels, to, crop, kernel).map(DynamicImage::ImageRgb16)
            }
            DynamicImage::ImageRgba16(pixels) => {
                sampled::<Rgba<u16>, 4>(pixels, to, crop, kernel).map(DynamicImage::ImageRgba16)
            }
            _ => None,
        };
        if let Some(sampled) = sampled {
            return sampled;
        }
    }
    let resized = image.resize_exact(to.0, to.1, filter);
    if whole {
        resized
    } else {
        resized.crop_imm(crop.0, crop.1, crop.2, crop.3)
    }
}

type Kernel = (fn(f32) -> f32, f32);
type Pixels<P> = ImageBuffer<P, Vec<<P as Pixel>::Subpixel>>;

trait Level: Primitive + Into<f32> {
    const MAX: f32;

    fn of(whole: i32) -> Self;

    #[cfg(target_arch = "x86_64")]
    unsafe fn pack(levels: std::arch::x86_64::__m256i) -> [Self; PAIR * LANES];

    #[inline(always)]
    fn nearest(value: f32) -> Self {
        let value = value.clamp(0.0, Self::MAX);
        let whole = value as i32;
        Self::of(whole + i32::from(value - whole as f32 >= 0.5))
    }
}

impl Level for u8 {
    const MAX: f32 = 255.0;

    #[inline(always)]
    fn of(whole: i32) -> u8 {
        whole as u8
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn pack(levels: std::arch::x86_64::__m256i) -> [u8; PAIR * LANES] {
        use std::arch::x86_64::{
            _mm_packs_epi32, _mm_packus_epi16, _mm_storel_epi64, _mm256_castsi256_si128,
            _mm256_extracti128_si256,
        };
        let mut bytes = [0; PAIR * LANES];
        let right = _mm256_extracti128_si256::<1>(levels);
        let levels = _mm_packs_epi32(_mm256_castsi256_si128(levels), right);
        let levels = _mm_packus_epi16(levels, levels);
        unsafe { _mm_storel_epi64(bytes.as_mut_ptr().cast(), levels) };
        bytes
    }
}

impl Level for u16 {
    const MAX: f32 = 65535.0;

    #[inline(always)]
    fn of(whole: i32) -> u16 {
        whole as u16
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn pack(levels: std::arch::x86_64::__m256i) -> [u16; PAIR * LANES] {
        use std::arch::x86_64::{
            _mm_packus_epi32, _mm_storeu_si128, _mm256_castsi256_si128, _mm256_extracti128_si256,
        };
        let mut words = [0; PAIR * LANES];
        let right = _mm256_extracti128_si256::<1>(levels);
        let levels = _mm_packus_epi32(_mm256_castsi256_si128(levels), right);
        unsafe { _mm_storeu_si128(words.as_mut_ptr().cast(), levels) };
        words
    }
}

fn triangle(x: f32) -> f32 {
    if x.abs() < 1.0 { 1.0 - x.abs() } else { 0.0 }
}

fn catmull_rom(x: f32) -> f32 {
    let (b, c) = (0.0f32, 0.5f32);
    let a = x.abs();
    let k = if a < 1.0 {
        (12.0 - 9.0 * b - 6.0 * c) * a.powi(3)
            + (-18.0 + 12.0 * b + 6.0 * c) * a.powi(2)
            + (6.0 - 2.0 * b)
    } else if a < 2.0 {
        (-b - 6.0 * c) * a.powi(3)
            + (6.0 * b + 30.0 * c) * a.powi(2)
            + (-12.0 * b - 48.0 * c) * a
            + (8.0 * b + 24.0 * c)
    } else {
        0.0
    };
    k / 6.0
}

fn lanczos(x: f32) -> f32 {
    let sinc = |t: f32| {
        let a = t * std::f32::consts::PI;
        if t == 0.0 { 1.0 } else { a.sin() / a }
    };
    if x.abs() < LANCZOS_SUPPORT {
        sinc(x) * sinc(x / LANCZOS_SUPPORT)
    } else {
        0.0
    }
}

struct Taps {
    first: usize,
    start: usize,
    end: usize,
}

struct Axis {
    taps: Vec<Taps>,
    weights: Vec<f32>,
}

impl Axis {
    fn new(from: u32, to: u32, skip: u32, take: u32, (kernel, support): Kernel) -> Self {
        let ratio = from as f32 / to as f32;
        let sratio = if ratio < 1.0 { 1.0 } else { ratio };
        let src_support = support * sratio;
        let mut weights = Vec::new();
        let taps = (skip..skip + take)
            .map(|out| {
                let center = (out as f32 + 0.5) * ratio;
                let first = ((center - src_support).floor() as i64).clamp(0, i64::from(from) - 1);
                let last = ((center + src_support).ceil() as i64).clamp(first + 1, i64::from(from));
                let center = center - 0.5;
                let start = weights.len();
                let mut sum = 0.0;
                for i in first as u32..last as u32 {
                    let weight = kernel((i as f32 - center) / sratio);
                    weights.push(weight);
                    sum += weight;
                }
                for weight in &mut weights[start..] {
                    *weight /= sum;
                }
                Taps {
                    first: first as usize,
                    start,
                    end: weights.len(),
                }
            })
            .collect();
        Axis { taps, weights }
    }

    fn evened(self, from: u32) -> Evened {
        let span = self.taps.iter().map(|taps| taps.end - taps.start).max();
        let span = span.unwrap_or(1);
        let mut weights = vec![0.0; span * self.taps.len()];
        let firsts = self.iter().zip(weights.chunks_exact_mut(span));
        let firsts = firsts
            .map(|((first, given), weights)| {
                let start = first.min(from as usize - span);
                weights[first - start..][..given.len()].copy_from_slice(given);
                start
            })
            .collect();
        Evened {
            firsts,
            weights,
            span,
        }
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &[f32])> {
        self.taps
            .iter()
            .map(|taps| (taps.first, &self.weights[taps.start..taps.end]))
    }
}

struct Evened {
    firsts: Vec<usize>,
    weights: Vec<f32>,
    span: usize,
}

fn sampled<P: Pixel<Subpixel: Level>, const CHANNELS: usize>(
    image: &Pixels<P>,
    to: (u32, u32),
    (x, y, w, h): (u32, u32, u32, u32),
    kernel: Kernel,
) -> Option<Pixels<P>> {
    let columns = Axis::new(image.width(), to.0, x, w, kernel).evened(image.width());
    let rows = Axis::new(image.height(), to.1, y, h, kernel);
    let stride = image.width() as usize * CHANNELS;
    let mut out = vec![P::Subpixel::of(0); w as usize * h as usize * CHANNELS];
    sample::<_, CHANNELS>(image.as_raw(), stride, &columns, &rows, &mut out);
    let mut out = Pixels::<P>::from_raw(w, h, out)?;
    out.set_color_space(image.color_space()).ok()?;
    Some(out)
}

fn sample<L: Level, const CHANNELS: usize>(
    source: &[L],
    stride: usize,
    columns: &Evened,
    rows: &Axis,
    out: &mut [L],
) {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        return unsafe { sample_avx2::<L, CHANNELS>(source, stride, columns, rows, out) };
    }
    sample_rows::<L, CHANNELS>(source, stride, columns, rows, out, |line, out| {
        across(line, &columns.firsts, &columns.weights, out)
    });
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sample_avx2<L: Level, const CHANNELS: usize>(
    source: &[L],
    stride: usize,
    columns: &Evened,
    rows: &Axis,
    out: &mut [L],
) {
    let pairs = columns.weights.chunks_exact(columns.span * PAIR);
    let pairs: Vec<_> = pairs
        .flat_map(|pair| {
            let (left, right) = pair.split_at(columns.span);
            let lanes = |weights: [f32; PAIR]| std::array::from_fn(|lane| weights[lane / LANES]);
            left.iter()
                .zip(right)
                .map(move |(&left, &right)| lanes([left, right]))
        })
        .collect();
    sample_rows::<L, CHANNELS>(source, stride, columns, rows, out, |line, out| unsafe {
        across_avx2::<L, CHANNELS>(line, columns, &pairs, out)
    });
}

#[inline(always)]
fn sample_rows<L: Level, const CHANNELS: usize>(
    source: &[L],
    stride: usize,
    columns: &Evened,
    rows: &Axis,
    out: &mut [L],
    across: impl Fn(&[f32], &mut [[L; CHANNELS]]),
) {
    let mut line = vec![0f32; stride + LANES];
    let out_stride = columns.firsts.len() * CHANNELS;
    let skipped = columns
        .firsts
        .iter()
        .min()
        .map_or(0, |first| first * CHANNELS);
    let reach = columns
        .firsts
        .iter()
        .max()
        .map_or(0, |first| first + columns.span);
    let used = reach * CHANNELS;
    for ((first, weights), out) in rows.iter().zip(out.chunks_exact_mut(out_stride)) {
        line.fill(0.0);
        let (groups, rest) = weights.as_chunks::<GROUP>();
        let pixels = |row: usize| &source[(first + row) * stride..][skipped..used];
        let sums = &mut line[skipped..used];
        for (i, weights) in groups.iter().enumerate() {
            let row = i * GROUP;
            add_rows(sums, std::array::from_fn(|i| pixels(row + i)), *weights);
        }
        let done = groups.len() * GROUP;
        for (i, &weight) in rest.iter().enumerate() {
            add_rows(sums, [pixels(done + i)], [weight]);
        }
        across(&line, out.as_chunks_mut::<CHANNELS>().0);
    }
}

#[inline(always)]
fn add_rows<L: Level, const ROWS: usize>(
    sums: &mut [f32],
    rows: [&[L]; ROWS],
    weights: [f32; ROWS],
) {
    let rows = rows.map(|row| &row[..sums.len()]);
    for (i, sum) in sums.iter_mut().enumerate() {
        for (row, weight) in rows.iter().zip(weights) {
            *sum += row[i].into() * weight;
        }
    }
}

#[inline(always)]
fn across<L: Level, const CHANNELS: usize>(
    line: &[f32],
    firsts: &[usize],
    weights: &[f32],
    out: &mut [[L; CHANNELS]],
) {
    let span = weights.len() / firsts.len().max(1);
    let weights = weights.chunks_exact(span.max(1));
    for ((first, weights), out) in firsts.iter().zip(weights).zip(out) {
        let pixels = &line[first * CHANNELS..];
        let mut sum = [0f32; LANES];
        for (i, &weight) in weights.iter().enumerate() {
            let pixel = &pixels[i * CHANNELS..][..LANES];
            for lane in 0..LANES {
                sum[lane] += pixel[lane] * weight;
            }
        }
        out.copy_from_slice(&sum.map(L::nearest)[..CHANNELS]);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn across_avx2<L: Level, const CHANNELS: usize>(
    line: &[f32],
    columns: &Evened,
    pairs: &[[f32; PAIR * LANES]],
    out: &mut [[L; CHANNELS]],
) {
    use std::arch::x86_64::{
        _CMP_GE_OQ, _mm256_add_ps, _mm256_castps_si256, _mm256_cmp_ps, _mm256_cvtepi32_ps,
        _mm256_cvttps_epi32, _mm256_loadu_ps, _mm256_loadu2_m128, _mm256_max_ps, _mm256_min_ps,
        _mm256_mul_ps, _mm256_set1_ps, _mm256_setzero_ps, _mm256_sub_epi32, _mm256_sub_ps,
    };
    let span = columns.span;
    let end = columns
        .firsts
        .iter()
        .max()
        .map_or(0, |first| first + span - 1);
    assert!(end * CHANNELS + LANES <= line.len());
    let (firsts, odd) = columns.firsts.as_chunks::<PAIR>();
    let (out, last) = out.as_chunks_mut::<PAIR>();
    for ((firsts, weights), out) in firsts.iter().zip(pairs.chunks_exact(span)).zip(out) {
        let levels = unsafe {
            let [left, right] = firsts.map(|first| line.as_ptr().add(first * CHANNELS));
            let mut sum = _mm256_setzero_ps();
            for (i, weights) in weights.iter().enumerate() {
                let pixels = _mm256_loadu2_m128(right.add(i * CHANNELS), left.add(i * CHANNELS));
                let weights = _mm256_loadu_ps(weights.as_ptr());
                sum = _mm256_add_ps(sum, _mm256_mul_ps(pixels, weights));
            }
            let value = _mm256_max_ps(sum, _mm256_setzero_ps());
            let value = _mm256_min_ps(value, _mm256_set1_ps(L::MAX));
            let whole = _mm256_cvttps_epi32(value);
            let rest = _mm256_sub_ps(value, _mm256_cvtepi32_ps(whole));
            let up = _mm256_cmp_ps::<_CMP_GE_OQ>(rest, _mm256_set1_ps(0.5));
            L::pack(_mm256_sub_epi32(whole, _mm256_castps_si256(up)))
        };
        for (out, level) in out.iter_mut().zip(levels.as_chunks::<LANES>().0) {
            out.copy_from_slice(&level[..CHANNELS]);
        }
    }
    let weights = &columns.weights[columns.weights.len() - odd.len() * span..];
    across(line, odd, weights, last);
}

pub(crate) fn thumbnail(image: &image::RgbaImage, w: u32, h: u32) -> Option<image::RgbaImage> {
    let cells = |from: u32, to: u32| {
        let ratio = from as f32 / to as f32;
        (0..to)
            .map(|out| {
                let start = out as f32 * ratio;
                let end = start + ratio;
                let start = (start.ceil() as u32).clamp(0, from - 1);
                let end = (end.ceil() as u32).clamp(start, from);
                (end > start).then_some((start as usize, end as usize))
            })
            .collect::<Option<Vec<_>>>()
    };
    let (sw, sh) = image.dimensions();
    if [sw, sh, w, h].contains(&0) {
        return None;
    }
    let (columns, rows) = (cells(sw, w)?, cells(sh, h)?);
    let source = image.as_raw().as_chunks::<LANES>().0;
    let mut out = vec![0; w as usize * h as usize * LANES];
    let mut sums = vec![[0u32; LANES]; w as usize];
    let out_rows = out.as_chunks_mut::<LANES>().0.chunks_exact_mut(w as usize);
    for (&(top, bottom), out) in rows.iter().zip(out_rows) {
        sums.fill([0; LANES]);
        for row in source[top * sw as usize..bottom * sw as usize].chunks_exact(sw as usize) {
            for (sum, &(left, right)) in sums.iter_mut().zip(&columns) {
                for pixel in &row[left..right] {
                    for lane in 0..LANES {
                        sum[lane] += u32::from(pixel[lane]);
                    }
                }
            }
        }
        for ((sum, &(left, right)), out) in sums.iter().zip(&columns).zip(out) {
            let count = ((right - left) * (bottom - top)) as u32;
            *out = sum.map(|sum| ((sum + count / 2) / count) as u8);
        }
    }
    let mut out = image::RgbaImage::from_raw(w, h, out)?;
    out.set_color_space(image.color_space()).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32, channels: u32) -> Vec<u8> {
        let mut state = 0x2545_f491u32;
        (0..w * h * channels)
            .map(|i| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                match (i / 97) % 4 {
                    0 => state as u8,
                    1 => 255,
                    2 => 0,
                    _ => (i / 5) as u8,
                }
            })
            .collect()
    }

    fn pictures(w: u32, h: u32) -> [DynamicImage; 6] {
        [
            DynamicImage::ImageRgb8(
                image::RgbImage::from_raw(w, h, noise(w, h, 3)).expect("same size"),
            ),
            DynamicImage::ImageRgba8(
                image::RgbaImage::from_raw(w, h, noise(w, h, 4)).expect("same size"),
            ),
            DynamicImage::ImageLuma8(
                image::GrayImage::from_raw(w, h, noise(w, h, 1)).expect("same size"),
            ),
            DynamicImage::ImageLumaA8(
                image::GrayAlphaImage::from_raw(w, h, noise(w, h, 2)).expect("same size"),
            ),
            DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(w, h, |x, y| {
                image::Rgb([x as u16 * 257, y as u16 * 101, (x * y) as u16])
            })),
            DynamicImage::ImageRgba16(image::ImageBuffer::from_fn(w, h, |x, y| {
                let noise = (x * 7919 + y * 104_729) ^ (x * y * 31);
                image::Rgba([
                    noise as u16,
                    (noise >> 3) as u16,
                    u16::MAX,
                    (y * 977) as u16,
                ])
            })),
        ]
    }

    const SOURCES: [(u32, u32); 6] = [(1, 1), (7, 3), (64, 64), (160, 40), (231, 107), (61, 200)];
    const TARGETS: [(u32, u32); 9] = [
        (1, 1),
        (2, 5),
        (32, 32),
        (64, 64),
        (100, 25),
        (140, 35),
        (33, 180),
        (300, 90),
        (231, 107),
    ];

    #[test]
    fn matches_the_image_crate_to_the_byte() {
        for (w, h) in SOURCES {
            for image in pictures(w, h) {
                for (tw, th) in TARGETS {
                    for filter in [
                        FilterType::Triangle,
                        FilterType::CatmullRom,
                        FilterType::Lanczos3,
                        FilterType::Nearest,
                    ] {
                        let case = format!("{w}x{h} {:?} {tw}x{th} {filter:?}", image.color());
                        assert!(
                            resize_exact(&image, tw, th, filter)
                                == image.resize_exact(tw, th, filter),
                            "exact {case}"
                        );
                        assert!(
                            resize(&image, tw, th, filter) == image.resize(tw, th, filter),
                            "resize {case}"
                        );
                        assert!(
                            resize_to_fill(&image, tw, th, filter)
                                == image.resize_to_fill(tw, th, filter),
                            "fill {case}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn plain_buffers_match_the_image_crate_to_the_byte() {
        use image::imageops;
        for (w, h) in SOURCES {
            let [rgb, rgba, ..] = pictures(w, h);
            let (rgb, rgba) = (rgb.to_rgb8(), rgba.to_rgba8());
            for (tw, th) in TARGETS {
                for filter in [FilterType::Triangle, FilterType::Lanczos3] {
                    assert!(
                        resize_rgb(&rgb, tw, th, filter) == imageops::resize(&rgb, tw, th, filter)
                    );
                    assert!(
                        resize_rgba(&rgba, tw, th, filter)
                            == imageops::resize(&rgba, tw, th, filter)
                    );
                }
            }
        }
    }

    #[test]
    fn unbounded_sides_match_the_image_crate() {
        let [image, ..] = pictures(231, 107);
        for (w, h) in [(90, u32::MAX), (u32::MAX, 41)] {
            assert!(
                resize(&image, w, h, FilterType::CatmullRom)
                    == image.resize(w, h, FilterType::CatmullRom)
            );
        }
    }

    #[test]
    fn thumbnails_match_the_image_crate_to_the_byte() {
        for (w, h) in SOURCES {
            let [_, image, ..] = pictures(w, h);
            for (tw, th) in TARGETS {
                if let Some(ours) = thumbnail(&image.to_rgba8(), tw, th) {
                    assert!(
                        DynamicImage::ImageRgba8(ours) == image.thumbnail_exact(tw, th),
                        "{w}x{h} {tw}x{th}"
                    );
                }
            }
        }
    }
}
