use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, SharedString, Styled, div, px, rgb, rgba,
};
use hydra_capture::screenshot_input::OverlayPreview;
use hydra_launch::overlay::{
    Api, InjectionStatus, SessionHandle, SessionPhase, hooks, queue_evidence, tick_ms,
};
use serde_json::Value;

use crate::app::{self, tr};

use super::route::{drawing, presenting};
use super::telemetry::{Charts, Telemetry};

pub const WIDTH: f32 = 684.0;
pub const HEIGHT: f32 = 476.0;
const PADDING: f32 = 16.0;
const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;
const SECONDS_PER_HOUR: u64 = SECONDS_PER_MINUTE * MINUTES_PER_HOUR;
const BUTTON_GAP: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 23.0;
const BUTTONS: [(&str, f32); OverlayPreview::ALL.len()] = [
    ("test_achievement", 89.0),
    ("test_combined", 69.0),
    ("test_screenshot", 72.0),
    ("test_error", 53.0),
    ("test_rare", 48.0),
    ("test_platinum", 72.0),
];
const EMPTY: &str = "—";

#[derive(Clone)]
pub struct Info {
    title: String,
    key: String,
    playtime: SharedString,
    rows: [SharedString; 5],
    dot: u32,
    charts: Charts,
    notification: SharedString,
    pending: usize,
}

