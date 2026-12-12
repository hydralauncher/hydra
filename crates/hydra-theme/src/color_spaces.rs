//! CSS Color 4/5 beyond sRGB functions: `hwb()`, `lab()`, `lch()`,
//! `oklab()`, `oklch()`, and the relative color syntax
//! (`rgb(from var(--accent) r g b / 50%)`, `oklab(from … max(l, .85) a b)`),
//! converted to sRGB (clamped, as Chromium shows an out-of-gamut color on an
//! sRGB display).

use crate::css::split_top_level;
use crate::values::{Color, parse_color, parse_number, split_whitespace_top};

/// The sRGB transfer function and its inverse.
fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn oklab_to_srgb(l: f32, a: f32, b: f32, alpha: f32) -> Color {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    Color::rgba(
        from_linear(r),
        from_linear(g),
        from_linear(bl),
        alpha.clamp(0.0, 1.0),
    )
}

fn srgb_to_oklab(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (to_linear(c.r), to_linear(c.g), to_linear(c.b));
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l_, m_, s_) = (l.cbrt(), m.cbrt(), s.cbrt());
    (
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    )
}

/// CIE Lab (D50) to sRGB (D65, Bradford-adapted).
fn lab_to_srgb(l: f32, a: f32, b: f32, alpha: f32) -> Color {
    const KAPPA: f32 = 24389.0 / 27.0;
    const EPSILON: f32 = 216.0 / 24389.0;
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let inv = |t: f32| {
        let t3 = t * t * t;
        if t3 > EPSILON {
            t3
        } else {
            (116.0 * t - 16.0) / KAPPA
        }
    };
    let x = 0.964_22 * inv(fx);
    let y = if l > KAPPA * EPSILON {
        fy * fy * fy
    } else {
        l / KAPPA
    };
    let z = 0.825_21 * inv(fz);
    let r = 3.134_136 * x - 1.617_386_4 * y - 0.490_662 * z;
    let g = -0.978_795_5 * x + 1.916_254_6 * y + 0.033_442_73 * z;
    let bl = 0.071_955_38 * x - 0.228_976_83 * y + 1.405_386_1 * z;
    Color::rgba(
        from_linear(r),
        from_linear(g),
        from_linear(bl),
        alpha.clamp(0.0, 1.0),
    )
}

fn srgb_to_lab(c: Color) -> (f32, f32, f32) {
    const KAPPA: f32 = 24389.0 / 27.0;
    const EPSILON: f32 = 216.0 / 24389.0;
    let (r, g, b) = (to_linear(c.r), to_linear(c.g), to_linear(c.b));
    // linear sRGB to XYZ D50 (Bradford)
    let x = 0.436_074_7 * r + 0.385_064_9 * g + 0.143_080_4 * b;
    let y = 0.222_504_5 * r + 0.716_878_6 * g + 0.060_616_9 * b;
    let z = 0.013_932_2 * r + 0.097_104_5 * g + 0.714_173_3 * b;
    let f = |t: f32| {
        if t > EPSILON {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(x / 0.964_22), f(y), f(z / 0.825_21));
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

fn polar(a: f32, b: f32) -> (f32, f32) {
    let c = (a * a + b * b).sqrt();
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    (c, h)
}

fn cartesian(c: f32, h: f32) -> (f32, f32) {
    let r = h.to_radians();
    (c * r.cos(), c * r.sin())
}

fn hwb_to_srgb(h: f32, w: f32, b: f32, alpha: f32) -> Color {
    if w + b >= 1.0 {
        let gray = w / (w + b);
        return Color::rgba(gray, gray, gray, alpha);
    }
    let base = hsl_to_srgb(h, 1.0, 0.5, 1.0);
    let f = |c: f32| c * (1.0 - w - b) + w;
    Color::rgba(f(base.r), f(base.g), f(base.b), alpha.clamp(0.0, 1.0))
}

fn hsl_to_srgb(h: f32, s: f32, l: f32, alpha: f32) -> Color {
    let h = h.rem_euclid(360.0) / 360.0;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Color::rgba(
        channel(h + 1.0 / 3.0),
        channel(h),
        channel(h - 1.0 / 3.0),
        alpha,
    )
}

fn srgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d.abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == c.r {
        (c.g - c.b) / d + if c.g < c.b { 6.0 } else { 0.0 }
    } else if max == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    (h * 60.0, s, l)
}

// ---- numbers in relative colors: keywords, calc(), min(), max(), clamp() --

/// Evaluates a channel expression with the origin's channels as keywords.
fn eval(expr: &str, vars: &[(&str, f32)]) -> Option<f32> {
    let chars: Vec<char> = expr.trim().chars().collect();
    let mut p = Expr {
        c: &chars,
        i: 0,
        vars,
    };
    let v = p.sum()?;
    p.ws();
    (p.i == chars.len()).then_some(v).filter(|v| v.is_finite())
}

struct Expr<'a> {
    c: &'a [char],
    i: usize,
    vars: &'a [(&'a str, f32)],
}

