//! The in-game performance metrics: how fast the game draws and how hard the
//! machine works, in four levels of detail. A figure this machine cannot
//! give is left out, and one that needs attention is marked.

use std::sync::Arc;

use gpui::{
    Bounds, Div, FontWeight, PaintQuad, ParentElement, PathBuilder, Pixels, RenderImage,
    SharedString, Styled, Window, canvas, div, img, point, px, relative, rgb, rgba, size,
};
use hydra_launch::overlay::{Api, SessionHandle, SlotSnapshot, tick_ms};
use hydra_perf::{
    frames::{Pacing, Summary},
    system::{Reading, Sampler, Wanted},
};

use crate::app::{tr, tr_with};
use crate::theme;

use super::route::leading;

pub const LEVELS: u8 = 4;

static HEAD: &[u8] = include_bytes!("../../../../assets/overlay/rascal-head.png");
const HEAD_ASPECT: f32 = 160.0 / 125.0;
const DISPLAY_FONT: &str = "Gasoek One";
/// How far, in the display font's sizes, the unit beside the frame rate is
/// raised to sit on the digits' baseline.
const UNIT_LIFT: f32 = 0.16;

const YELLOW: u32 = 0xf3bc14;
const WHITE: u32 = 0xffffff;
const BLACK: u32 = 0x111111;
const LABEL: u32 = 0xd4d4d4;
/// The colour of each part's name, the same on every level.
const GPU: u32 = 0x74c8f7;
const CPU: u32 = 0x8fdd7e;
const MEMORY: u32 = 0xffa552;
const GAME: u32 = 0xcdb0ff;
/// Behind a figure that needs attention.
const ALARM: u32 = 0xff6a5e;
const PANEL: u32 = 0x111111c7;
const RULE: u32 = 0xffffff2e;
const TRACK: u32 = 0xffffff33;
const GUIDE: u32 = 0xffffff6b;
const RADIUS: f32 = 6.0;
const TEXT: f32 = 13.0;
const LINE: f32 = 17.0;
const EMPTY: &str = "—";

const FRAME_60_MS: f32 = 1000.0 / 60.0;
const FRAME_30_MS: f32 = 1000.0 / 30.0;
/// The graph's top is never below this, so a steady game draws a flat line.
const GRAPH_MIN_TOP_MS: f32 = 36.0;
const GRAPH_MAX_TOP_MS: f32 = 100.0;
const GRAPH_HEADROOM: f32 = 1.1;
const GRAPH_INSET: f32 = 2.0;
const DASH: f32 = 3.0;
const SPIKE_MARK: f32 = 5.0;

const BADGE: (f32, f32) = (120.0, 32.0);
const STRIP_HEIGHT: f32 = 28.0;
const STRIP_GRAPH: (f32, f32) = (160.0, 20.0);
/// The strip drops figures when it is narrower than these.
const STRIP_ROOMY: f32 = 1240.0;
const STRIP_TIGHT: f32 = 960.0;
const PANEL_SIZE: (f32, f32) = (272.0, 292.0);
const PANEL_GRAPH: (f32, f32) = (248.0, 36.0);
const FULL_SIZE: (f32, f32) = (568.0, 278.0);
const FULL_GRAPH: (f32, f32) = (544.0, 50.0);
const COLUMN_WIDTH: f32 = 258.0;
/// One point of the graph per this many pixels.
const STRIP_STEP: f32 = 2.0;
const FULL_STEP: f32 = 3.0;

/// The columns a part's load, power, temperature and clock share.
const CELLS: [f32; 4] = [40.0, 56.0, 48.0, 74.0];
const CORE_BAR: f32 = 26.0;
const CORE_BAR_HEIGHT: f32 = 20.0;
const CORE_GAP: f32 = 4.0;
const CORE_GAP_DENSE: f32 = 2.0;
const CORE_GROUP_GAP: f32 = 8.0;

const BYTES_PER_GB: f64 = 1024.0 * 1024.0 * 1024.0;
const MINUTES_PER_HOUR: u32 = 60;
const MHZ_PER_GHZ: f32 = 1000.0;

/// A frame this many times the spike limit is a hitch worth an alarm.
const HITCH_RATIO: f32 = 2.0;
/// How many of the latest frames a hitch stays marked for.
const HITCH_FRAMES: usize = 45;
/// The slowest 1% this far below the frame rate means stutter.
const LOW_SHARE: f32 = 0.5;
const GPU_HOT: f32 = 90.0;
const CPU_HOT: f32 = 95.0;
const MEMORY_FULL: f64 = 0.95;
const BATTERY_LOW: f32 = 15.0;