impl Info {
    pub fn gather(session: &SessionHandle, telemetry: &mut Telemetry, cx: &App) -> Self {
        let key = session.key();
        let record = app::db().get_in::<Value>(hydra_db::keys::GAMES, key);
        let title = record
            .as_ref()
            .and_then(|game| game.get("title"))
            .and_then(Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(key);
        let elapsed = crate::services::games::running_sessions()
            .into_iter()
            .find(|(running, _)| running == key)
            .map_or(0, |(_, ms)| ms);
        let total = record
            .as_ref()
            .and_then(|game| game.get("playTimeInMilliseconds"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let duration = |ms| {
            let seconds = std::time::Duration::from_millis(ms).as_secs();
            format!(
                "{:02}:{:02}:{:02}",
                seconds / SECONDS_PER_HOUR,
                seconds / SECONDS_PER_MINUTE % MINUTES_PER_HOUR,
                seconds % SECONDS_PER_MINUTE
            )
        };
        let playtime = format!("{} · {}", duration(elapsed), duration(total)).into();
        let status = session.status();
        let now = tick_ms();
        let slots = session.slots();
        let primary = slots
            .iter()
            .filter(|slot| presenting(slot, now))
            .min_by_key(|slot| now.wrapping_sub(slot.last_present_ms));
        let draw_count = slots.iter().filter(|slot| drawing(slot, now)).count();
        let phase = tr(match status.phase {
            SessionPhase::Launching => "overlay_panel.launching",
            SessionPhase::Running => "overlay_panel.running",
            SessionPhase::Lingering => "overlay_panel.lingering",
        });
        let members = app::tr_count("overlay_panel.members", status.members.len() as f64, &[]);
        let session_row = app::tr_with(
            "overlay_panel.session_value",
            &[
                ("phase", phase.to_string().into()),
                ("members", members.to_string().into()),
                ("drawing", draw_count.to_string().into()),
            ],
        );
        let mut rows = [
            EMPTY.into(),
            EMPTY.into(),
            EMPTY.into(),
            session_row,
            EMPTY.into(),
        ];
        let mut dot = 0x6f6f6f;
        if let Some(slot) = primary {
            let api = match slot.api {
                Api::Dx9 => "DX9",
                Api::Dx10 => "DX10",
                Api::Dx11 => "DX11",
                Api::Dx12 => "DX12",
                Api::Vulkan => "Vulkan",
                Api::OpenGL => "OpenGL",
                Api::None => EMPTY,
            };
            let mut rendering = api.to_string();
            if slot.pointer_bits != 0 {
                rendering.push_str(&format!(" · {}-bit", slot.pointer_bits));
            }
            rendering.push_str(&format!(
                " · {}×{}",
                slot.backbuffer_width, slot.backbuffer_height
            ));
            if let Some(rate) = telemetry.sample(slot) {
                rendering.push_str(&format!(" · {rate:.0} fps · {:.1} ms", 1000.0 / rate));
            }
            rows[0] = rendering.into();
            let member = status.members.iter().find(|member| member.pid == slot.pid);
            let others = slots
                .iter()
                .filter(|other| other.pid != slot.pid && presenting(other, now))
                .count();
            let name = member.map_or(EMPTY, |member| member.exe.as_str());
            rows[1] = if others == 0 {
                format!("{name} · PID {}", slot.pid).into()
            } else {
                format!("{name} · PID {} · +{others}", slot.pid).into()
            };
            let injection = tr(
                match member.map_or(InjectionStatus::Waiting, |member| member.injection) {
                    InjectionStatus::NotNeeded => "overlay_panel.not_needed",
                    InjectionStatus::Pending if slot.hooks != 0 => "overlay_panel.injected",
                    InjectionStatus::Pending => "overlay_panel.pending",
                    InjectionStatus::Injected => "overlay_panel.injected",
                    InjectionStatus::Denied => "overlay_panel.denied",
                    InjectionStatus::Unsupported => "overlay_panel.unsupported",
                    InjectionStatus::Refused => "overlay_panel.refused",
                    InjectionStatus::Waiting => "overlay_panel.waiting",
                },
            );
            let installed: Vec<_> = [
                (hooks::DXGI, "DXGI"),
                (hooks::D3D9, "D3D9"),
                (hooks::D3D12_QUEUE, "D3D12"),
                (hooks::VTABLE_FALLBACK, "vtable"),
                (hooks::GL, "OpenGL"),
            ]
            .into_iter()
            .filter_map(|(bit, name)| (slot.hooks & bit != 0).then_some(name))
            .collect();
            let queue = match slot.queue_evidence {
                queue_evidence::CREATE_SWAP_CHAIN => "CreateSwapChain",
                queue_evidence::RESIZE_BUFFERS1 => "ResizeBuffers1",
                queue_evidence::SWAP_CHAIN_DEVICE => "GetDevice",
                queue_evidence::PRESENT_SUBMISSION => "Present",
                queue_evidence::ONLY_QUEUE => "D3D12",
                queue_evidence::POINTER_SCAN => "SwapChain",
                queue_evidence::FIRST_SUBMISSION => "ExecuteCommandLists",
                queue_evidence::PENDING => EMPTY,
                _ => "",
            };
            let parts: Vec<_> = [injection.as_str(), &installed.join(" + "), queue]
                .into_iter()
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect();
            rows[2] = parts.join(" · ").into();
            if slot.last_error != 0 {
                let text = tr(&format!("overlay_panel.error_{}", slot.last_error));
                rows[4] = format!("E{} · {text} (×{})", slot.last_error, slot.error_count).into();
                dot = 0xe2453c;
            } else if drawing(slot, now) {
                dot = 0x7ac943;
            }
        }
        let (notification, pending) = crate::notices::host::in_game_status(cx);
        let notification = match notification {
            Some((title, true)) => format!("{} · {title}", tr("overlay_panel.preview")).into(),
            Some((title, false)) => title,
            None => EMPTY.into(),
        };
        Self {
            title: title.to_string(),
            key: key.to_string(),
            playtime,
            rows,
            dot,
            charts: telemetry.charts(),
            notification,
            pending,
        }
    }

    pub fn render(&self) -> AnyElement {
        let game = if self.title == self.key {
            self.key.clone()
        } else {
            format!("{} · {}", self.title, self.key)
        };
        let details = [
            (tr("overlay_panel.game"), SharedString::from(game)),
            (tr("overlay_panel.playtime_label"), self.playtime.clone()),
        ]
        .into_iter()
        .chain(
            ["rendering", "process", "hook", "session", "last_error"]
                .into_iter()
                .zip(&self.rows)
                .map(|(key, value)| (tr(&format!("overlay_panel.{key}")), value.clone())),
        );
        div()
            .w(px(WIDTH))
            .min_h(px(HEIGHT))
            .bg(rgba(0x101010f2))
            .border_1()
            .border_color(rgba(0xffffff24))
            .rounded(px(5.0))
            .relative()
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(0xf0f0f0))
                            .child("Hydra Overlay Debug"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().size(px(5.0)).rounded_full().bg(rgb(self.dot)))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(0xa8a8a8))
                                    .child(format!("v{}", hydra_launch::overlay::RELEASE)),
                            ),
                    ),
            )
            .child(divider())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(details.map(|(label, value)| {
                        detail_row(
                            label,
                            div()
                                .text_color(rgb(0xe4e4e4))
                                .text_size(px(13.0))
                                .child(value),
                        )
                    })),
            )
            .child(divider())
            .child(self.charts.render())
            .child(divider())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0x858585))
                            .child(tr("overlay_panel.notifications")),
                    )
                    .child(detail_row(
                        tr("overlay_panel.notification_active"),
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .text_color(rgb(0xe4e4e4))
                            .child(self.notification.clone()),
                    ))
                    .child(detail_row(
                        tr("overlay_panel.notification_queue"),
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(0xe4e4e4))
                            .child(self.pending.to_string()),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(px(PADDING))
                    .right(px(PADDING))
                    .bottom(px(PADDING))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(divider())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(11.0))
                                    .child(
                                        div()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xe4e4e4))
                                            .child("Alt+H"),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(0xa8a8a8))
                                            .child(tr("overlay_panel.close")),
                                    )
                                    .children((!cfg!(windows)).then(|| {
                                        div().text_color(rgb(0x969696)).child("Ctrl+Shift+1–6")
                                    })),
                            )
                            .child(
                                div().flex().items_center().gap(px(BUTTON_GAP)).children(
                                    BUTTONS
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, (key, width))| {
                                            div()
                                                .w(px(width))
                                                .h(px(BUTTON_HEIGHT))
                                                .flex_none()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .gap(px(4.0))
                                                .rounded(px(3.0))
                                                .border_1()
                                                .border_color(rgba(0xffffff28))
                                                .bg(rgba(0xffffff0b))
                                                .text_size(px(11.0))
                                                .children((!cfg!(windows)).then(|| {
                                                    div()
                                                        .text_color(rgb(0x9ca6b0))
                                                        .child((index + 1).to_string())
                                                }))
                                                .child(
                                                    div()
                                                        .text_color(rgb(0xe5e5e5))
                                                        .child(tr(&format!("overlay_panel.{key}"))),
                                                )
                                        }),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(windows)]
pub(super) fn button_at(x: f32, y: f32) -> Option<OverlayPreview> {
    let bottom = HEIGHT - PADDING - 1.0;
    if !(bottom - BUTTON_HEIGHT..bottom).contains(&y) {
        return None;
    }
    let mut right = WIDTH - PADDING - 1.0;
    OverlayPreview::ALL
        .into_iter()
        .zip(BUTTONS)
        .rev()
        .find_map(|(action, (_, width))| {
            let start = right - width;
            let hit = (start..right).contains(&x);
            right = start - BUTTON_GAP;
            hit.then_some(action)
        })
}

fn divider() -> Div {
    div().w_full().h(px(1.0)).bg(rgba(0xffffff20))
}

pub(super) fn detail_row(label: SharedString, value: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_h(px(19.0))
        .child(
            div()
                .flex_none()
                .w(px(132.0))
                .text_size(px(12.0))
                .text_color(rgb(0xa8a8a8))
                .child(label),
        )
        .child(value.flex_1().min_w(px(0.0)))
}
