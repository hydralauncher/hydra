use super::math::*;
use super::spec::*;
use super::{Area, BOX_HEIGHT, BOX_WIDTH};

const DIR: [(f32, f32); 6] = [
    (-0.9, -0.45),
    (-1.0, 0.25),
    (-0.5, 0.87),
    (0.5, 0.87),
    (1.0, 0.25),
    (0.9, -0.45),
];
const ROW: f32 = 34.0;
pub const STEP: f32 = ROW + 4.0;

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Slow {
    pub metal_angle: f32,
    pub art_y: f32,
    pub scan_y: f32,
    pub noise: u32,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Head {
    pub dx: f32,
    pub dy: f32,
    pub o: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Shard {
    pub len: f32,
    pub h: f32,
    pub color: u32,
    pub o: f32,
    pub x: f32,
    pub y: f32,
    pub deg: f32,
}

#[derive(Clone, PartialEq)]
pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub color: u32,
    pub width: f32,
    pub o: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Icon {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub o: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Tile {
    pub column: usize,
    pub row: usize,
    pub o: f32,
    pub dx: f32,
    pub dy: f32,
    pub deg: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Row {
    pub rival: usize,
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub o: f32,
    pub from: i64,
    pub to: i64,
    pub ny: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    Headline,
    Lines,
    Counting,
    Platinum,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Words {
    pub say: Say,
    pub from: f32,
    pub typed: f32,
    pub clock: f32,
    pub bright: bool,
    pub size: f32,
    pub eye: bool,
    pub w: f32,
    pub o: [f32; 2],
    pub y: [f32; 2],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Clip {
    None,
    Fill(f32),
    Iris(f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Fan {
    pub dx: f32,
    pub dy: f32,
    pub deg: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Bar {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: u32,
}

#[derive(Clone, PartialEq)]
pub struct Frame {
    pub slow: Slow,
    pub x0: f32,
    pub w: f32,
    pub h: f32,
    pub sw: f32,
    pub sh: f32,
    pub seal_x: f32,
    pub tray_w: f32,
    pub dx: f32,
    pub dy: f32,
    pub rot: f32,
    pub sx: f32,
    pub sy: f32,
    pub shrink: f32,
    pub seal_o: f32,
    pub kick: f32,
    pub glow_x: f32,
    pub glow_o: f32,
    pub glow_s: f32,
    pub done: bool,
    pub face_sx: f32,
    pub second: bool,
    pub show_mark: bool,
    pub show_pic: bool,
    pub mark_w: f32,
    pub mark_rot: f32,
    pub heads: [Head; 6],
    pub body_o: f32,
    pub shards: Vec<Shard>,
    pub arcs: Vec<Line>,
    pub icons: Vec<Icon>,
    pub trails: Vec<Line>,
    pub ripples: Vec<(f32, f32)>,
    pub tiles: Vec<Tile>,
    pub rows: Vec<Row>,
    pub words: Vec<Words>,
    pub dots: Vec<(f32, f32, f32)>,
    pub ring1: (f32, f32),
    pub ring2: (f32, f32),
    pub text_x: f32,
    pub txt_o: f32,
    pub txt_x: f32,
    pub end_r: f32,
    pub end_o: f32,
    pub end_x: f32,
    pub pts: i64,
    pub pts_o: f32,
    pub rar_o: f32,
    pub rar_y: f32,
    pub pct: u32,
    pub arc: f32,
    pub roll: Vec<i64>,
    pub roll_y: f32,
    pub art_o: f32,
    pub lap_off: f32,
    pub lap_o: f32,
    pub shine_x: f32,
    pub shine_o: f32,
    pub lead_o: f32,
    pub pic_o: f32,
    pub pic_ty: f32,
    pub pic_s: f32,
    pub pic_clip: Clip,
    pub reveal: f32,
    pub line_y: f32,
    pub line_o: f32,
    pub ghost_o: f32,
    pub fan: [Fan; 3],
    pub flash: f32,
    pub glint_o: f32,
    pub glint_s: f32,
    pub glint_v: f32,
    pub glint_y: f32,
    pub stripes_settled: bool,
    pub stripes: Vec<([(f32, f32); 4], u32)>,
    pub bars: Vec<Bar>,
    pub copper: Vec<(f32, u32, f32)>,
    pub dither: bool,
    pub tear: f32,
    pub tear_seed: u32,
    pub snow: f32,
    pub badge_snow: f32,
    pub noise_o: f32,
    pub white_o: f32,
    pub tube_scale: (f32, f32),
    pub glass_o: f32,
    pub badge_o: f32,
    pub snap_o: f32,
    pub card_o: f32,
    pub shut: f32,
    pub line_l: f32,
    pub line_w: f32,
    pub shut_o: f32,
    pub dot_o: f32,
    pub accent: u32,
    pub light: u32,
    pub edge: (u32, f32),
}

impl Frame {
    pub fn moves_like(&self, other: &Frame) -> bool {
        if self.slow == other.slow {
            return self == other;
        }
        let mut other = other.clone();
        other.slow = self.slow;
        *self == other
    }
}

fn pulse(t: f32, at: f32, up: f32, down: f32) -> f32 {
    seg(t, at, at + up) * (1.0 - seg(t, at + up, at + up + down))
}

pub fn has_area(area: Area) -> bool {
    !(area.x == 0.0 && area.y == 0.0 && area.width == BOX_WIDTH && area.height == BOX_HEIGHT)
}

pub fn compute(spec: &Spec, t: f32, anchor: f32, area: Area) -> Frame {
    let tier = spec.tier;
    let look = spec.look();
    let hold = spec.hold();
    let roll_time = spec.headline.then_some(look.roll);
    let o = t - hold;
    let cls = spec.classic;
    let (on_at, run_at, gap, snap, _) = TUBE[tier];
    let off = cls && o > 0.0;
    let push = cls;
    let d = spec.exit();
    let plat = tier == 3;
    let done = plat && t >= HIT;
    let tone = if plat && !done { &TIERS[2] } else { look };
    let grow = if plat {
        back(seg(t, HIT, HIT + 320.0), 1.3)
    } else {
        1.0
    };
    let mix = |a: f32, b: f32| a + (b - a) * grow;
    let w = if plat {
        mix(TIERS[2].w, look.w)
    } else {
        spec.width()
    };
    let h = if plat {
        mix(TIERS[2].h, look.h)
    } else {
        look.h
    };
    let sw = if spec.wide {
        112.0
    } else if plat {
        h
    } else {
        look.sw
    };
    let sh = if plat { h } else { look.sw };
    let x0 = 40.0 + anchor * (520.0 - w);
    let out = o > 0.0 && !cls;

    let mut open = if out {
        1.0 - io(seg(o, 0.14 * d, 0.58 * d))
    } else {
        back(seg(t, look.open.0, look.open.1), 0.7)
    };
    if t < look.open.0 {
        open = 0.0;
    }
    let c = if out { seg(o, 0.7 * d, d) } else { 0.0 };
    let mut s = if push {
        1.0
    } else {
        0.2 + 0.8 * back(seg(t, 0.0, 340.0), 1.9)
    };
    let mut rot = if push {
        0.0
    } else {
        -38.0 * (1.0 - out_c(seg(t, 0.0, 400.0)))
    };
    let (mut sx, mut sy, mut dx, mut dy) = (1.0, 1.0, 0.0, 0.0);
    let mut seal_o = seg(t, 0.0, 80.0);
    let mut glow = 0.0;
    let mut kick = 1.0;
    if tier == 0 && out {
        sy = 1.0 - 0.965 * in_c(c);
        sx = 1.0 + 0.3 * c;
        seal_o = 1.0 - seg(c, 0.86, 1.0);
    }
    if tier == 1 && out {
        s = 1.0 - back(c, -1.2) * 0.98;
        rot = 45.0 * io(c);
        seal_o = 1.0 - seg(c, 0.88, 1.0);
    }
    if tier == 1 {
        glow = 0.55 * sin_pi(seg(t, 560.0, 1_300.0));
    }
    if tier == 2 {
        let ch = seg(t, 420.0, 900.0);
        let rel = seg(t, 900.0, 1_080.0);
        let live = ch * (1.0 - rel);
        if cls {
            dx = ((rnd((t / 50.0).floor()) - 0.5) * 12.0 * live).round();
        } else {
            dx = (t / 9.0).sin() * 2.6 * live;
            dy = (t / 7.0).cos() * 2.0 * live;
            s *= 1.0 + 0.16 * io(ch) * (1.0 - back(rel, 2.2));
        }
        glow = if out {
            0.7 * sin_pi(seg(o, 0.5 * d, d))
        } else {
            0.8 * io(ch) * (1.0 - seg(t, 1_000.0, 1_900.0))
        };
        if out {
            s = 1.0 + 0.12 * sin_pi(seg(o, 0.56 * d, 0.76 * d)) - 1.0 * in_c(c);
            rot = 90.0 * in_c(c);
        }
    }
    let others = spec.others as f32;
    let ran = if plat {
        (others + 1.0) * smooth(seg(t, RUN.0, RUN.1))
    } else {
        0.0
    };
    if plat && !out {
        if t > RUN.0 && t < RUN.1 {
            kick += 0.05 * (std::f32::consts::PI * ran / 2.0).sin().abs();
        }
        let hit = seg(t, HIT, HIT + 420.0);
        kick += 0.2 * sin_pi(hit) * (1.0 - hit * 0.4);
        for i in 0..6 {
            let i = i as f32 * 55.0;
            kick += 0.03 * sin_pi(seg(t, HIT + 90.0 + i, HIT + 200.0 + i));
        }
        glow = if t < HIT - 100.0 {
            0.5 * sin_pi(seg(t, LIT - 30.0, LIT + 620.0)) + 0.6 * seg(t, LIT + 720.0, HIT - 100.0)
        } else {
            0.95 * (1.0 - out_c(seg(t, HIT + 200.0, HIT + 1_700.0)))
        };
    }
    if plat && out {
        glow = 0.6 * sin_pi(seg(o, 0.5 * d, d));
    }
    let roll_at = (look.txt + 420.0, look.txt + 1_250.0);

    let n = spec.climbs();
    let (mut passed, mut rest) = (0.0, 0.0);
    let mut rows = Vec::new();
    if n > 0 {
        let from = roll_at.0;
        let each = (roll_at.1 + 160.0 - from) / (n as f32 + 0.3);
        for i in 0..n {
            let u = seg(t, from + i as f32 * each, from + (i as f32 + 1.3) * each);
            passed += if i == n - 1 {
                if u < 0.5 {
                    io(u)
                } else {
                    0.5 + 0.5 * back((u - 0.5) * 2.0, 1.5)
                }
            } else {
                io(u)
            };
        }
        let placed = has_area(area);
        let low = placed && 110.0 - area.y > area.height / 2.0;
        rest = if placed && low { -STEP } else { 0.0 };
        let mut start = rest + n as f32 * STEP;
        if !placed {
            start = (n as f32 * STEP).min(66.0);
        } else if low {
            start = 0.0;
        }
        let slide = start + (rest - start) * passed / n as f32;
        let end = from + (n as f32 + 0.3) * each;
        for j in 0..n {
            let u = cl(passed - j as f32);
            let last = j == n - 1;
            let mine = 74.0 + slide;
            let tuck = mine + (72.0 - ROW) / 2.0;
            let jf = j as f32;
            let at = mine + STEP * passed - STEP * (jf + 1.0) + 76.0 * u;
            let next = mine + 76.0;
            let inn = out_c(seg(t, 880.0 + jf * 60.0, 1_160.0 + jf * 60.0));
            let fold = if last {
                0.0
            } else {
                io(seg(t, end + 260.0, end + 620.0))
            };
            let gone = if out { io(seg(o, 0.0, 0.36 * d)) } else { 0.0 };
            let mut y = tuck + (at - tuck) * inn;
            y += (next - y) * fold;
            y += (tuck - y) * gone;
            let op = seg(inn, 0.0, 0.6) * (1.0 - fold) * (1.0 - gone) * (1.0 - 0.2 * u);
            if op > 0.0 {
                rows.push(Row {
                    rival: j,
                    x: x0 + 8.0,
                    w: w - 16.0,
                    y,
                    o: op,
                    from: spec.roll[j + 1],
                    to: spec.roll[j],
                    ny: -22.0 * io(seg(u, 0.35, 0.85)),
                });
            }
        }
        dy += slide;
        s *= 1.0 + 0.022 * seg(t, from - 160.0, from) * (1.0 - seg(t, end - 60.0, end + 200.0));
    }
    let lifted = if n > 0 {
        seg(t, roll_at.0 - 160.0, roll_at.0) * (1.0 - seg(t, roll_at.1 + 200.0, roll_at.1 + 700.0))
    } else {
        0.0
    };
    if push {
        let u = seg(t, 0.0, 150.0);
        let sq = sin_pi(seg(t, 150.0, 300.0));
        dy += -84.0 * (1.0 - u * u) + 4.0 * sq;
        sy *= 1.0 - 0.1 * sq;
        sx *= 1.0 + 0.06 * sq;
    }
    if spec.err && !out && t > 980.0 {
        dx += ((t - 980.0) / 24.0).sin() * 6.0 * (1.0 - seg(t, 980.0, 1_300.0));
    }
    if cls {
        glow = 0.0;
    }
    s = s.max(0.0);

    let seal_x = x0 + anchor * (w - sw) * (1.0 - open);
    let cx = seal_x + sw / 2.0;
    let tray_w = sw + open * (w - sw);
    let shrink = if plat && out {
        1.0 - io(seg(o, 0.56 * d, 0.78 * d))
    } else {
        1.0
    };

    let mut flip = if out && !plat {
        1.0 - io(seg(o, 0.5 * d, 0.72 * d))
    } else {
        io(seg(t, look.flip.0, look.flip.1))
    };
    let fx = spec.fx;
    let fx_a = if fx == Fx::Iris { 520.0 } else { 430.0 };
    let rev = if fx == Fx::None {
        0.0
    } else if out {
        1.0 - io(seg(o, 0.42 * d, 0.7 * d))
    } else if fx == Fx::Climb {
        seg(t, 430.0, 860.0)
    } else {
        io(seg(t, fx_a, fx_a + 470.0))
    };
    let has_second = spec.pic || spec.symbol.is_some() || spec.fan > 0;
    if fx != Fx::None || push || !has_second {
        flip = 0.0;
    }
    let face = if done {
        1.0
    } else {
        (std::f32::consts::PI * flip).cos().abs()
    };
    let second = if done {
        false
    } else if push {
        t >= on_at && has_second
    } else {
        flip >= 0.5
    };

    let heads: [Head; 6] = std::array::from_fn(|i| {
        let (dirx, diry) = DIR[i];
        let i = i as f32;
        let (dist, op);
        if done {
            let land = HIT + 90.0 + i * 55.0;
            let mut a = 60.0 * (1.0 - out_c(seg(t, land - 190.0, land)));
            let mut b = seg(t, land - 190.0, land - 90.0);
            if out {
                let start = 0.44 * d + i * 48.0;
                let q = seg(o, start, start + 300.0);
                a = 74.0 * in_c(q);
                b = 1.0 - q;
            }
            (dist, op) = (a, b);
        } else {
            let mut a = 24.0 * (1.0 - back(seg(t, 50.0 + i * 32.0, 330.0 + i * 32.0), 1.4));
            let mut b = seg(t, 50.0 + i * 32.0, 140.0 + i * 32.0);
            if out {
                a = -5.0 * c;
                b = 1.0;
            }
            if fx == Fx::Coil && !out {
                a += -7.0 * sin_pi(seg(t, 560.0, 900.0)) + 16.0 * sin_pi(seg(t, 900.0, 1_240.0));
            }
            (dist, op) = (a, b);
        }
        Head {
            dx: dirx * dist,
            dy: diry * dist,
            o: op,
        }
    });

    let mut shards = Vec::new();
    let count = if cls { 0 } else { look.n };
    for i in 0..count {
        let fi = i as f32;
        let at = look.burst;
        let a = ((fi + rnd(fi) * 0.8) / count as f32) * std::f32::consts::TAU;
        let radius = 58.0
            + rnd(fi + 40.0)
                * if plat {
                    100.0
                } else if tier == 2 {
                    84.0
                } else {
                    58.0
                };
        let life = 760.0 + rnd(fi + 5.0) * 520.0;
        let u = seg(t, at, at + life);
        let mut q = out_c((u * 1.35).min(1.0));
        let mut fall = 46.0 * u * u;
        let mut op = if t < at { 0.0 } else { 1.0 - seg(u, 0.5, 1.0) };
        if out && tier == 2 {
            q = 1.0 - in_c(seg(o, 0.3 * d, 0.82 * d));
            fall = 0.0;
            op = seg(o, 0.3 * d, 0.44 * d) * (1.0 - seg(o, 0.76 * d, 0.84 * d));
        } else if out {
            op = 0.0;
        }
        if op <= 0.0 {
            continue;
        }
        let dist = sw * 0.42 + radius * q;
        shards.push(Shard {
            len: (5.0 + rnd(fi + 3.0) * 14.0) * (1.0 - q * 0.45),
            h: if i % 3 != 0 { 2.0 } else { 3.0 },
            color: if i % 2 != 0 { look.accent } else { look.light },
            o: op,
            x: a.cos() * dist,
            y: a.sin() * dist + fall,
            deg: a * 57.2958 + fall * 0.9,
        });
    }

    let mut arcs = Vec::new();
    if tier == 2 && !cls && !out && t > 480.0 && t < 1_250.0 {
        let step = (t / 42.0).floor();
        let pow = seg(t, 480.0, 900.0) * (1.0 - seg(t, 1_060.0, 1_250.0));
        for j in 0..4 {
            let jf = j as f32;
            let a0 = rnd(step * 3.0 + jf * 17.0) * std::f32::consts::TAU;
            let span = 0.7 + rnd(step + jf * 5.0) * 1.1;
            let points = (0..=9)
                .map(|m| {
                    let m = m as f32;
                    let a = a0 + span * m / 9.0;
                    let (x, y) = (a.cos(), a.sin());
                    let rad = (sw * 0.56 + (rnd(step * 7.0 + jf * 31.0 + m) - 0.2) * 15.0)
                        / x.abs().max(y.abs());
                    (x * rad, y * rad)
                })
                .collect();
            arcs.push(Line {
                points,
                color: if j % 2 != 0 { look.light } else { look.accent },
                width: if j % 2 != 0 { 1.0 } else { 2.0 },
                o: pow * (0.45 + 0.55 * rnd(step + jf)),
            });
        }
    }

    let mut icons = Vec::new();
    let mut trails = Vec::new();
    if spec.flying && t > LIT && t < RUN.1 {
        let flights = spec.others;
        let found = field(
            flights,
            (area.x, area.y, area.width, area.height),
            (x0, 110.0 - h / 2.0, w, h),
            cx,
        );
        for (i, &(px, py)) in found.at.iter().enumerate() {
            let fi = i as f32;
            let pop = LIT + 330.0 * fi / others;
            let land = RUN.0 + (RUN.1 - RUN.0) * unsmooth((fi + 1.0) / (others + 1.0));
            let fly = (land - pop - 180.0).clamp(240.0, 720.0);
            if t <= pop || t >= land {
                continue;
            }
            let (vx, vy) = (cx - px, 110.0 - py);
            let bend = if i % 2 != 0 { 0.2 } else { -0.2 };
            let mx = px + vx * 0.5 - vy * bend;
            let my = py + vy * 0.5 + vx * bend;
            let pos = |u: f32| {
                let e = cl(u).powf(2.4);
                let g = 1.0 - e;
                (
                    g * g * px + 2.0 * g * e * mx + e * e * cx,
                    g * g * py + 2.0 * g * e * my + e * e * 110.0,
                )
            };
            let grid = |v: (f32, f32)| {
                if cls {
                    ((v.0 / 4.0).round() * 4.0, (v.1 / 4.0).round() * 4.0)
                } else {
                    v
                }
            };
            let clock = if cls { (t / 50.0).floor() * 50.0 } else { t };
            let q = 1.0 - (land - clock) / fly;
            let at = grid(pos(q));
            let e = cl(q).powf(2.4);
            icons.push(Icon {
                index: i,
                x: at.0,
                y: at.1,
                scale: found.size / 36.0 * back(seg(t, pop, pop + 220.0), 1.6) * (1.0 - 0.5 * e),
                o: seg(t, pop, pop + 90.0) * (1.0 - 0.7 * seg(q, 0.88, 1.0)),
            });
            if q > 0.2 {
                trails.push(Line {
                    points: [0.2, 0.13, 0.06, 0.0]
                        .iter()
                        .map(|b| grid(pos(q - b)))
                        .collect(),
                    color: if cls { STRIPES[i % 5] } else { look.light },
                    width: if cls { 4.0 } else { 1.0 + found.size / 30.0 },
                    o: 0.55 * seg(q, 0.2, 0.6),
                });
            }
        }
    }

    let mut ripples = Vec::new();
    if fx == Fx::Ripple && !out {
        for j in 0..2 {
            let j = j as f32;
            let u = seg(t, 470.0 + j * 170.0, 1_120.0 + j * 170.0);
            if u > 0.0 && u < 1.0 {
                ripples.push((1.0 + 0.75 * out_c(u), 0.7 * (1.0 - u)));
            }
        }
    }

    let mut tiles = Vec::new();
    if fx == Fx::Tiles && spec.pic {
        for j in 0..9 {
            let jf = j as f32;
            let (column, row) = (j % 3, j / 3);
            let at = 430.0 + ((j * 4) % 9) as f32 * 32.0;
            let q = if out {
                1.0 - in_c(seg(o, (0.36 + 0.02 * jf) * d, (0.6 + 0.02 * jf) * d))
            } else {
                back(seg(t, at, at + 300.0), 1.3)
            };
            let far = 1.0 - q;
            tiles.push(Tile {
                column,
                row,
                o: cl(q * 1.6),
                dx: ((column as f32 - 1.0) * 34.0 + (rnd(jf) - 0.5) * 26.0) * far,
                dy: ((row as f32 - 1.0) * 34.0 + (rnd(jf + 4.0) - 0.5) * 26.0) * far,
                deg: (rnd(jf + 8.0) - 0.5) * 150.0 * far,
            });
        }
    }

    let burst = look.burst;
    let r1 = if look.n > 0 && !out && !cls {
        seg(t, burst, burst + 640.0)
    } else {
        0.0
    };
    let r2 = if look.n > 0 && !out && !cls && tier > 1 {
        seg(t, burst + 130.0, burst + 900.0)
    } else {
        0.0
    };
    let k100 = sw / 100.0;

    let txt_out = if out {
        1.0 - seg(o, 0.0, 0.24 * d)
    } else if off {
        1.0 - seg(o, 0.0, snap - 190.0)
    } else {
        1.0
    };
    let typing = if spec.dots && !out {
        seg(t, 760.0, 900.0) * (1.0 - seg(t, 1_360.0, 1_440.0))
    } else {
        0.0
    };
    let text_x = sw + if tier > 0 { 12.0 } else { 4.0 };
    let end_r = if cls { 24.0 } else { 16.0 };
    let end_w = if spec.headline && (spec.rarity || spec.points.is_some()) {
        62.0
    } else if spec.has_roll() {
        56.0
    } else if spec.percent.is_some() || spec.thumb {
        52.0
    } else if spec.glyph.is_some() {
        34.0
    } else {
        0.0
    };
    let never = 1e9;
    let b_start = if spec.dots {
        1_420.0
    } else {
        match roll_time {
            Some(roll) => roll + 130.0,
            None => look.txt,
        }
    };
    let mut lines: Vec<(Say, f32, f32, bool, f32, f32, bool)> = Vec::new();
    if let Some(roll) = roll_time {
        let from = match BARS[tier] {
            Some(bars) if cls => look.txt.max(bars.1),
            _ => look.txt,
        };
        let column = if spec.rarity || spec.points.is_some() {
            76.0
        } else {
            end_w
        };
        lines.push((Say::Headline, from, roll, true, 14.0, column, false));
    }
    lines.push((
        Say::Lines,
        b_start,
        if plat { LIT + 180.0 } else { never },
        false,
        14.0,
        if plat { 62.0 } else { end_w },
        spec.hidden,
    ));
    if plat {
        lines.push((
            Say::Counting,
            LIT + 320.0,
            HIT - 60.0,
            false,
            14.0,
            76.0,
            false,
        ));
        lines.push((
            Say::Platinum,
            HIT + if cls { 620.0 } else { 120.0 },
            never,
            true,
            18.0,
            76.0,
            false,
        ));
    }
    let words = lines
        .into_iter()
        .filter(|line| t > line.1 && t < line.2 + 220.0)
        .map(|(say, from, to, bright, size, column, eye)| {
            let rise = |delay: f32| out_c(seg(t, from + delay, from + delay + 360.0));
            let go = seg(t, to, to + 220.0);
            let width = w - text_x - end_r - column - 8.0;
            if cls {
                let roll = -70.0 * in_c(seg(t, to, to + 120.0));
                Words {
                    say,
                    from,
                    typed: seg(t, from + 40.0, from + 280.0),
                    clock: (t - from - 300.0).clamp(-1.0, 1_600.0),
                    bright,
                    size,
                    eye: false,
                    w: width,
                    o: [1.0, 1.0],
                    y: [roll, roll],
                }
            } else {
                let y = |delay: f32| 14.0 * (1.0 - rise(delay)) - 14.0 * in_c(go);
                Words {
                    say,
                    from,
                    typed: 1.0,
                    clock: 0.0,
                    bright,
                    size,
                    eye,
                    w: width,
                    o: [rise(0.0) * (1.0 - go), rise(80.0) * (1.0 - go)],
                    y: [y(0.0), y(80.0)],
                }
            }
        })
        .collect();

    let end_in = out_c(seg(t, look.txt + 80.0, look.txt + 460.0));
    let prog = out_c(seg(t, look.txt + 160.0, look.txt + 1_100.0));
    let pct = spec
        .percent
        .map(|p| (p as f32 * prog).round() as u32)
        .unwrap_or(0);
    let rar_in = out_c(seg(t, b_start + 120.0, b_start + 480.0));
    let rar_go = if plat {
        seg(t, LIT + 180.0, LIT + 380.0)
    } else {
        0.0
    };

    let roll = if plat {
        if let Some(total) = spec.tail {
            let icons = spec.others as i64 + 1;
            let counted = if total == icons {
                ran.floor() as i64
            } else {
                (f64::from(ran) / icons as f64 * total as f64).floor() as i64
            };
            vec![counted.clamp(0, (total - 1).max(0)), total]
        } else {
            Vec::new()
        }
    } else {
        spec.roll.clone()
    };
    let roll_t = if plat {
        back(seg(t, HIT, HIT + 380.0), 0.9)
    } else if n > 0 {
        passed / n as f32
    } else {
        io(seg(t, roll_at.0, roll_at.1))
    };

    let lap_a = if plat { HIT } else { look.open.1 - 160.0 };
    let lap = seg(t, lap_a, lap_a + 1_000.0);
    let mut lap_o = if tier > 0 && !cls { sin_pi(lap) } else { 0.0 };
    let mut lap_off = -100.0 * io(lap) - 20.0;
    if plat && !cls && t > lap_a {
        lap_o = seg(t, lap_a, lap_a + 300.0) * if out { 1.0 - seg(o, 0.0, 0.3 * d) } else { 1.0 };
        lap_off = -((t - lap_a) / 28.0);
    }
    if tier == 1 && out && !cls {
        lap_o = sin_pi(seg(o, 0.0, 0.5 * d));
        lap_off = 100.0 * io(seg(o, 0.0, 0.5 * d));
    }
    if lap_o <= 0.0 {
        lap_off = 0.0;
    }
    let shine_a = if plat { HIT + 160.0 } else { look.txt + 60.0 };
    let shine = if tier > 0 && !cls {
        seg(t, shine_a, shine_a + 840.0)
    } else {
        0.0
    };

    let mark_w = if done {
        62.0
    } else if tier > 0 {
        44.0
    } else {
        40.0
    };
    let gl = if out { sin_pi(seg(o, 0.8 * d, d)) } else { 0.0 };
    let reveal = if spec.hidden {
        seg(t, look.flip.1 + 80.0, look.flip.1 + 760.0)
    } else {
        1.0
    };
    let flash_at = if done {
        HIT
    } else if push {
        on_at
    } else {
        (look.flip.0 + look.flip.1) / 2.0
    };
    let mut flash = if tier > 0 && !cls && !out && t >= flash_at {
        (if done { 1.0 } else { 0.85 }) * (1.0 - seg(t, flash_at, flash_at + 260.0))
    } else {
        0.0
    };
    if fx == Fx::Iris && !out && t >= 520.0 && spec.pic {
        flash = 0.95 * (1.0 - seg(t, 520.0, 760.0));
    }
    let lim = spec.lim;

    let mut stripes = Vec::new();
    let mut stripes_settled = cls;
    if cls {
        for (i, &color) in STRIPES.iter().enumerate() {
            let fi = i as f32;
            let at = run_at + fi * gap;
            let back5 = (4.0 - fi) * (snap - 360.0) / 4.0;
            let u = if off {
                1.0 - in_c(seg(o, back5, back5 + 170.0))
            } else {
                out_expo(seg(t, at - 140.0, at + 460.0))
            };
            stripes_settled &= u >= 0.999;
            if u <= 0.0 {
                continue;
            }
            let m = (1.0 + 2.4 * (1.0 - u)) * h / 72.0 * std::f32::consts::SQRT_2;
            let a = (4.0 + 4.6 * fi) * m;
            let b = a + 3.6 * m;
            let x = w - (w + 150.0) * (1.0 - u);
            stripes.push((
                [(x - a, 0.0), (x - a + h, h), (x - b + h, h), (x - b, 0.0)],
                color,
            ));
        }
    }
    let wide = seg(t, on_at, on_at + 80.0);
    let tall = out_c(seg(t, on_at + 80.0, on_at + 230.0));
    let shut = if off {
        in_c(seg(o, snap - 190.0, snap))
    } else {
        0.0
    };
    let thin = if off {
        io(seg(o, snap, snap + 110.0))
    } else {
        0.0
    };
    let line_w = if off && o >= snap - 60.0 {
        w * (1.0 - thin)
    } else {
        0.0
    };
    if off {
        flash = 0.95 * shut;
    }
    let swap = if plat {
        LIT + 180.0
    } else {
        roll_time.unwrap_or(-1_000.0)
    };
    let on5 = BARS[tier];
    let (mut snow, mut tear) = (0.0_f32, 0.0_f32);
    let mut bars = Vec::new();
    let mut copper = Vec::new();
    if cls {
        let clear = (look.txt + 60.0).max(on5.map(|b| b.1).unwrap_or(0.0));
        snow = 0.045
            + if t >= look.open.0 {
                0.9 * (1.0 - seg(t, clear, clear + 300.0))
            } else {
                0.0
            };
        snow = snow.max(0.85 * pulse(t, swap - 40.0, 40.0, 200.0));
        tear = (0.5 * pulse(t, clear, 30.0, 300.0)).max(0.6 * pulse(t, swap - 40.0, 40.0, 240.0));
        if let Some(on5) = on5 {
            if tier == 1 {
                tear = tear.max(pulse(t, on5.0, 30.0, 460.0));
            }
            if tier == 2 {
                tear = tear
                    .max(0.7 * seg(t, 460.0, 900.0) * if t < on5.0 { 1.0 } else { 0.0 })
                    .max(1.25 * pulse(t, on5.0, 20.0, 760.0));
            }
        }
        if plat {
            if t > HIT - 400.0 && t < HIT {
                tear = tear.max(0.3 * seg(t, HIT - 400.0, HIT));
            }
            let rising = if t > RUN.0 && t < HIT {
                0.16 * seg(t, RUN.0, HIT)
            } else {
                0.0
            };
            snow = snow
                .max(0.95 * pulse(t, HIT - 30.0, 30.0, 420.0))
                .max(rising);
            tear = tear.max(1.5 * pulse(t, HIT, 20.0, 900.0));
        }
        if off {
            snow = snow.max(0.8 * seg(o, snap - 330.0, snap - 120.0));
            tear = tear.max(0.9 * seg(o, 0.0, snap - 120.0));
        }
        if let Some(on5) = on5
            && t >= on5.0
            && t < on5.1
        {
            for (i, &color) in STRIPES.iter().enumerate() {
                let w5 = tray_w / 5.0;
                let top = (h * 0.74).round();
                let x = i as f32 * w5;
                bars.push(Bar {
                    x,
                    y: 0.0,
                    w: w5 + 0.5,
                    h: top,
                    color,
                });
                bars.push(Bar {
                    x,
                    y: top,
                    w: w5 + 0.5,
                    h: h - top,
                    color: if i % 2 != 0 { 0x0b0c0e } else { STRIPES[4 - i] },
                });
            }
        }
        if plat && t >= HIT && !off {
            let cu = seg(t, HIT, HIT + 60.0) * (1.0 - seg(t, HIT + 900.0, HIT + 1_700.0));
            if cu > 0.0 {
                for (i, &color) in STRIPES.iter().enumerate() {
                    let y = h / 2.0 - 7.0 + h * 0.42 * ((t - HIT) / 170.0 - i as f32 * 0.44).sin();
                    copper.push((y, color, 0.9 * cu));
                }
            }
        }
    }
    let tearing = tear > 0.02;
    let whole_snow = plat && t > HIT - 40.0 && t < HIT + 420.0;
    let fan_out = back(seg(t, 560.0, 1_000.0), 1.6)
        * if out {
            1.0 - seg(o, 0.2 * d, 0.5 * d)
        } else {
            1.0
        };

    let dots = if typing > 0.0 {
        (0..3)
            .map(|j| {
                let j = j as f32;
                (
                    text_x + 2.0 + j * 13.0,
                    h / 2.0 - 4.0 - 5.0 * ((t - 760.0) / 95.0 - j * 0.9).sin().max(0.0),
                    typing * 0.9,
                )
            })
            .collect()
    } else {
        Vec::new()
    };

    let show_mark = if done {
        true
    } else if push {
        t < on_at + 70.0 || !has_second
    } else if fx != Fx::None {
        rev < 1.0 || fx == Fx::Coil || !spec.pic
    } else {
        !second
    };
    let show_pic = spec.pic
        && !done
        && if fx != Fx::None {
            rev > 0.0 && fx != Fx::Tiles && fx != Fx::Coil
        } else {
            second
        };

    Frame {
        slow: Slow {
            metal_angle: if cls {
                135.0
            } else {
                128.0 + 90.0 * out_c(seg(t, 300.0, 2_600.0)) + t * 0.018
            },
            art_y: 0.25 + 0.5 * seg(t, HIT, 9_700.0),
            scan_y: if cls {
                ((t % 2_600.0) / 2_600.0) * (h + 90.0) - 40.0
            } else {
                0.0
            },
            noise: if cls {
                ((t / 45.0).floor().max(0.0) as u32) % 4
            } else {
                0
            },
        },
        x0,
        w,
        h,
        sw,
        sh,
        seal_x,
        tray_w,
        dx,
        dy,
        rot,
        sx: s * sx,
        sy: s * sy,
        shrink,
        seal_o,
        kick,
        glow_x: cx + dx,
        glow_o: glow,
        glow_s: 0.7 + 0.6 * glow,
        done,
        face_sx: face.max(0.001),
        second,
        show_mark,
        show_pic,
        mark_w,
        mark_rot: if fx == Fx::Coil {
            360.0 * io(seg(t, 620.0, 1_180.0))
        } else {
            0.0
        },
        heads,
        body_o: if done {
            seg(t, HIT + 20.0, HIT + 140.0) * if out { 1.0 - seg(o, 0.86 * d, d) } else { 1.0 }
        } else {
            1.0
        },
        shards,
        arcs,
        icons,
        trails,
        ripples,
        tiles,
        rows,
        words,
        dots,
        ring1: (
            k100 * (1.0 + 1.0 * out_c(r1)),
            if r1 > 0.0 { 0.9 * (1.0 - r1) } else { 0.0 },
        ),
        ring2: (
            k100 * (1.0 + 1.5 * out_c(r2)),
            if r2 > 0.0 { 0.7 * (1.0 - r2) } else { 0.0 },
        ),
        text_x,
        txt_o: txt_out,
        txt_x: if out {
            -18.0 * in_c(seg(o, 0.0, 0.26 * d))
        } else {
            0.0
        },
        end_r,
        end_o: (if plat {
            out_c(seg(t, LIT + 300.0, LIT + 620.0))
        } else {
            end_in
        }) * txt_out,
        end_x: if cls {
            0.0
        } else if plat {
            16.0 * (1.0 - out_c(seg(t, LIT + 300.0, LIT + 620.0)))
        } else {
            16.0 * (1.0 - end_in)
        },
        pts: (spec.points.unwrap_or(0) as f32 * prog).round() as i64,
        pts_o: match (spec.points, roll_time) {
            (Some(_), Some(roll)) => end_in * (1.0 - seg(t, roll, roll + 220.0)),
            _ => 0.0,
        },
        rar_o: if spec.rarity {
            rar_in * (1.0 - rar_go) * txt_out
        } else {
            0.0
        },
        rar_y: 14.0 * (1.0 - rar_in) - 14.0 * in_c(rar_go),
        pct,
        arc: spec.percent.unwrap_or(0) as f32 / 100.0 * prog,
        roll_y: if roll.len() > 1 {
            -34.0 * (roll.len() - 1) as f32 * roll_t
        } else {
            0.0
        },
        roll,
        art_o: seg(t, HIT, HIT + 500.0),
        lap_off,
        lap_o,
        shine_x: if shine > 0.0 && shine < 1.0 {
            -90.0 + (w + 120.0) * io(shine)
        } else {
            0.0
        },
        shine_o: if shine > 0.0 && shine < 1.0 { 1.0 } else { 0.0 },
        lead_o: if !out && !cls && open > 0.0 && anchor < 1.0 {
            1.0 - seg(t, look.open.1 - 220.0, look.open.1 + 120.0)
        } else {
            0.0
        },
        pic_o: if fx == Fx::Ripple || fx == Fx::Climb {
            cl(rev * 5.0)
        } else {
            1.0
        },
        pic_ty: if fx == Fx::Climb {
            110.0 * (1.0 - back(rev, 1.1))
        } else {
            0.0
        },
        pic_s: if tier > 0 {
            1.0 + 0.16 * (1.0 - reveal)
        } else if fx == Fx::Ripple {
            0.45 + 0.55 * back(rev, 1.6)
        } else if fx == Fx::Iris {
            1.25 - 0.25 * rev
        } else {
            1.0
        },
        pic_clip: if fx == Fx::Fill {
            Clip::Fill(rev * lim)
        } else if fx == Fx::Iris && rev < 1.0 {
            Clip::Iris(2.4 * rev, 70.0 * (1.0 - rev))
        } else {
            Clip::None
        },
        reveal,
        line_y: 8.0 + 56.0 * (1.0 - rev * lim),
        line_o: if fx != Fx::Fill || !spec.pic {
            0.0
        } else if spec.halted && !out {
            cl(rev * 8.0)
        } else if rev > 0.0 && rev < 1.0 {
            cl(rev * 8.0) * (1.0 - seg(rev, 0.9, 1.0))
        } else {
            0.0
        },
        ghost_o: if spec.halted && spec.pic {
            cl(rev * 2.0)
        } else {
            0.0
        },
        fan: std::array::from_fn(|i| {
            let k = i as f32 - 1.0;
            Fan {
                dx: k * 8.0 * fan_out,
                dy: k.abs() * 2.0 * fan_out,
                deg: k * 11.0 * fan_out,
            }
        }),
        flash,
        glint_o: gl,
        glint_s: (if tier == 0 {
            0.32
        } else {
            0.5 + tier as f32 * 0.17
        }) * gl,
        glint_v: if tier == 0 {
            0.0
        } else {
            (0.4 + tier as f32 * 0.2) * gl
        },
        glint_y: 110.0 + if n > 0 { rest } else { 0.0 },
        stripes_settled: stripes_settled && tray_w >= w,
        stripes,
        bars,
        copper,
        dither: cls && tier > 0,
        tear: if tearing { tear } else { 0.0 },
        tear_seed: if tearing {
            1 + ((t / 60.0).floor() as u32) % 90
        } else {
            0
        },
        snow,
        badge_snow: if whole_snow { snow } else { 0.0 },
        noise_o: if push {
            0.95 * (1.0 - seg(t, on_at + 260.0, on_at + 520.0))
        } else {
            0.0
        },
        white_o: if push {
            1.0 - seg(t, on_at + 120.0, on_at + 380.0)
        } else {
            0.0
        },
        tube_scale: if push {
            (wide.max(0.02), 0.03 + 0.97 * tall)
        } else {
            (1.0, 1.0)
        },
        glass_o: if cls {
            seg(t, on_at - 30.0, on_at)
        } else {
            0.0
        },
        badge_o: if cls {
            seal_o * seg(t, on_at - 30.0, on_at)
        } else {
            0.0
        },
        snap_o: 0.95 * shut,
        card_o: if off && o >= snap { 0.0 } else { 1.0 },
        shut,
        line_l: x0 + w / 2.0 - line_w / 2.0,
        line_w,
        shut_o: if off {
            if o < snap {
                seg(o, snap - 60.0, snap)
            } else {
                1.0 - seg(o, snap + 80.0, snap + 125.0)
            }
        } else {
            0.0
        },
        dot_o: if off {
            seg(o, snap + 50.0, snap + 100.0) * (1.0 - seg(o, snap + 120.0, d))
        } else {
            0.0
        },
        accent: tone.accent,
        light: if spec.err { ERROR } else { tone.light },
        edge: if lifted > 0.0 {
            (0xffffff, 0.16 + 0.5 * lifted)
        } else {
            tone.edge
        },
    }
}