/// The room a level takes at the game's top left corner, in the overlay's
/// own pixels. The one-line strip spans the `width` of the game.
pub fn extent(level: u8, width: f32) -> (f32, f32) {
    match level {
        1 => BADGE,
        2 => (width, STRIP_HEIGHT),
        3 => PANEL_SIZE,
        _ => FULL_SIZE,
    }
}

/// How many points a level's graph has: one per frame, the latest last, so
/// the line moves on with every frame the game draws.
fn graph_points(level: u8) -> usize {
    (match level {
        2 => STRIP_GRAPH.0 / STRIP_STEP,
        3 => PANEL_GRAPH.0 / STRIP_STEP,
        4 => FULL_GRAPH.0 / FULL_STEP,
        _ => 0.0,
    }) as usize
}

struct Cursor {
    pid: u32,
    nonce: u32,
    next: u32,
}

/// Follows one game's frame times and the machine's sensors.
#[derive(Default)]
pub struct Meter {
    pacing: Pacing,
    cursor: Option<Cursor>,
    times: Vec<u32>,
    sampler: Option<(Wanted, Sampler)>,
    head: Option<Arc<RenderImage>>,
}

impl Meter {
    /// Takes in the frames the game drew since the last call. Call it more
    /// often than the game fills its record of them.
    pub fn follow(&mut self, session: &SessionHandle) -> Option<SlotSnapshot> {
        let now = tick_ms();
        let held = self
            .cursor
            .as_ref()
            .map(|cursor| (cursor.pid, cursor.nonce));
        let Some(slot) = leading(session.slots(), held, now) else {
            self.forget();
            return None;
        };
        let since = self
            .cursor
            .as_ref()
            .filter(|cursor| cursor.pid == slot.pid && cursor.nonce == slot.nonce)
            .map(|cursor| cursor.next);
        if since.is_none() {
            self.pacing.clear();
        }
        self.times.clear();
        let Some(read) = session.frame_times(&slot, since, &mut self.times) else {
            self.forget();
            return None;
        };
        for micros in self.times.drain(..) {
            self.pacing.push(micros);
        }
        self.cursor = Some(Cursor {
            pid: slot.pid,
            nonce: slot.nonce,
            next: read.next,
        });
        Some(slot)
    }

    fn forget(&mut self) {
        self.cursor = None;
        self.pacing.clear();
    }

    /// Nothing is shown: stops reading the machine.
    pub fn rest(&mut self) {
        self.forget();
        self.sampler = None;
    }

    /// Moves the graph of `info` on to the latest frames and leaves its
    /// figures as they are. `false` when that changes nothing.
    pub fn advance(&self, info: &mut Info) -> bool {
        let columns = self.pacing.recent(graph_points(info.level));
        let moved = columns != info.columns;
        info.columns = columns;
        moved
    }

    pub fn info(&mut self, level: u8, slot: Option<&SlotSnapshot>) -> Info {
        let reading = if level >= 2 {
            let wanted = Wanted {
                cores: level >= 4,
                power: true,
                fan: level >= 4,
                clocks: level >= 3,
                process: slot.map(|slot| slot.pid),
            };
            let (held, sampler) = self
                .sampler
                .get_or_insert_with(|| (wanted, Sampler::start(wanted)));
            if *held != wanted {
                sampler.set_wanted(wanted);
                *held = wanted;
            }
            sampler.latest()
        } else {
            self.sampler = None;
            Reading::default()
        };
        let points = graph_points(level);
        if self.head.is_none() {
            self.head = head();
        }
        let (api, resolution) = slot.map_or((None, None), |slot| {
            let name = match slot.api {
                Api::Dx9 => "DirectX 9",
                Api::Dx10 => "DirectX 10",
                Api::Dx11 => "DirectX 11",
                Api::Dx12 => "DirectX 12",
                Api::Vulkan => "Vulkan",
                Api::OpenGL => "OpenGL",
                Api::None => "",
            };
            let api = (!name.is_empty()).then(|| {
                if slot.pointer_bits == 0 {
                    name.to_string()
                } else {
                    format!("{name}, {}-bit", slot.pointer_bits)
                }
            });
            let resolution = (slot.backbuffer_width > 0 && slot.backbuffer_height > 0)
                .then(|| format!("{} × {}", slot.backbuffer_width, slot.backbuffer_height));
            (api, resolution)
        });
        Info {
            level,
            summary: self.pacing.summary(),
            columns: self.pacing.recent(points),
            reading,
            api,
            resolution,
            head: self.head.clone(),
        }
    }
}

