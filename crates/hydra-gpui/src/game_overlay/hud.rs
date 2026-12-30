//! The in-game performance metrics: how fast the game draws and how hard the
//! machine works, in four levels of detail. A figure this machine cannot
//! give is left out.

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

use crate::app::{tr, tr_count, tr_with};
use crate::theme;

use super::route::leading;

pub const LEVELS: u8 = 4;
/// The gap between the metrics and the corner of the game they sit in.
pub const MARGIN: f32 = 12.0;

static HEAD: &[u8] = include_bytes!("../../../../assets/overlay/rascal-head.png");
const HEAD_ASPECT: f32 = 160.0 / 125.0;
const DISPLAY_FONT: &str = "Gasoek One";
/// How far, in the display font's sizes, the unit beside the frame rate is
/// raised to sit on the digits' baseline.
const UNIT_LIFT: f32 = 0.16;

const YELLOW: u32 = 0xf3bc14;
const WHITE: u32 = 0xffffff;
const LABEL: u32 = 0xd4d4d4;
const PANEL: u32 = 0x111111db;
const RULE: u32 = 0xffffff2e;
const DIVIDER: u32 = 0xffffff47;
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
const GRAPH_LABELS: f32 = 32.0;
const DASH: f32 = 3.0;
const SPIKE_MARK: f32 = 5.0;

const STRIP_GRAPH: (f32, f32) = (120.0, 22.0);
const PANEL_WIDTH: f32 = 260.0;
const PANEL_GRAPH: (f32, f32) = (206.0, 40.0);
const FULL_WIDTH: f32 = 522.0;
const FULL_GRAPH: (f32, f32) = (468.0, 52.0);
const COLUMN_WIDTH: f32 = 240.0;
/// One point of the graph per this many pixels.
const STRIP_STEP: f32 = 2.0;
const FULL_STEP: f32 = 3.0;

const CELLS: [f32; 4] = [58.0, 62.0, 56.0, 40.0];
const CELL_GAP: f32 = 8.0;
const CORE_BAR: f32 = 18.0;
const CORE_BAR_HEIGHT: f32 = 22.0;
const CORE_GAP: f32 = 4.0;
const CORE_GAP_DENSE: f32 = 2.0;
const CORE_GROUP_GAP: f32 = 8.0;

const BYTES_PER_GB: f64 = 1024.0 * 1024.0 * 1024.0;
const MINUTES_PER_HOUR: u32 = 60;

/// The most room a level takes, in the overlay's own pixels: the metrics
/// size themselves inside it.
pub fn extent(level: u8) -> (f32, f32) {
    match level {
        1 => (160.0, 36.0),
        2 => (900.0, 30.0),
        3 => (PANEL_WIDTH, 276.0),
        _ => (FULL_WIDTH, 308.0),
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
                power: level >= 3,
                fan: level >= 3,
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

fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / BYTES_PER_GB)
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
        .rounded(px(RADIUS))
        .font_family(theme::FONT)
        .text_size(px(TEXT))
        .line_height(px(LINE))
        .text_color(rgb(WHITE))
        .whitespace_nowrap()
}

