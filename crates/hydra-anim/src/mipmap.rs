use std::borrow::Cow;

use image::RgbaImage;

const CHANNELS: usize = 4;

type Pixel = [u8; CHANNELS];
type Blend = [f64; CHANNELS];

pub struct Level<'a> {
    w: usize,
    h: usize,
    pixels: Cow<'a, [Pixel]>,
}

struct Spot {
    before: usize,
    after: usize,
    share: f64,
}

pub fn halve(source: &RgbaImage, times: u32) -> Level<'_> {
    let mut level = Level::of(source);
    for _ in 0..times {
        if level.is_one_pixel() {
            break;
        }
        level = level.half();
    }
    level
}

impl<'a> Level<'a> {
    fn of(image: &'a RgbaImage) -> Self {
        let pixels = image.as_raw().as_chunks::<CHANNELS>().0;
        let pixels = if pixels.iter().all(|pixel| pixel[3] == u8::MAX) {
            Cow::Borrowed(pixels)
        } else {
            pixels.iter().map(premultiplied).collect()
        };
        Level {
            w: image.width().max(1) as usize,
            h: image.height().max(1) as usize,
            pixels,
        }
    }

    pub fn width(&self) -> f64 {
        self.w as f64
    }

    pub fn height(&self) -> f64 {
        self.h as f64
    }

    pub fn is_one_pixel(&self) -> bool {
        self.w == 1 && self.h == 1
    }

    pub fn half(&self) -> Level<'static> {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            return unsafe { half_avx2(self) };
        }
        half(self)
    }

    pub fn sample(
        &self,
        xs: impl ExactSizeIterator<Item = f64>,
        ys: impl ExactSizeIterator<Item = f64>,
    ) -> RgbaImage {
        let (w, h) = (xs.len() as u32, ys.len() as u32);
        let mut out = RgbaImage::new(w, h);
        if w == 0 || h == 0 {
            return out;
        }
        let mut lines = self.lines(xs, ys);
        for (y, out) in out.chunks_exact_mut(w as usize * CHANNELS).enumerate() {
            finish(lines.line(y), out.as_chunks_mut::<CHANNELS>().0);
        }
        out
    }

    fn lines(&self, xs: impl Iterator<Item = f64>, ys: impl Iterator<Item = f64>) -> Lines<'_> {
        let xs = spots(xs, self.w);
        Lines {
            level: self,
            rows: [(None, blank(xs.len())), (None, blank(xs.len()))],
            blended: blank(xs.len()),
            ys: spots(ys, self.h),
            xs,
        }
    }

    fn row(&self, y: usize) -> &[Pixel] {
        &self.pixels[y * self.w..][..self.w]
    }
}

pub fn sample_between(
    (lower, lower_xs, lower_ys): (&Level, Vec<f64>, Vec<f64>),
    (upper, upper_xs, upper_ys): (&Level, Vec<f64>, Vec<f64>),
    share: f64,
) -> RgbaImage {
    let (w, h) = (lower_xs.len(), lower_ys.len());
    let mut out = RgbaImage::new(w as u32, h as u32);
    if w == 0 || h == 0 {
        return out;
    }
    let mut lower = lower.lines(lower_xs.into_iter(), lower_ys.into_iter());
    let mut upper = upper.lines(upper_xs.into_iter(), upper_ys.into_iter());
    let mut mixed = blank(w);
    for (y, out) in out.chunks_exact_mut(w * CHANNELS).enumerate() {
        blend(lower.line(y), upper.line(y), share, &mut mixed);
        finish(&mixed, out.as_chunks_mut::<CHANNELS>().0);
    }
    out
}

struct Lines<'a> {
    level: &'a Level<'a>,
    xs: Vec<Spot>,
    ys: Vec<Spot>,
    rows: [(Option<usize>, Vec<Blend>); 2],
    blended: Vec<Blend>,
}

impl Lines<'_> {
    fn line(&mut self, y: usize) -> &[Blend] {
        let spot = &self.ys[y];
        if self.rows[0].0 != Some(spot.before) && self.rows[1].0 == Some(spot.before) {
            self.rows.swap(0, 1);
        }
        for ((held, row), wanted) in self.rows.iter_mut().zip([spot.before, spot.after]) {
            if *held != Some(wanted) {
                across(self.level.row(wanted), &self.xs, row);
                *held = Some(wanted);
            }
        }
        let [(_, before), (_, after)] = &self.rows;
        blend(before, after, spot.share, &mut self.blended);
        &self.blended
    }
}

fn blank(len: usize) -> Vec<Blend> {
    vec![[0.0; CHANNELS]; len]
}