impl Expr<'_> {
    fn ws(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn sum(&mut self) -> Option<f32> {
        let mut v = self.product()?;
        loop {
            self.ws();
            match self.c.get(self.i) {
                Some('+') => {
                    self.i += 1;
                    v += self.product()?;
                }
                Some('-') => {
                    self.i += 1;
                    v -= self.product()?;
                }
                _ => return Some(v),
            }
        }
    }

    fn product(&mut self) -> Option<f32> {
        let mut v = self.atom()?;
        loop {
            self.ws();
            match self.c.get(self.i) {
                Some('*') => {
                    self.i += 1;
                    v *= self.atom()?;
                }
                Some('/') => {
                    self.i += 1;
                    v /= self.atom()?;
                }
                _ => return Some(v),
            }
        }
    }

    fn atom(&mut self) -> Option<f32> {
        self.ws();
        let c = *self.c.get(self.i)?;
        if c == '(' {
            self.i += 1;
            let v = self.sum()?;
            self.ws();
            (self.c.get(self.i) == Some(&')')).then(|| self.i += 1)?;
            return Some(v);
        }
        if c == '-' {
            self.i += 1;
            return Some(-self.atom()?);
        }
        if c.is_ascii_digit() || c == '.' {
            let s = self.i;
            while self
                .c
                .get(self.i)
                .is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == 'e')
            {
                self.i += 1;
            }
            let n: String = self.c[s..self.i].iter().collect();
            let mut v: f32 = n.parse().ok()?;
            if self.c.get(self.i) == Some(&'%') {
                self.i += 1;
                v /= 100.0;
            } else if self.c[self.i..].starts_with(&['d', 'e', 'g']) {
                self.i += 3;
            }
            return Some(v);
        }
        let s = self.i;
        while self
            .c
            .get(self.i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        {
            self.i += 1;
        }
        let name: String = self.c[s..self.i]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        if self.c.get(self.i) == Some(&'(') {
            self.i += 1;
            let mut args = vec![self.sum()?];
            loop {
                self.ws();
                match self.c.get(self.i) {
                    Some(',') => {
                        self.i += 1;
                        args.push(self.sum()?);
                    }
                    Some(')') => {
                        self.i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            return match (name.as_str(), args.as_slice()) {
                ("calc", [v]) => Some(*v),
                ("min", a) if !a.is_empty() => a.iter().copied().reduce(f32::min),
                ("max", a) if !a.is_empty() => a.iter().copied().reduce(f32::max),
                ("clamp", [lo, v, hi]) => Some(v.clamp(*lo, hi.max(*lo))),
                _ => None,
            };
        }
        self.vars.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }
}

/// A modern-syntax component list: three channels and an optional alpha.
fn components(args: &str) -> Option<(Vec<String>, Option<String>)> {
    let args = args.trim();
    if split_top_level(args, ',').len() > 1 {
        let mut parts = split_top_level(args, ',');
        let alpha = (parts.len() == 4).then(|| parts.pop()).flatten();
        return (parts.len() == 3).then_some((parts, alpha));
    }
    let mut parts = Vec::new();
    let mut alpha = None;
    let mut after_slash = false;
    for w in split_whitespace_top(args) {
        if w == "/" {
            after_slash = true;
        } else if after_slash {
            alpha = Some(w);
        } else {
            parts.push(w);
        }
    }
    (parts.len() == 3).then_some((parts, alpha))
}

/// One channel: a number, a percentage of `pct_scale`, `none`, a keyword or
/// a math function over keywords.
fn channel(s: &str, pct_scale: f32, vars: &[(&str, f32)]) -> Option<f32> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    if let Some(p) = s.strip_suffix('%')
        && let Some(n) = parse_number(p)
    {
        return Some(n / 100.0 * pct_scale);
    }
    if let Some(d) = s.strip_suffix("deg")
        && let Some(n) = parse_number(d)
    {
        return Some(n);
    }
    parse_number(s).or_else(|| eval(s, vars))
}

fn alpha(s: Option<&String>, origin: f32, vars: &[(&str, f32)]) -> Option<f32> {
    match s {
        None => Some(origin),
        Some(a) => {
            let a = a.trim();
            match a.strip_suffix('%').and_then(parse_number) {
                Some(p) => Some(p / 100.0),
                None => parse_number(a).or_else(|| eval(a, vars)),
            }
        }
    }
}

/// `name(args)` for the color functions the sRGB parser doesn't handle,
/// with or without `from <color>`.
pub fn parse(name: &str, args: &str) -> Option<Color> {
    let trimmed = args.trim_start();
    let (origin, rest) = match trimmed.get(..5).filter(|p| p.eq_ignore_ascii_case("from ")) {
        Some(_) => {
            let after = trimmed[5..].trim_start();
            // the origin color is the first word (a function or a name)
            let words = split_whitespace_top(after);
            let first = words.first()?;
            let origin = parse_color(first)?;
            let rest = after[after.find(first.as_str())? + first.len()..].to_string();
            (Some(origin), rest)
        }
        None => (None, args.to_string()),
    };
    let (parts, a) = components(&rest)?;
    let o_alpha = origin.map(|c| c.a).unwrap_or(1.0);
    match name {
        "rgb" | "rgba" => {
            let o = origin?;
            let vars = [
                ("r", o.r * 255.0),
                ("g", o.g * 255.0),
                ("b", o.b * 255.0),
                ("alpha", o.a),
            ];
            let ch = |s: &str| channel(s, 255.0, &vars).map(|v| (v / 255.0).clamp(0.0, 1.0));
            Some(Color::rgba(
                ch(&parts[0])?,
                ch(&parts[1])?,
                ch(&parts[2])?,
                alpha(a.as_ref(), o_alpha, &vars)?.clamp(0.0, 1.0),
            ))
        }
        "hsl" | "hsla" => {
            let o = origin?;
            let (h, s, l) = srgb_to_hsl(o);
            let vars = [("h", h), ("s", s * 100.0), ("l", l * 100.0), ("alpha", o.a)];
            Some(hsl_to_srgb(
                channel(&parts[0], 360.0, &vars)?,
                (channel(&parts[1], 100.0, &vars)? / 100.0).clamp(0.0, 1.0),
                (channel(&parts[2], 100.0, &vars)? / 100.0).clamp(0.0, 1.0),
                alpha(a.as_ref(), o_alpha, &vars)?,
            ))
        }
        "hwb" => {
            let o = origin.unwrap_or(Color::TRANSPARENT);
            let (h, _, _) = srgb_to_hsl(o);
            let w = o.r.min(o.g).min(o.b);
            let bk = 1.0 - o.r.max(o.g).max(o.b);
            let vars = [
                ("h", h),
                ("w", w * 100.0),
                ("b", bk * 100.0),
                ("alpha", o.a),
            ];
            Some(hwb_to_srgb(
                channel(&parts[0], 360.0, &vars)?,
                (channel(&parts[1], 100.0, &vars)? / 100.0).clamp(0.0, 1.0),
                (channel(&parts[2], 100.0, &vars)? / 100.0).clamp(0.0, 1.0),
                alpha(a.as_ref(), o_alpha, &vars)?,
            ))
        }
        "lab" | "lch" => {
            let (l0, a0, b0) = origin.map(srgb_to_lab).unwrap_or_default();
            let (c0, h0) = polar(a0, b0);
            if name == "lab" {
                let vars = [("l", l0), ("a", a0), ("b", b0), ("alpha", o_alpha)];
                Some(lab_to_srgb(
                    channel(&parts[0], 100.0, &vars)?,
                    channel(&parts[1], 125.0, &vars)?,
                    channel(&parts[2], 125.0, &vars)?,
                    alpha(a.as_ref(), o_alpha, &vars)?,
                ))
            } else {
                let vars = [("l", l0), ("c", c0), ("h", h0), ("alpha", o_alpha)];
                let (x, y) = cartesian(
                    channel(&parts[1], 150.0, &vars)?,
                    channel(&parts[2], 360.0, &vars)?,
                );
                Some(lab_to_srgb(
                    channel(&parts[0], 100.0, &vars)?,
                    x,
                    y,
                    alpha(a.as_ref(), o_alpha, &vars)?,
                ))
            }
        }
        "oklab" | "oklch" => {
            let (l0, a0, b0) = origin.map(srgb_to_oklab).unwrap_or_default();
            let (c0, h0) = polar(a0, b0);
            if name == "oklab" {
                let vars = [("l", l0), ("a", a0), ("b", b0), ("alpha", o_alpha)];
                Some(oklab_to_srgb(
                    channel(&parts[0], 1.0, &vars)?,
                    channel(&parts[1], 0.4, &vars)?,
                    channel(&parts[2], 0.4, &vars)?,
                    alpha(a.as_ref(), o_alpha, &vars)?,
                ))
            } else {
                let vars = [("l", l0), ("c", c0), ("h", h0), ("alpha", o_alpha)];
                let (x, y) = cartesian(
                    channel(&parts[1], 0.4, &vars)?,
                    channel(&parts[2], 360.0, &vars)?,
                );
                Some(oklab_to_srgb(
                    channel(&parts[0], 1.0, &vars)?,
                    x,
                    y,
                    alpha(a.as_ref(), o_alpha, &vars)?,
                ))
            }
        }
        _ => None,
    }
}

/// Whether `args` uses the relative syntax (`from <color> …`).
pub fn is_relative(args: &str) -> bool {
    args.trim_start()
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("from "))
}

/// `color-mix(in <space>, …)`: the interpolation space, for mixing in
/// oklab / lab (others mix in sRGB).
pub fn mix_in(space: &str, a: Color, b: Color, wa: f32) -> Color {
    let wb = 1.0 - wa;
    let alpha = a.a * wa + b.a * wb;
    match space {
        "oklab" | "oklch" => {
            let (l1, a1, b1) = srgb_to_oklab(a);
            let (l2, a2, b2) = srgb_to_oklab(b);
            oklab_to_srgb(
                l1 * wa + l2 * wb,
                a1 * wa + a2 * wb,
                b1 * wa + b2 * wb,
                alpha,
            )
        }
        "lab" | "lch" => {
            let (l1, a1, b1) = srgb_to_lab(a);
            let (l2, a2, b2) = srgb_to_lab(b);
            lab_to_srgb(
                l1 * wa + l2 * wb,
                a1 * wa + a2 * wb,
                b1 * wa + b2 * wb,
                alpha,
            )
        }
        _ => {
            if alpha <= 0.0 {
                return Color::TRANSPARENT;
            }
            let mix = |x: f32, y: f32| (x * a.a * wa + y * b.a * wb) / alpha;
            Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), alpha)
        }
    }
}