fn head() -> Option<Arc<RenderImage>> {
    hydra_media::images::open_bytes(HEAD).map(|image| crate::images::render_image(image.to_rgba8()))
}

#[derive(Clone)]
pub struct Info {
    level: u8,
    summary: Option<Summary>,
    columns: Vec<Option<f32>>,
    reading: Reading,
    api: Option<String>,
    resolution: Option<String>,
    head: Option<Arc<RenderImage>>,
}

/// Which figures need attention.
#[derive(Clone, Copy, Default)]
struct Alarms {
    frame: bool,
    low: bool,
    gpu: bool,
    cpu: bool,
    video_memory: bool,
    battery: bool,
}

fn percent(value: f32) -> String {
    format!("{value:.0}%")
}

fn degrees(value: f32) -> String {
    format!("{value:.0}°C")
}

fn watts(value: f32) -> String {
    format!("{value:.1} W")
}

fn milliseconds(value: f32) -> String {
    format!("{value:.1} ms")
}

fn gigahertz(megahertz: u32) -> String {
    format!("{:.1} GHz", megahertz as f32 / MHZ_PER_GHZ)
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / BYTES_PER_GB)
}

fn of_gigabytes(bytes: u64) -> SharedString {
    tr_with(
        "overlay_metrics.of",
        &[(
            "value",
            format!("{:.0} GB", bytes as f64 / BYTES_PER_GB).into(),
        )],
    )
}

fn time_left(minutes: u32) -> SharedString {
    if minutes < MINUTES_PER_HOUR {
        return tr_with(
            "overlay_metrics.minutes",
            &[("minutes", minutes.to_string().into())],
        );
    }
    tr_with(
        "overlay_metrics.hours_minutes",
        &[
            ("hours", (minutes / MINUTES_PER_HOUR).to_string().into()),
            ("minutes", (minutes % MINUTES_PER_HOUR).to_string().into()),
        ],
    )
}

fn shell() -> Div {
    div()
        .flex_none()
        .bg(rgba(PANEL))
        .font_family(theme::FONT)
        .text_size(px(TEXT))
        .line_height(px(LINE))
        .text_color(rgb(WHITE))
        .whitespace_nowrap()
}