fn premultiplied(&[r, g, b, a]: &Pixel) -> Pixel {
    let by_alpha = |value: u8| ((u32::from(value) * u32::from(a) + 127) / 255) as u8;
    [by_alpha(r), by_alpha(g), by_alpha(b), a]
}

fn spots(positions: impl Iterator<Item = f64>, len: usize) -> Vec<Spot> {
    let last = len - 1;
    positions
        .map(|position| {
            let position = position.clamp(0.0, last as f64);
            let before = position as usize;
            Spot {
                before,
                after: (before + 1).min(last),
                share: position - before as f64,
            }
        })
        .collect()
}

fn taps(len: usize) -> &'static [u32] {
    match len {
        1 => &[1],
        _ if len % 2 == 1 => &[1, 2, 1],
        _ => &[1, 1],
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn half_avx2(level: &Level) -> Level<'static> {
    half(level)
}

#[inline(always)]
fn half(level: &Level) -> Level<'static> {
    let (w, h) = ((level.w / 2).max(1), (level.h / 2).max(1));
    let (across, down) = (taps(level.w), taps(level.h));
    let mut pixels = Vec::with_capacity(w * h);
    if across.len() == 2 && down.len() == 2 {
        for y in 0..h {
            let (top, bottom) = (level.row(y * 2), level.row(y * 2 + 1));
            let pairs = top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0);
            pixels.extend(pairs.map(|(top, bottom)| -> Pixel {
                std::array::from_fn(|c| {
                    let sum = u16::from(top[0][c])
                        + u16::from(top[1][c])
                        + u16::from(bottom[0][c])
                        + u16::from(bottom[1][c]);
                    (sum >> 2) as u8
                })
            }));
        }
    } else {
        let shift = (across.iter().sum::<u32>() * down.iter().sum::<u32>()).trailing_zeros();
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; CHANNELS];
                for (j, tall) in down.iter().enumerate() {
                    let row = level.row(y * 2 + j);
                    for (i, wide) in across.iter().enumerate() {
                        for (sum, &value) in sum.iter_mut().zip(&row[x * 2 + i]) {
                            *sum += u32::from(value) * wide * tall;
                        }
                    }
                }
                pixels.push(sum.map(|sum| (sum >> shift) as u8));
            }
        }
    }
    Level {
        w,
        h,
        pixels: pixels.into(),
    }
}

fn across(row: &[Pixel], xs: &[Spot], out: &mut [Blend]) {
    for (spot, out) in xs.iter().zip(out) {
        let (before, after) = (row[spot.before], row[spot.after]);
        for c in 0..CHANNELS {
            out[c] = f64::from(before[c]) * (1.0 - spot.share) + f64::from(after[c]) * spot.share;
        }
    }
}

fn blend(before: &[Blend], after: &[Blend], share: f64, out: &mut [Blend]) {
    for ((before, after), out) in before.iter().zip(after).zip(out) {
        for c in 0..CHANNELS {
            out[c] = before[c] * (1.0 - share) + after[c] * share;
        }
    }
}

#[inline(always)]
fn nearest(value: f64) -> f64 {
    let value = value.clamp(0.0, 255.0);
    let whole = f64::from(value as i32);
    whole + f64::from(u8::from(value - whole >= 0.5))
}

