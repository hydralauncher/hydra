use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Div, PaintQuad, ParentElement, PathBuilder, Pixels, SharedString, Styled, canvas, div,
    point, px, rgb, rgba, size,
};
use hydra_launch::overlay::SlotSnapshot;

use crate::app::tr;

use super::panel::detail_row;

const HISTORY_SAMPLES: usize = 24;
const RATE_WINDOW: Duration = Duration::from_secs(1);
const MAX_SAMPLE_GAP: Duration = Duration::from_secs(2);
const MILLISECONDS_PER_SECOND: f64 = 1000.0;
const FRAME_TIME_SCALE: f32 = 1000.0 / 60.0;
const DRAW_RATE_SCALE: f32 = 60.0;
const OVERLAY_TARGET_FPS: f32 = 60.0;
const PLOT_HEIGHT: f32 = 21.0;
const FRAME_COLOR: u32 = 0xb9c6d1;
const DRAW_COLOR: u32 = 0x83a9c3;
const OVERLAY_COLOR: u32 = 0x91ba96;

#[derive(Clone, Copy)]
struct Counter {
    at: Instant,
    pid: u32,
    nonce: u32,
    presents: u64,
    draws: u64,
    overlay_frames: u32,
}

#[derive(Clone, Copy)]
struct Sample {
    at: Instant,
    interval: f64,
    frames: u64,
    frame_ms: f32,
    draws_per_second: f32,
    overlay_fps: f32,
}

#[derive(Default)]
pub struct Telemetry {
    previous: Option<Counter>,
    samples: VecDeque<Sample>,
}

impl Telemetry {
    pub fn sample(&mut self, slot: &SlotSnapshot) -> Option<f64> {
        let current = Counter {
            at: Instant::now(),
            pid: slot.pid,
            nonce: slot.nonce,
            presents: slot.presents,
            draws: slot.draws,
            overlay_frames: slot.new_frames,
        };
        let previous = self.previous.replace(current)?;
        if previous.pid != current.pid
            || previous.nonce != current.nonce
            || previous.presents > current.presents
            || previous.draws > current.draws
            || current.at - previous.at > MAX_SAMPLE_GAP
        {
            self.samples.clear();
            return None;
        }
        let interval = (current.at - previous.at).as_secs_f64();
        if interval == 0.0 {
            return None;
        }
        let frames = current.presents - previous.presents;
        if self.samples.len() == HISTORY_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            at: current.at,
            interval,
            frames,
            frame_ms: if frames == 0 {
                f32::NAN
            } else {
                (interval * MILLISECONDS_PER_SECOND / frames as f64) as f32
            },
            draws_per_second: ((current.draws - previous.draws) as f64 / interval) as f32,
            overlay_fps: if current.overlay_frames == 0 && previous.overlay_frames == 0 {
                f32::NAN
            } else {
                (current.overlay_frames.wrapping_sub(previous.overlay_frames) as f64 / interval)
                    as f32
            },
        });
        let (frames, interval) = self
            .samples
            .iter()
            .rev()
            .take_while(|sample| current.at - sample.at < RATE_WINDOW)
            .fold((0, 0.0), |(frames, seconds), sample| {
                (frames + sample.frames, seconds + sample.interval)
            });
        (frames > 0).then_some(frames as f64 / interval)
    }

    pub fn charts(&self) -> Charts {
        Charts {
            frame_ms: self.samples.iter().map(|sample| sample.frame_ms).collect(),
            draws_per_second: self
                .samples
                .iter()
                .map(|sample| sample.draws_per_second)
                .collect(),
            overlay_fps: self
                .samples
                .iter()
                .map(|sample| sample.overlay_fps)
                .collect(),
        }
    }
}

#[derive(Clone)]
pub struct Charts {
    frame_ms: Vec<f32>,
    draws_per_second: Vec<f32>,
    overlay_fps: Vec<f32>,
}

impl Charts {
    pub fn render(&self) -> Div {
        let frame_value = self
            .frame_ms
            .last()
            .copied()
            .filter(|value| value.is_finite())
            .map(|value| format!("{value:.1} ms"));
        let draw_value = self
            .draws_per_second
            .last()
            .map(|value| format!("{value:.0}/s"));
        let overlay_value = self
            .overlay_fps
            .last()
            .filter(|value| value.is_finite())
            .map(|value| format!("{value:.0} / {OVERLAY_TARGET_FPS:.0}"));
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(11.0))
                    .text_color(rgb(0x858585))
                    .child(tr("overlay_panel.telemetry"))
                    .child(tr("overlay_panel.telemetry_window")),
            )
            .child(chart(
                tr("overlay_panel.frame_time"),
                frame_value,
                self.frame_ms.clone(),
                FRAME_COLOR,
                FRAME_TIME_SCALE,
            ))
            .child(chart(
                tr("overlay_panel.compositions"),
                draw_value,
                self.draws_per_second.clone(),
                DRAW_COLOR,
                DRAW_RATE_SCALE,
            ))
            .child(chart(
                tr("overlay_panel.overlay_fps"),
                overlay_value,
                self.overlay_fps.clone(),
                OVERLAY_COLOR,
                OVERLAY_TARGET_FPS,
            ))
    }
}

fn chart(
    label: SharedString,
    value: Option<String>,
    series: Vec<f32>,
    color: u32,
    minimum_scale: f32,
) -> Div {
    let peak = series
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .fold(minimum_scale, f32::max);
    let graph = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let origin = bounds.origin;
            let width = bounds.size.width;
            let height = bounds.size.height;
            let padding = px(2.0);
            for scale in [0.0, 1.0] {
                let y = origin.y + padding + (height - padding * 2.0) * scale;
                window.paint_quad(
                    PaintQuad::new(Bounds::new(point(origin.x, y), size(width, px(1.0))))
                        .background(rgba(0xffffff14)),
                );
            }
            let mut line = PathBuilder::stroke(px(1.4));
            let mut has_previous = false;
            let mut has_segment = false;
            let mut end = None;
            let offset = HISTORY_SAMPLES.saturating_sub(series.len());
            for (index, value) in series.iter().copied().enumerate() {
                if !value.is_finite() {
                    has_previous = false;
                    continue;
                }
                let position = (offset + index) as f32 / (HISTORY_SAMPLES - 1) as f32;
                let at = point(
                    origin.x + padding + (width - padding * 2.0) * position,
                    origin.y + padding + (height - padding * 2.0) * (1.0 - value / peak),
                );
                if has_previous {
                    line.line_to(at);
                    has_segment = true;
                } else {
                    line.move_to(at);
                }
                has_previous = true;
                end = Some(at);
            }
            if has_segment && let Ok(line) = line.build() {
                window.paint_path(line, rgb(color));
            }
            if let Some(at) = end {
                let dot: Pixels = px(3.0);
                window.paint_quad(
                    PaintQuad::new(Bounds::new(
                        at - point(dot / 2.0, dot / 2.0),
                        size(dot, dot),
                    ))
                    .corner_radii(dot / 2.0)
                    .background(rgb(color)),
                );
            }
        },
    )
    .flex_1()
    .h(px(PLOT_HEIGHT));
    detail_row(
        label,
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(graph)
            .child(
                div()
                    .flex_none()
                    .w(px(62.0))
                    .text_right()
                    .text_size(px(12.0))
                    .text_color(rgb(color))
                    .child(value.unwrap_or_else(|| "—".into())),
            ),
    )
}