fn label(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .text_color(rgb(color))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A figure, on the alarm colour when it needs attention.
fn figure(text: impl Into<SharedString>, weight: FontWeight, alarm: bool) -> Div {
    let figure = div().flex_none().font_weight(weight).child(text.into());
    if alarm {
        figure
            .px(px(4.0))
            .rounded(px(2.0))
            .bg(rgb(ALARM))
            .text_color(rgb(BLACK))
    } else {
        figure
    }
}

fn bold(text: impl Into<SharedString>) -> Div {
    figure(text, FontWeight::BOLD, false)
}

fn plain(text: impl Into<SharedString>) -> Div {
    figure(text, FontWeight::SEMIBOLD, false)
}

/// A column `width` wide with its figure at the right.
fn cell(width: f32, figure: Option<Div>) -> Div {
    div()
        .flex()
        .flex_none()
        .justify_end()
        .w(px(width))
        .children(figure)
}

fn rule() -> Div {
    div().flex_none().h(px(1.0)).bg(rgba(RULE))
}

fn bar(share: f32, color: u32) -> Div {
    div().h(px(3.0)).bg(rgba(TRACK)).child(
        div()
            .h_full()
            .w(relative(share.clamp(0.0, 1.0)))
            .bg(rgb(color)),
    )
}

/// A name at the left and what belongs to it at the right.
fn pair(name: SharedString, color: u32, values: Vec<Div>) -> Div {
    div()
        .flex()
        .justify_between()
        .gap(px(8.0))
        .h(px(LINE))
        .child(label(name, color))
        .child(div().flex().flex_none().gap(px(8.0)).children(values))
}

fn graph_top(columns: &[Option<f32>]) -> f32 {
    let peak = columns.iter().flatten().copied().fold(0.0, f32::max);
    (peak * GRAPH_HEADROOM).clamp(GRAPH_MIN_TOP_MS, GRAPH_MAX_TOP_MS)
}

/// How far down a graph of `height` a frame time sits.
fn graph_y(ms: f32, top: f32, height: f32) -> f32 {
    GRAPH_INSET + (height - GRAPH_INSET * 2.0) * (1.0 - (ms / top).clamp(0.0, 1.0))
}

fn paint_graph(
    bounds: Bounds<Pixels>,
    columns: &[Option<f32>],
    top: f32,
    spike_ms: Option<f32>,
    guides: &[f32],
    window: &mut Window,
) {
    let origin = bounds.origin;
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    for guide in guides {
        let y = origin.y + px(graph_y(*guide, top, height));
        let mut x = 0.0;
        while x < width {
            window.paint_quad(
                PaintQuad::new(Bounds::new(
                    point(origin.x + px(x), y),
                    size(px(DASH.min(width - x)), px(1.0)),
                ))
                .background(rgba(GUIDE)),
            );
            x += DASH * 2.0;
        }
    }
    if columns.is_empty() {
        return;
    }
    let step = width / columns.len() as f32;
    let at = |index: usize, ms: f32| {
        point(
            origin.x + px(step * (index as f32 + 0.5)),
            origin.y + px(graph_y(ms, top, height)),
        )
    };
    let mut line = PathBuilder::stroke(px(1.5));
    let mut joined = false;
    let mut drawn = false;
    for (index, value) in columns.iter().enumerate() {
        let Some(value) = value else {
            joined = false;
            continue;
        };
        if joined {
            line.line_to(at(index, *value));
            drawn = true;
        } else {
            line.move_to(at(index, *value));
        }
        joined = true;
    }
    if drawn && let Ok(line) = line.build() {
        window.paint_path(line, rgb(YELLOW));
    }
    let Some(spike_ms) = spike_ms else {
        return;
    };
    for (index, value) in columns.iter().enumerate() {
        let Some(value) = value.filter(|value| *value > spike_ms) else {
            continue;
        };
        let peak = at(index, value);
        let before = index
            .checked_sub(1)
            .and_then(|index| Some(at(index, columns[index]?)));
        let after = columns
            .get(index + 1)
            .copied()
            .flatten()
            .map(|value| at(index + 1, value));
        if before.is_some() || after.is_some() {
            let mut mark = PathBuilder::stroke(px(2.0));
            mark.move_to(before.unwrap_or(peak));
            if before.is_some() {
                mark.line_to(peak);
            }
            if let Some(after) = after {
                mark.line_to(after);
            }
            if let Ok(mark) = mark.build() {
                window.paint_path(mark, rgb(WHITE));
            }
        }
        let half = px(SPIKE_MARK / 2.0);
        window.paint_quad(
            PaintQuad::new(Bounds::new(
                peak - point(half, half),
                size(px(SPIKE_MARK), px(SPIKE_MARK)),
            ))
            .background(rgb(WHITE)),
        );
    }
}

impl Info {
    /// Made-up figures, to look at a level without a game (dev.rs).
    pub fn sample(level: u8) -> Self {
        const GB: u64 = 1024 * 1024 * 1024;
        let points = graph_points(level);
        let columns = (0..points)
            .map(|index| {
                Some(if index == points * 3 / 10 {
                    32.6
                } else if index == points * 78 / 100 {
                    25.4
                } else {
                    15.6 + (index * 7 % 11) as f32 * 0.2
                })
            })
            .collect();
        Self {
            level,
            summary: Some(Summary {
                fps: 58.0,
                frame_ms: 17.2,
                low_1: Some(44.0),
                low_01: Some(31.0),
                min_ms: 14.9,
                max_ms: 32.6,
                spikes: 2,
                spike_ms: 25.0,
            }),
            columns,
            reading: Reading {
                cpu_name: Some("AMD Ryzen 7 7800X3D".into()),
                gpu_name: Some("NVIDIA GeForce RTX 4070 SUPER".into()),
                cpu_load: Some(47.0),
                cores: vec![72.0, 66.0, 78.0, 55.0, 70.0, 49.0, 31.0, 22.0],
                core_clocks: vec![4400, 4300, 4400, 4100, 4300, 4000, 3200, 2900],
                performance_cores: None,
                cpu_temperature: Some(61.0),
                cpu_power: Some(9.8),
                cpu_clock: Some(4400),
                gpu_load: Some(91.0),
                gpu_temperature: Some(68.0),
                gpu_power: Some(14.2),
                gpu_memory_used: Some(GB * 117 / 10),
                gpu_memory_total: Some(GB * 12),
                memory_used: Some(GB * 112 / 10),
                memory_total: Some(GB * 16),
                swap_used: Some(GB * 4 / 10),
                battery: Some(hydra_perf::system::Battery {
                    percent: 64.0,
                    charging: false,
                    watts: Some(27.6),
                    minutes_left: Some(100),
                }),
                fan_rpm: Some(3100),
            },
            api: Some("DirectX 12, 64-bit".into()),
            resolution: Some("1280 × 800".into()),
            head: head(),
        }
    }

    /// The metrics for a game `width` wide, in the overlay's own pixels.
    pub fn render(&self, width: f32) -> Div {
        let alarms = self.alarms();
        let body = match self.level {
            1 => self.badge(),
            2 => self.strip(width, alarms),
            3 => self.panel(alarms),
            _ => self.full(alarms),
        };
        div().flex().items_start().size_full().child(body)
    }

    fn alarms(&self) -> Alarms {
        let reading = &self.reading;
        let hitch = self.summary.is_some_and(|summary| {
            let limit = summary.spike_ms * HITCH_RATIO;
            let latest = self.columns.iter().rev().take(HITCH_FRAMES).flatten();
            latest.into_iter().any(|ms| *ms > limit)
        });
        let low = self.summary.is_some_and(|summary| {
            summary
                .low_1
                .is_some_and(|low| low < summary.fps * LOW_SHARE)
        });
        let full = reading
            .gpu_memory_used
            .zip(reading.gpu_memory_total)
            .is_some_and(|(used, total)| used as f64 >= total as f64 * MEMORY_FULL);
        Alarms {
            frame: hitch,
            low,
            gpu: reading.gpu_temperature.is_some_and(|hot| hot >= GPU_HOT),
            cpu: reading.cpu_temperature.is_some_and(|hot| hot >= CPU_HOT),
            video_memory: full,
            battery: reading
                .battery
                .is_some_and(|battery| !battery.charging && battery.percent <= BATTERY_LOW),
        }
    }

    /// The rascal and the frame rate.
    fn rate(&self, head: f32, text: f32, gap: f32) -> Div {
        let number = self.summary.map_or_else(
            || EMPTY.to_string(),
            |summary| format!("{:.0}", summary.fps),
        );
        let mut rate = div().flex().flex_none().items_center().gap(px(gap));
        if let Some(image) = &self.head {
            rate = rate.child(
                img(image.clone())
                    .flex_none()
                    .w(px(head))
                    .h(px(head / HEAD_ASPECT)),
            );
        }
        rate.child(
            div()
                .flex()
                .items_end()
                .gap(px(4.0))
                .child(
                    div()
                        .font_family(DISPLAY_FONT)
                        .text_size(px(text))
                        .line_height(px(text))
                        .text_color(rgb(YELLOW))
                        .child(number),
                )
                .child(bold(tr("overlay_metrics.fps")).mb(px(text * UNIT_LIFT))),
        )
    }

    fn frame_time(&self, alarm: bool) -> Div {
        let text = self.summary.map_or_else(
            || EMPTY.to_string(),
            |summary| milliseconds(summary.frame_ms),
        );
        figure(text, FontWeight::BOLD, alarm)
    }

    fn low(&self, value: impl Fn(&Summary) -> Option<f32>, alarm: bool) -> Div {
        let text = self
            .summary
            .as_ref()
            .and_then(value)
            .map_or_else(|| EMPTY.to_string(), |fps| format!("{fps:.0}"));
        figure(text, FontWeight::BOLD, alarm)
    }

    fn graph(&self, (width, height): (f32, f32), guides: &'static [f32]) -> Div {
        let top = graph_top(&self.columns);
        let columns = self.columns.clone();
        let spike_ms = self.summary.map(|summary| summary.spike_ms);
        let plot = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                paint_graph(bounds, &columns, top, spike_ms, guides, window);
            },
        )
        .w(px(width))
        .h(px(height));
        div().flex_none().w(px(width)).h(px(height)).child(plot)
    }

    fn has_gpu(&self) -> bool {
        let reading = &self.reading;
        reading.gpu_load.is_some()
            || reading.gpu_power.is_some()
            || reading.gpu_temperature.is_some()
    }

    /// A part's name, then its load, power, temperature and clock in the
    /// columns both parts share.
    fn part(
        title: SharedString,
        color: u32,
        name: Option<&String>,
        figures: [Option<Div>; 4],
    ) -> Div {
        let mut heading = div()
            .flex()
            .gap(px(7.0))
            .h(px(LINE))
            .child(label(title, color));
        if let Some(name) = name {
            heading = heading.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_color(rgb(LABEL))
                    .truncate()
                    .child(name.clone()),
            );
        }
        let mut row = div().flex().justify_between().h(px(LINE));
        for (figure, width) in figures.into_iter().zip(CELLS) {
            row = row.child(cell(width, figure));
        }
        div().child(heading).child(row)
    }

    fn gpu(&self, alarms: Alarms) -> Option<Div> {
        let reading = &self.reading;
        self.has_gpu().then(|| {
            Self::part(
                tr("overlay_metrics.gpu"),
                GPU,
                reading.gpu_name.as_ref(),
                [
                    reading.gpu_load.map(|load| bold(percent(load))),
                    reading.gpu_power.map(|power| plain(watts(power))),
                    reading
                        .gpu_temperature
                        .map(|hot| figure(degrees(hot), FontWeight::SEMIBOLD, alarms.gpu)),
                    None,
                ],
            )
        })
    }

    fn cpu(&self, alarms: Alarms) -> Option<Div> {
        let reading = &self.reading;
        reading.cpu_load.map(|load| {
            Self::part(
                tr("overlay_metrics.cpu"),
                CPU,
                reading.cpu_name.as_ref(),
                [
                    Some(bold(percent(load))),
                    reading.cpu_power.map(|power| plain(watts(power))),
                    reading
                        .cpu_temperature
                        .map(|hot| figure(degrees(hot), FontWeight::SEMIBOLD, alarms.cpu)),
                    reading.cpu_clock.map(|clock| plain(gigahertz(clock))),
                ],
            )
        })
    }

    /// How much of a memory is used, of how much.
    fn memory(
        name: SharedString,
        used: Option<u64>,
        total: Option<u64>,
        alarm: bool,
    ) -> Option<Div> {
        let used = used?;
        let mut values = vec![figure(gigabytes(used), FontWeight::BOLD, alarm)];
        if let Some(total) = total {
            values.push(cell(64.0, Some(plain(of_gigabytes(total)))));
        }
        Some(pair(name, MEMORY, values))
    }

    fn video_memory(&self, alarms: Alarms) -> Option<Div> {
        Self::memory(
            tr("overlay_metrics.vram"),
            self.reading.gpu_memory_used,
            self.reading.gpu_memory_total,
            alarms.video_memory,
        )
    }

    fn system_memory(&self) -> Option<Div> {
        Self::memory(
            tr("overlay_metrics.ram"),
            self.reading.memory_used,
            self.reading.memory_total,
            false,
        )
    }

    fn share(used: Option<u64>, total: Option<u64>) -> Option<f32> {
        let (used, total) = used.zip(total)?;
        (total > 0).then(|| used as f32 / total as f32)
    }

    /// The battery's charge and, with `detail`, how long it lasts.
    fn battery(&self, alarms: Alarms, detail: bool) -> Option<Vec<Div>> {
        let battery = self.reading.battery?;
        let mut values = vec![figure(
            percent(battery.percent),
            FontWeight::BOLD,
            alarms.battery,
        )];
        if detail {
            values.extend(
                battery
                    .minutes_left
                    .map(|minutes| plain(time_left(minutes))),
            );
        }
        Some(values)
    }

    fn badge(&self) -> Div {
        shell()
            .flex()
            .items_center()
            .h(px(BADGE.1))
            .pl(px(8.0))
            .pr(px(12.0))
            .rounded_br(px(RADIUS))
            .child(self.rate(26.0, 23.0, 7.0))
    }

    fn strip(&self, width: f32, alarms: Alarms) -> Div {
        let roomy = width >= STRIP_ROOMY;
        let tight = width < STRIP_TIGHT;
        let group = |name: SharedString, color: u32, figures: Vec<Option<Div>>| {
            div()
                .flex()
                .flex_none()
                .gap(px(7.0))
                .child(label(name, color))
                .children(figures.into_iter().flatten())
        };
        let reading = &self.reading;
        let mut strip = shell()
            .flex()
            .items_center()
            .gap(px(if tight { 14.0 } else { 20.0 }))
            .w_full()
            .h(px(STRIP_HEIGHT))
            .pl(px(8.0))
            .pr(px(12.0))
            .overflow_hidden()
            .child(self.rate(23.0, 19.0, 6.0));
        if !tight {
            strip = strip.child(group(
                tr("overlay_metrics.low_1"),
                LABEL,
                vec![Some(self.low(|summary| summary.low_1, alarms.low))],
            ));
        }
        strip = strip.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .child(self.graph(STRIP_GRAPH, &[FRAME_60_MS]))
                .child(cell(56.0, Some(self.frame_time(alarms.frame)))),
        );
        if self.has_gpu() {
            strip = strip.child(group(
                tr("overlay_metrics.gpu"),
                GPU,
                vec![
                    reading.gpu_load.map(|load| bold(percent(load))),
                    reading
                        .gpu_power
                        .filter(|_| roomy)
                        .map(|power| plain(watts(power))),
                    reading
                        .gpu_temperature
                        .map(|hot| figure(degrees(hot), FontWeight::SEMIBOLD, alarms.gpu)),
                ],
            ));
        }
        if let Some(load) = reading.cpu_load {
            strip = strip.child(group(
                tr("overlay_metrics.cpu"),
                CPU,
                vec![
                    Some(bold(percent(load))),
                    reading
                        .cpu_power
                        .filter(|_| roomy)
                        .map(|power| plain(watts(power))),
                    reading
                        .cpu_temperature
                        .map(|hot| figure(degrees(hot), FontWeight::SEMIBOLD, alarms.cpu)),
                ],
            ));
        }
        if let Some(used) = reading.gpu_memory_used {
            strip = strip.child(group(
                tr("overlay_metrics.vram"),
                MEMORY,
                vec![Some(figure(
                    gigabytes(used),
                    FontWeight::BOLD,
                    alarms.video_memory,
                ))],
            ));
        }
        if let Some(used) = reading.memory_used.filter(|_| !tight) {
            strip = strip.child(group(
                tr("overlay_metrics.ram"),
                MEMORY,
                vec![Some(bold(gigabytes(used)))],
            ));
        }
        if let Some(values) = self.battery(alarms, roomy) {
            strip = strip.child(div().flex_1()).child(group(
                tr("overlay_metrics.battery"),
                LABEL,
                values.into_iter().map(Some).collect(),
            ));
        }
        strip
    }

    fn panel(&self, alarms: Alarms) -> Div {
        let stat = |name: SharedString, value: Div| {
            div()
                .flex()
                .justify_between()
                .gap(px(9.0))
                .child(label(name, LABEL))
                .child(value)
        };
        let mut panel = shell()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .w(px(PANEL_SIZE.0))
            .pt(px(8.0))
            .px(px(12.0))
            .pb(px(10.0))
            .rounded_br(px(RADIUS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
                    .child(self.rate(34.0, 32.0, 8.0))
                    .child(
                        div()
                            .flex_none()
                            .child(stat(
                                tr("overlay_metrics.low_1"),
                                self.low(|summary| summary.low_1, alarms.low),
                            ))
                            .child(stat(
                                tr("overlay_metrics.now"),
                                self.frame_time(alarms.frame),
                            )),
                    ),
            )
            .child(self.graph(PANEL_GRAPH, &[FRAME_60_MS]));
        if let Some(summary) = self.summary {
            panel = panel.child(pair(
                tr("overlay_metrics.frame_time"),
                LABEL,
                vec![plain(tr_with(
                    "overlay_metrics.range",
                    &[
                        ("min", format!("{:.1}", summary.min_ms).into()),
                        ("max", format!("{:.1}", summary.max_ms).into()),
                    ],
                ))],
            ));
        }
        panel = panel
            .child(rule())
            .children(self.gpu(alarms))
            .children(self.cpu(alarms));
        let memory: Vec<Div> = [self.video_memory(alarms), self.system_memory()]
            .into_iter()
            .flatten()
            .collect();
        if !memory.is_empty() {
            panel = panel.child(div().children(memory));
        }
        let mut last = Vec::new();
        if let Some(api) = &self.api {
            last.push(pair(
                tr("overlay_metrics.api"),
                GAME,
                vec![plain(api.clone())],
            ));
        }
        if let Some(values) = self.battery(alarms, true) {
            last.push(pair(tr("overlay_metrics.battery"), LABEL, values));
        }
        if !last.is_empty() {
            panel = panel.child(rule()).child(div().children(last));
        }
        panel
    }

    /// Every core's load and, where it fits, its clock.
    fn cores(&self) -> Option<Div> {
        let cores = &self.reading.cores;
        if cores.is_empty() {
            return None;
        }
        let clocks = &self.reading.core_clocks;
        let split = self
            .reading
            .performance_cores
            .filter(|performance| *performance > 0 && *performance < cores.len());
        let group_gap = if split.is_some() { CORE_GROUP_GAP } else { 0.0 };
        let fit = |gap: f32| {
            (COLUMN_WIDTH - group_gap - gap * (cores.len() - 1) as f32) / cores.len() as f32
        };
        let roomy = fit(CORE_GAP) >= CORE_BAR;
        let (width, gap) = if roomy {
            (fit(CORE_GAP), CORE_GAP)
        } else {
            (fit(CORE_GAP_DENSE).max(1.0), CORE_GAP_DENSE)
        };
        let clocked = roomy && clocks.len() == cores.len();
        let group = |from: usize, to: usize| {
            let mut bars = div().flex().flex_none().gap(px(gap));
            for index in from..to {
                let load = cores[index];
                let mut core = div().flex_none().w(px(width));
                if roomy {
                    core = core.child(
                        div()
                            .text_center()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{load:.0}")),
                    );
                }
                core = core.child(
                    div()
                        .flex()
                        .items_end()
                        .h(px(CORE_BAR_HEIGHT))
                        .bg(rgba(TRACK))
                        .child(
                            div()
                                .w_full()
                                .h(relative((load / 100.0).clamp(0.0, 1.0)))
                                .bg(rgb(CPU)),
                        ),
                );
                if clocked {
                    core = core.child(
                        div()
                            .text_center()
                            .text_color(rgb(LABEL))
                            .child(format!("{:.1}", clocks[index] as f32 / MHZ_PER_GHZ)),
                    );
                }
                bars = bars.child(core);
            }
            bars
        };
        let mut all = div().flex().gap(px(group_gap));
        all = match split {
            Some(performance) => all
                .child(group(0, performance))
                .child(group(performance, cores.len())),
            None => all.child(group(0, cores.len())),
        };
        let caption = if clocked {
            "overlay_metrics.cores_clocks"
        } else {
            "overlay_metrics.cores"
        };
        Some(
            div()
                .child(all)
                .child(label(tr(caption), LABEL).mt(px(2.0))),
        )
    }

    fn full(&self, alarms: Alarms) -> Div {
        let stat = |name: SharedString, value: Div| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .flex_none()
                .child(label(name, LABEL))
                .child(value.text_size(px(16.0)).line_height(px(19.0)))
        };
        let mut stats = div()
            .flex()
            .flex_none()
            .gap(px(20.0))
            .child(stat(
                tr("overlay_metrics.now"),
                self.frame_time(alarms.frame),
            ))
            .child(stat(
                tr("overlay_metrics.low_1"),
                self.low(|summary| summary.low_1, alarms.low),
            ))
            .child(stat(
                tr("overlay_metrics.low_01"),
                self.low(|summary| summary.low_01, false),
            ));
        if let Some(summary) = self.summary {
            stats = stats
                .child(stat(
                    tr("overlay_metrics.min"),
                    bold(milliseconds(summary.min_ms)),
                ))
                .child(stat(
                    tr("overlay_metrics.max"),
                    bold(milliseconds(summary.max_ms)),
                ));
        }
        let reading = &self.reading;
        let mut left = div().flex().flex_col().gap(px(5.0)).w(px(COLUMN_WIDTH));
        if let Some(gpu) = self.gpu(alarms) {
            left = left.child(gpu);
            if let Some(load) = reading.gpu_load {
                left = left.child(bar(load / 100.0, GPU));
            }
        }
        if let Some(memory) = self.video_memory(alarms) {
            left = left.child(memory).children(
                Self::share(reading.gpu_memory_used, reading.gpu_memory_total)
                    .map(|share| bar(share, MEMORY)),
            );
        }
        if let Some(memory) = self.system_memory() {
            left = left.child(memory).children(
                Self::share(reading.memory_used, reading.memory_total)
                    .map(|share| bar(share, MEMORY)),
            );
        }
        let right = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .w(px(COLUMN_WIDTH))
            .children(self.cpu(alarms))
            .children(self.cores());
        let group = |name: SharedString, color: u32, values: Vec<Div>| {
            div()
                .flex()
                .flex_none()
                .gap(px(7.0))
                .child(label(name, color))
                .children(values)
        };
        let mut last = Vec::new();
        if let Some(api) = &self.api {
            last.push(group(
                tr("overlay_metrics.api"),
                GAME,
                vec![plain(api.clone())],
            ));
        }
        if let Some(resolution) = &self.resolution {
            last.push(plain(resolution.clone()));
        }
        if let Some(rpm) = reading.fan_rpm {
            last.push(group(
                tr("overlay_metrics.fan"),
                LABEL,
                vec![plain(format!("{rpm} rpm"))],
            ));
        }
        if let Some(mut values) = self.battery(alarms, false) {
            values.extend(
                reading
                    .battery
                    .and_then(|battery| battery.watts)
                    .map(|power| plain(watts(power))),
            );
            last.push(group(tr("overlay_metrics.battery"), LABEL, values));
        }
        let mut full = shell()
            .flex()
            .flex_col()
            .gap(px(7.0))
            .w(px(FULL_SIZE.0))
            .pt(px(9.0))
            .px(px(12.0))
            .pb(px(10.0))
            .rounded_br(px(RADIUS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(38.0))
                    .child(self.rate(38.0, 36.0, 10.0))
                    .child(stats),
            )
            .child(self.graph(FULL_GRAPH, &[FRAME_30_MS, FRAME_60_MS]))
            .child(rule())
            .child(div().flex().justify_between().child(left).child(right));
        if !last.is_empty() {
            full = full
                .child(rule())
                .child(div().flex().justify_between().children(last));
        }
        full
    }
}