fn finish(line: &[Blend], out: &mut [Pixel]) {
    for (&[r, g, b, a], out) in line.iter().zip(out) {
        let a = nearest(a);
        let level = |value: f64| nearest(value * 255.0 / a) as u8;
        *out = if a <= 0.0 {
            [0; CHANNELS]
        } else {
            [level(r), level(g), level(b), a as u8]
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Reference {
        w: u32,
        h: u32,
        px: Vec<[u16; 4]>,
    }

    impl Reference {
        fn from_image(image: &RgbaImage) -> Self {
            let px = image
                .pixels()
                .map(|p| {
                    let a = p[3] as u32;
                    let pm = |c: u8| ((c as u32 * a + 127) / 255) as u16;
                    [pm(p[0]), pm(p[1]), pm(p[2]), a as u16]
                })
                .collect();
            Reference {
                w: image.width(),
                h: image.height(),
                px,
            }
        }

        fn at(&self, x: u32, y: u32) -> [u16; 4] {
            self.px[(y.min(self.h - 1) * self.w + x.min(self.w - 1)) as usize]
        }

        fn downsample(&self) -> Self {
            let (nw, nh) = ((self.w / 2).max(1), (self.h / 2).max(1));
            let taps = |len: u32, size: u32| -> &'static [u32] {
                if size == 1 && len == 1 {
                    &[1]
                } else if len % 2 == 1 && len > 1 {
                    &[1, 2, 1]
                } else {
                    &[1, 1]
                }
            };
            let (tx, ty) = (taps(self.w, nw), taps(self.h, nh));
            let shift = (tx.iter().sum::<u32>() * ty.iter().sum::<u32>()).trailing_zeros();
            let mut px = Vec::new();
            for y in 0..nh {
                for x in 0..nw {
                    let mut sum = [0u32; 4];
                    for (j, wy) in ty.iter().enumerate() {
                        for (i, wx) in tx.iter().enumerate() {
                            let p = self.at(x * 2 + i as u32, y * 2 + j as u32);
                            for c in 0..4 {
                                sum[c] += p[c] as u32 * wx * wy;
                            }
                        }
                    }
                    px.push(sum.map(|s| (s >> shift) as u16));
                }
            }
            Reference { w: nw, h: nh, px }
        }

        fn bilinear(&self, x: f64, y: f64) -> [f64; 4] {
            let (x, y) = (
                x.clamp(0., (self.w - 1) as f64),
                y.clamp(0., (self.h - 1) as f64),
            );
            let (x0, y0) = (x.floor(), y.floor());
            let (tx, ty) = (x - x0, y - y0);
            let (x0, y0) = (x0 as u32, y0 as u32);
            let (p00, p10) = (self.at(x0, y0), self.at(x0 + 1, y0));
            let (p01, p11) = (self.at(x0, y0 + 1), self.at(x0 + 1, y0 + 1));
            std::array::from_fn(|c| {
                let top = p00[c] as f64 * (1. - tx) + p10[c] as f64 * tx;
                let bottom = p01[c] as f64 * (1. - tx) + p11[c] as f64 * tx;
                top * (1. - ty) + bottom * ty
            })
        }
    }

    fn unpremultiplied(p: [f64; 4]) -> [u8; 4] {
        let a = p[3].round().clamp(0., 255.);
        if a <= 0. {
            return [0, 0, 0, 0];
        }
        let c = |v: f64| (v * 255. / a).round().clamp(0., 255.) as u8;
        [c(p[0]), c(p[1]), c(p[2]), a as u8]
    }

    fn picture(w: u32, h: u32, is_opaque: bool) -> RgbaImage {
        let mut state = 0x2545_f491u32 ^ (w * 31 + h);
        RgbaImage::from_fn(w, h, |x, _| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let [r, g, b, a] = state.to_le_bytes();
            let a = match x % 5 {
                _ if is_opaque => 255,
                0 => 0,
                1 => 255,
                _ => a,
            };
            image::Rgba([r, g, b, a])
        })
    }

    #[test]
    fn samples_match_the_plain_filter_to_the_byte() {
        for (w, h) in [
            (1, 1),
            (2, 1),
            (7, 5),
            (64, 48),
            (61, 33),
            (130, 1),
            (90, 141),
        ] {
            for is_opaque in [true, false] {
                let source = picture(w, h, is_opaque);
                for halvings in 0..4 {
                    let level = halve(&source, halvings);
                    let next = level.half();
                    let mut plain = Reference::from_image(&source);
                    for _ in 0..halvings {
                        plain = plain.downsample();
                    }
                    let plain_next = plain.downsample();
                    for (ow, oh) in [(1, 1), (13, 9), (50, 70), (200, 3)] {
                        let at = |len: u32, of: u32| {
                            let step = f64::from(len) / f64::from(of);
                            (0..of)
                                .map(move |i| -1.3 + (f64::from(i) + 0.5) * step * 1.07 - 0.5)
                                .collect::<Vec<_>>()
                        };
                        let (xs, ys) = (at(plain.w, ow), at(plain.h, oh));
                        let ours = level.sample(xs.iter().copied(), ys.iter().copied());
                        let wanted = RgbaImage::from_fn(ow, oh, |x, y| {
                            let p = plain.bilinear(xs[x as usize], ys[y as usize]);
                            image::Rgba(unpremultiplied(p))
                        });
                        assert!(ours == wanted, "{w}x{h} {halvings} {ow}x{oh}");
                        let (nx, ny) = (at(plain_next.w, ow), at(plain_next.h, oh));
                        let ours = sample_between(
                            (&level, xs.clone(), ys.clone()),
                            (&next, nx.clone(), ny.clone()),
                            0.37,
                        );
                        let wanted = RgbaImage::from_fn(ow, oh, |x, y| {
                            let (x, y) = (x as usize, y as usize);
                            let a = plain.bilinear(xs[x], ys[y]);
                            let b = plain_next.bilinear(nx[x], ny[y]);
                            image::Rgba(unpremultiplied(std::array::from_fn(|c| {
                                a[c] * (1. - 0.37) + b[c] * 0.37
                            })))
                        });
                        assert!(ours == wanted, "between {w}x{h} {halvings} {ow}x{oh}");
                    }
                }
            }
        }
    }
}
