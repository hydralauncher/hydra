pub fn cl(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

pub fn seg(t: f32, a: f32, b: f32) -> f32 {
    cl((t - a) / (b - a))
}

pub fn out_c(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

pub fn in_c(x: f32) -> f32 {
    x * x * x
}

pub fn io(x: f32) -> f32 {
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

pub fn out_expo(x: f32) -> f32 {
    if x >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * x)
    }
}

pub fn back(x: f32, k: f32) -> f32 {
    1.0 + (k + 1.0) * (x - 1.0).powi(3) + k * (x - 1.0).powi(2)
}

pub fn rnd(i: f32) -> f32 {
    let v = (f64::from(i) * 12.9898 + 4.1).sin() * 43758.5453;
    (v - v.floor()) as f32
}

pub fn sin_pi(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        0.0
    } else {
        (std::f32::consts::PI * x).sin()
    }
}

pub fn smooth(u: f32) -> f32 {
    u * u * (3.0 - 2.0 * u)
}

pub fn unsmooth(y: f32) -> f32 {
    0.5 - ((1.0 - 2.0 * y).asin() / 3.0).sin()
}

pub fn hexagon(k: f32, degrees: f32) -> [(f32, f32); 6] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    std::array::from_fn(|i| {
        let a = i as f32 * std::f32::consts::FRAC_PI_3;
        let (x, y) = (a.sin() * 54.0, -a.cos() * 54.0);
        (
            0.5 + (x * cos - y * sin) * k / 100.0,
            0.5 + (x * sin + y * cos) * k / 100.0,
        )
    })
}

pub struct Field {
    pub size: f32,
    pub at: Vec<(f32, f32)>,
}

pub fn field(n: usize, area: (f32, f32, f32, f32), card: (f32, f32, f32, f32), cx: f32) -> Field {
    let (ax, ay, aw, ah) = area;
    let mut free: Vec<(f32, f32)> = Vec::new();
    let (mut size, mut jit) = (0.0, 0.0);
    let first = ((n as f32 * aw / ah.max(1.0)).sqrt().floor() as usize).max(4);
    for cols in first..70 {
        let w = aw / cols as f32;
        let rows = ((ah / w).floor() as usize).max(1);
        let h = ah / rows as f32;
        size = (w * 0.76).min(44.0);
        jit = (w - size).max(0.0) * 0.24;
        let m = size / 2.0 + jit + 5.0;
        free.clear();
        for y in 0..rows {
            for x in 0..cols {
                let px = ax + (x as f32 + 0.5) * w;
                let py = ay + (y as f32 + 0.5) * h;
                if px > card.0 - m
                    && px < card.0 + card.2 + m
                    && py > card.1 - m
                    && py < card.1 + card.3 + m
                {
                    continue;
                }
                free.push((px, py));
            }
        }
        if free.len() >= n {
            break;
        }
    }
    let mut at = Vec::with_capacity(n);
    if !free.is_empty() {
        for i in 0..n {
            let index = ((i as f32 + 0.5) * free.len() as f32 / n as f32).floor() as usize;
            let c = free[index.min(free.len() - 1)];
            at.push((
                c.0 + (rnd(i as f32) - 0.5) * 2.0 * jit,
                c.1 + (rnd(i as f32 + 60.0) - 0.5) * 2.0 * jit,
            ));
        }
    }
    let far = |q: &(f32, f32)| (q.0 - cx).hypot(q.1 - 110.0);
    at.sort_by(|p, q| far(p).total_cmp(&far(q)));
    Field { size, at }
}