fn label(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_color(rgb(LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn figure(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .text_color(rgb(color))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

fn rule() -> Div {
    div().h(px(1.0)).my(px(6.0)).bg(rgba(RULE))
}

/// A name and up to three figures, in the columns every row shares.
fn row(name: SharedString, figures: [Option<String>; 3]) -> Div {
    let [first, second, third] = figures;
    let cell = |text: Option<String>, width: f32, color: u32, weight: FontWeight| {
        div()
            .flex_none()
            .w(px(width))
            .text_right()
            .text_color(rgb(color))
            .font_weight(weight)
            .child(text.unwrap_or_default())
    };
    div()
        .flex()
        .gap(px(CELL_GAP))
        .h(px(LINE))
        .child(label(name).w(px(CELLS[0])))
        .child(cell(first, CELLS[1], YELLOW, FontWeight::BOLD))
        .child(cell(second, CELLS[2], WHITE, FontWeight::SEMIBOLD))
        .child(cell(third, CELLS[3], WHITE, FontWeight::SEMIBOLD))
}

/// The name of the part a row is about, cut short where it does not fit.
fn part(name: &str) -> Div {
    div()
        .h(px(LINE))
        .text_color(rgb(LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
        .child(name.to_string())
}

fn bar(share: f32) -> Div {
    div()
        .h(px(4.0))
        .mt(px(2.0))
        .mb(px(4.0))
        .bg(rgba(RULE))
        .child(
            div()
                .h_full()
                .w(relative(share.clamp(0.0, 1.0)))
                .bg(rgb(YELLOW)),
        )
}

fn pair(name: SharedString, value: String) -> Div {
    div()
        .flex()
        .justify_between()
        .h(px(LINE))
        .child(label(name))
        .child(figure(value, WHITE))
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
                cores: vec![72.0, 66.0, 78.0, 55.0, 70.0, 49.0, 31.0, 22.0, 16.0, 11.0],
                performance_cores: Some(6),
                cpu_temperature: Some(61.0),
                cpu_power: Some(9.8),
                gpu_load: Some(91.0),
                gpu_temperature: Some(68.0),
                gpu_power: Some(14.2),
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

    pub fn render(&self) -> Div {
        let body = match self.level {
            1 => self.badge(),
            2 => self.strip(),
            3 => self.panel(),
            _ => self.full(),
        };
        div().flex().items_start().size_full().child(body)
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
                .child(figure(tr("overlay_metrics.fps"), WHITE).mb(px(text * UNIT_LIFT))),
        )
    }

    fn frame_time(&self) -> String {
        self.summary.map_or_else(
            || EMPTY.to_string(),
            |summary| milliseconds(summary.frame_ms),
        )
    }

    fn low(&self, value: impl Fn(&Summary) -> Option<f32>) -> String {
        self.summary.as_ref().and_then(value).map_or_else(
            || EMPTY.to_string(),
            |fps| format!("{fps:.0} {}", tr("overlay_metrics.fps")),
        )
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
        let mut graph = div().relative().flex_none().h(px(height)).child(plot);
        if guides.len() > 1 {
            graph = graph.w(px(width + GRAPH_LABELS));
            for guide in guides {
                graph = graph.child(
                    label(format!("{guide:.1}"))
                        .absolute()
                        .left(px(width + 6.0))
                        .top(px(graph_y(*guide, top, height) - LINE / 2.0)),
                );
            }
        } else {
            graph = graph.w(px(width));
        }
        graph
    }

    fn gpu(&self) -> Option<[Option<String>; 3]> {
        let reading = &self.reading;
        (reading.gpu_load.is_some()
            || reading.gpu_power.is_some()
            || reading.gpu_temperature.is_some())
        .then(|| {
            [
                reading.gpu_load.map(percent),
                reading.gpu_power.map(watts),
                reading.gpu_temperature.map(degrees),
            ]
        })
    }

    fn cpu(&self) -> Option<[Option<String>; 3]> {
        let reading = &self.reading;
        reading.cpu_load.map(|load| {
            [
                Some(percent(load)),
                reading.cpu_power.map(watts),
                reading.cpu_temperature.map(degrees),
            ]
        })
    }

    fn memory(&self) -> Option<[Option<String>; 3]> {
        let used = self.reading.memory_used?;
        Some([
            Some(gigabytes(used)),
            self.reading
                .memory_total
                .map(|total| format!("/ {:.0} GB", total as f64 / BYTES_PER_GB)),
            None,
        ])
    }

    /// The battery, the time it has left and the fan.
    fn power_rows(&self) -> Vec<Div> {
        let mut rows = Vec::new();
        if let Some(battery) = self.reading.battery {
            rows.push(row(
                tr("overlay_metrics.battery"),
                [
                    Some(percent(battery.percent)),
                    battery.watts.map(watts),
                    None,
                ],
            ));
            if let Some(minutes) = battery.minutes_left {
                rows.push(row(
                    tr("overlay_metrics.time_left"),
                    [Some(time_left(minutes).to_string()), None, None],
                ));
            }
        }
        if let Some(rpm) = self.reading.fan_rpm {
            rows.push(row(
                tr("overlay_metrics.fan"),
                [Some(format!("{rpm} rpm")), None, None],
            ));
        }
        rows
    }

    fn badge(&self) -> Div {
        shell()
            .flex()
            .items_center()
            .h(px(36.0))
            .pl(px(7.0))
            .pr(px(10.0))
            .child(self.rate(30.0, 26.0, 8.0))
    }

    fn strip(&self) -> Div {
        let divider = || div().flex_none().w(px(1.0)).h(px(14.0)).bg(rgba(DIVIDER));
        let group = |name: SharedString, figures: Vec<(Option<String>, f32)>| {
            let mut group = div().flex().flex_none().gap(px(6.0)).child(label(name));
            let mut first = true;
            for (text, width) in figures {
                let Some(text) = text else { continue };
                let color = if std::mem::take(&mut first) {
                    YELLOW
                } else {
                    WHITE
                };
                group = group.child(figure(text, color).min_w(px(width)).text_right());
            }
            group
        };
        let reading = &self.reading;
        let mut strip = shell()
            .flex()
            .items_center()
            .gap(px(9.0))
            .h(px(30.0))
            .pl(px(7.0))
            .pr(px(10.0))
            .child(self.rate(23.0, 19.0, 7.0))
            .child(divider())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(7.0))
                    .child(self.graph(STRIP_GRAPH, &[FRAME_60_MS]))
                    .child(
                        figure(self.frame_time(), YELLOW)
                            .min_w(px(48.0))
                            .text_right(),
                    ),
            );
        if reading.gpu_load.is_some() || reading.gpu_temperature.is_some() {
            strip = strip.child(divider()).child(group(
                tr("overlay_metrics.gpu"),
                vec![
                    (reading.gpu_load.map(percent), 30.0),
                    (reading.gpu_temperature.map(degrees), 32.0),
                ],
            ));
        }
        if let Some(load) = reading.cpu_load {
            strip = strip.child(divider()).child(group(
                tr("overlay_metrics.cpu"),
                vec![
                    (Some(percent(load)), 30.0),
                    (reading.cpu_temperature.map(degrees), 32.0),
                ],
            ));
        }
        if let Some(used) = reading.memory_used {
            strip = strip.child(divider()).child(group(
                tr("overlay_metrics.ram"),
                vec![(Some(gigabytes(used)), 50.0)],
            ));
        }
        if let Some(battery) = reading.battery {
            strip = strip.child(divider()).child(group(
                tr("overlay_metrics.battery"),
                vec![
                    (Some(percent(battery.percent)), 30.0),
                    (battery.watts.map(watts), 42.0),
                    (
                        battery
                            .minutes_left
                            .map(|minutes| time_left(minutes).to_string()),
                        66.0,
                    ),
                ],
            ));
        }
        strip
    }

    fn panel(&self) -> Div {
        let stat = |name: SharedString, value: String, color: u32| {
            div()
                .flex()
                .gap(px(CELL_GAP))
                .child(label(name))
                .child(figure(value, color).w(px(50.0)).text_right())
        };
        let mut panel = shell()
            .w(px(PANEL_WIDTH))
            .pt(px(6.0))
            .px(px(10.0))
            .pb(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
                    .child(self.rate(30.0, 30.0, 8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(stat(
                                tr("overlay_metrics.frame_time"),
                                self.frame_time(),
                                YELLOW,
                            ))
                            .child(stat(
                                tr("overlay_metrics.low_1"),
                                self.low(|summary| summary.low_1),
                                WHITE,
                            )),
                    ),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .child(self.graph(PANEL_GRAPH, &[FRAME_30_MS, FRAME_60_MS])),
            )
            .child(rule());
        if let Some(figures) = self.gpu() {
            panel = panel.child(row(tr("overlay_metrics.gpu"), figures));
            if let Some(name) = &self.reading.gpu_name {
                panel = panel.child(part(name));
            }
        }
        if let Some(figures) = self.cpu() {
            panel = panel.child(row(tr("overlay_metrics.cpu"), figures));
            if let Some(name) = &self.reading.cpu_name {
                panel = panel.child(part(name));
            }
        }
        if let Some(figures) = self.memory() {
            panel = panel.child(row(tr("overlay_metrics.ram"), figures));
        }
        let power = self.power_rows();
        if !power.is_empty() {
            panel = panel.child(rule()).children(power);
        }
        panel
    }

    fn cores(&self) -> Option<Div> {
        let cores = &self.reading.cores;
        if cores.is_empty() {
            return None;
        }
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
            (CORE_BAR, CORE_GAP)
        } else {
            (fit(CORE_GAP_DENSE).max(1.0), CORE_GAP_DENSE)
        };
        let group = |loads: &[f32], name: SharedString| {
            let mut bars = div().flex().gap(px(gap));
            for load in loads {
                let mut core = div().flex_none().w(px(width));
                if roomy {
                    core = core.child(
                        div()
                            .text_center()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{load:.0}")),
                    );
                }
                bars = bars.child(
                    core.child(
                        div()
                            .flex()
                            .items_end()
                            .h(px(CORE_BAR_HEIGHT))
                            .mt(px(2.0))
                            .bg(rgba(RULE))
                            .child(
                                div()
                                    .w_full()
                                    .h(relative((load / 100.0).clamp(0.0, 1.0)))
                                    .bg(rgb(YELLOW)),
                            ),
                    ),
                );
            }
            div().flex_none().child(bars).child(
                label(name)
                    .mt(px(3.0))
                    .pt(px(1.0))
                    .border_t_1()
                    .border_color(rgba(GUIDE)),
            )
        };
        let mut all = div().flex().gap(px(group_gap)).mt(px(4.0));
        all = match split {
            Some(performance) if roomy => all
                .child(group(
                    &cores[..performance],
                    tr("overlay_metrics.performance_cores"),
                ))
                .child(group(
                    &cores[performance..],
                    tr("overlay_metrics.efficiency_cores"),
                )),
            _ => all.child(group(cores, tr("overlay_metrics.cores"))),
        };
        Some(all)
    }

    fn full(&self) -> Div {
        let stat = |name: SharedString, value: String, color: u32| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .flex_none()
                .w(px(76.0))
                .child(label(name))
                .child(
                    figure(value, color)
                        .text_size(px(17.0))
                        .line_height(px(20.0)),
                )
        };
        let mut caption = div()
            .flex()
            .justify_between()
            .mt(px(3.0))
            .w(px(FULL_GRAPH.0))
            .child(label(tr("overlay_metrics.window")));
        if let Some(summary) = self.summary {
            let note = |text: SharedString| div().font_weight(FontWeight::SEMIBOLD).child(text);
            caption = caption
                .child(note(tr_with(
                    "overlay_metrics.min",
                    &[("value", format!("{:.1}", summary.min_ms).into())],
                )))
                .child(note(tr_with(
                    "overlay_metrics.max",
                    &[("value", format!("{:.1}", summary.max_ms).into())],
                )))
                .child(note(tr_count(
                    "overlay_metrics.spikes",
                    summary.spikes as f64,
                    &[("value", format!("{:.0}", summary.spike_ms).into())],
                )));
        }
        let mut left = div().flex_none().w(px(COLUMN_WIDTH));
        if let Some(figures) = self.gpu() {
            left = left.child(row(tr("overlay_metrics.gpu"), figures));
            if let Some(name) = &self.reading.gpu_name {
                left = left.child(part(name));
            }
            if let Some(load) = self.reading.gpu_load {
                left = left.child(bar(load / 100.0));
            }
        }
        if let Some(figures) = self.memory() {
            left = left.child(row(tr("overlay_metrics.ram"), figures));
            if let (Some(used), Some(total)) = (self.reading.memory_used, self.reading.memory_total)
                && total > 0
            {
                left = left.child(bar(used as f32 / total as f32));
            }
        }
        if let Some(swap) = self.reading.swap_used {
            left = left.child(row(
                tr("overlay_metrics.swap"),
                [Some(gigabytes(swap)), None, None],
            ));
        }
        let power = self.power_rows();
        if !power.is_empty() {
            left = left.child(rule()).children(power);
        }
        let mut right = div().flex_none().w(px(COLUMN_WIDTH));
        if let Some(figures) = self.cpu() {
            right = right.child(row(tr("overlay_metrics.cpu"), figures));
            if let Some(name) = &self.reading.cpu_name {
                right = right.child(part(name));
            }
        }
        if let Some(cores) = self.cores() {
            right = right.child(cores);
        }
        if self.api.is_some() || self.resolution.is_some() {
            right = right.child(rule());
        }
        if let Some(api) = &self.api {
            right = right.child(pair(tr("overlay_metrics.api"), api.clone()));
        }
        if let Some(resolution) = &self.resolution {
            right = right.child(pair(tr("overlay_metrics.resolution"), resolution.clone()));
        }
        shell()
            .w(px(FULL_WIDTH))
            .px(px(10.0))
            .py(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(38.0))
                    .child(self.rate(38.0, 36.0, 10.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(CELL_GAP))
                            .child(stat(
                                tr("overlay_metrics.frame_time"),
                                self.frame_time(),
                                YELLOW,
                            ))
                            .child(stat(
                                tr("overlay_metrics.low_1"),
                                self.low(|summary| summary.low_1),
                                WHITE,
                            ))
                            .child(stat(
                                tr("overlay_metrics.low_01"),
                                self.low(|summary| summary.low_01),
                                WHITE,
                            )),
                    ),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .child(self.graph(FULL_GRAPH, &[FRAME_30_MS, FRAME_60_MS])),
            )
            .child(caption)
            .child(div().h(px(1.0)).my(px(7.0)).bg(rgba(RULE)))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(left)
                    .child(div().flex_none().w(px(1.0)).bg(rgba(RULE)))
                    .child(right),
            )
    }
}
