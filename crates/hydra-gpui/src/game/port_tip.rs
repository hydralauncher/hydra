//! The PC versions first-visit tip: the first time a classic with ports is
//! opened, the section is spotlit (a 2px outline, the rest of the page
//! dimmed), a beacon pulses on its left edge and a card to its left
//! introduces the PC versions ("New", the title and body, two perks, Got
//! it). Got it, the X and Escape dismiss
//! it for that game (localStorage `hydra-recompilation-tip-dismissed`, a
//! JSON list of object ids); a port already installed dismisses it at once,
//! one installing or preparing keeps it hidden, and an install finishing
//! dismisses it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, ContentMask, Context, ElementTransform, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window, deferred, div, prelude::FluentBuilder, px, svg,
};
use hydra_emulators::recompilation as recomp;
use serde_json::Value;

use super::GamePage;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::theme::{self, cubic_bezier, ease_out, hex, rgba8};

const STORAGE_KEY: &str = "hydra-recompilation-tip-dismissed";
/// The spotlight's fade, the tip's delay and entrance, the beacon's pulse.
const SPOTLIGHT_MS: f32 = 400.;
const TIP_DELAY_MS: f32 = 150.;
const TIP_MS: f32 = 500.;
const PULSE_MS: f32 = 2400.;
/// The dim's spread: it reaches past any page
const SPREAD: f32 = 9999.;

pub(super) struct PortTip {
    shown: Instant,
    focus: FocusHandle,
    focused: bool,
    slugs: Vec<String>,
    /// FINISHED's generation when the tip opened
    seen: u64,
}

thread_local! {
    /// The ports whose install finished: their slugs and a generation the
    /// open tip compares with.
    static FINISHED: RefCell<(u64, HashSet<String>)> = RefCell::new((0, HashSet::new()));
}

/// A port's install finished (pages::recompilation's event hook).
pub fn note_install_done(slug: &str) {
    FINISHED.with(|f| {
        let mut f = f.borrow_mut();
        f.0 += 1;
        f.1.insert(slug.to_string());
    });
}

fn finished_generation() -> u64 {
    FINISHED.with(|f| f.borrow().0)
}

fn finished(slugs: &[String]) -> bool {
    FINISHED.with(|f| slugs.iter().any(|s| f.borrow().1.contains(s)))
}

fn dismissed_games() -> Vec<String> {
    app::storage_get(STORAGE_KEY)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| match v {
            Value::Array(items) => Some(
                items
                    .into_iter()
                    .filter_map(|i| i.as_str().map(str::to_string))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

fn dismiss(object_id: &str) {
    let mut games = dismissed_games();
    if games.iter().any(|g| g == object_id) {
        return;
    }
    games.push(object_id.to_string());
    app::storage_set(
        STORAGE_KEY,
        &serde_json::to_string(&games).unwrap_or_else(|_| "[]".into()),
    );
}

/// How far an animation that starts `delay` ms in and lasts `duration` ms
/// has run: 0 before it, 1 after it.
fn progress(elapsed: f32, delay: f32, duration: f32) -> f32 {
    ((elapsed - delay) / duration).clamp(0.0, 1.0)
}

impl GamePage {
    /// The list arrived: show the tip unless it was dismissed for this game
    /// or a port is installed (dismissed then) or installing.
    pub(super) fn check_port_tip(&mut self, cx: &mut Context<Self>) {
        self.port_tip = None;
        let object_id = self.route.object_id.clone();
        if self.ports.is_empty() || dismissed_games().contains(&object_id) {
            return;
        }
        let slugs: Vec<String> = self
            .ports
            .iter()
            .filter_map(|p| p.get("slug").and_then(Value::as_str).map(str::to_string))
            .collect();
        let downloads = crate::pages::recompilation::downloads_path();
        let db = app::db();
        let weak = cx.entity().downgrade();
        let route = self.route.clone();
        crate::ui_thread::spawn(
            "port-tip",
            {
                let slugs = slugs.clone();
                let object_id = object_id.clone();
                move || {
                    let states: Vec<recomp::InstallState> = slugs
                        .iter()
                        .map(|slug| {
                            recomp::install_state(
                                &db,
                                &recomp::Ref {
                                    object_id: object_id.clone(),
                                    slug: slug.clone(),
                                },
                                &downloads,
                            )
                        })
                        .collect();
                    (
                        states.iter().any(|s| s.installed),
                        states.iter().any(|s| s.is_installing || s.is_preparing),
                    )
                }
            },
            move |(installed, busy), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.route != route {
                        return;
                    }
                    if installed {
                        dismiss(&object_id);
                        return;
                    }
                    if busy {
                        return;
                    }
                    page.port_tip = Some(PortTip {
                        shown: Instant::now(),
                        focus: cx.focus_handle(),
                        focused: false,
                        slugs,
                        seen: finished_generation(),
                    });
                    cx.notify();
                });
            },
        );
    }

    /// Closes the tip (Got it, the X, Escape). True when it was open.
    pub(super) fn close_port_tip(&mut self, cx: &mut Context<Self>) -> bool {
        if self.port_tip.take().is_none() {
            return false;
        }
        dismiss(&self.route.object_id);
        // the page takes the keys back from Got it
        self.focus_page_next_frame = true;
        cx.notify();
        true
    }

    /// Got it takes the focus once the tip is up; an install that finished
    /// meanwhile dismisses it.
    pub(super) fn port_tip_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.focus_page_next_frame) {
            window.focus(&self.focus, cx);
        }
        let Some(tip) = self.port_tip.as_mut() else {
            return;
        };
        if finished_generation() != tip.seen {
            tip.seen = finished_generation();
            if finished(&tip.slugs) {
                self.close_port_tip(cx);
                return;
            }
        }
        if !tip.focused {
            tip.focused = true;
            window.focus(&tip.focus, cx);
        }
    }

    /// The spotlight, the beacon and the tip, drawn over the page around the
    /// section.
    pub(super) fn port_tip_layer(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tip = self.port_tip.as_ref()?;
        let elapsed = now.saturating_duration_since(tip.shown).as_secs_f32() * 1000.0;
        // the pulse keeps going while the tip is up
        self.needs_frame = true;
        let spot = ease_out(progress(elapsed, 0.0, SPOTLIGHT_MS));
        let shown = cubic_bezier(0.2, 0.7, 0.2, 1.0, progress(elapsed, TIP_DELAY_MS, TIP_MS));
        let beacon = ease_out(progress(elapsed, TIP_DELAY_MS, TIP_MS));
        // the beacon's pulse, after the beacon appeared: 0 to 9px
        // and .5 to 0 alpha over 70%, back to 0 by 100% (ease-out each)
        let pulse_t = elapsed - (TIP_DELAY_MS + TIP_MS);
        let (ring, ring_alpha) = if pulse_t < 0.0 {
            (0.0, 0.5)
        } else {
            let phase = (pulse_t % PULSE_MS) / PULSE_MS;
            if phase < 0.7 {
                let k = ease_out(phase / 0.7);
                (9.0 * k, 0.5 * (1.0 - k))
            } else {
                (9.0 * (1.0 - ease_out((phase - 0.7) / 0.3)), 0.0)
            }
        };
        let viewport = self.viewport.get();
        let weak_close = cx.entity().downgrade();
        let weak_got_it = cx.entity().downgrade();
        let focus = tip.focus.clone();
        let perk = |label: SharedString| {
            div()
                .h(px(24.))
                .px(px(8.))
                .rounded(px(4.))
                .bg(hex(0x262628))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .child(
                    svg()
                        .path(icon("check"))
                        .size(px(12.))
                        .text_color(hex(theme::BODY)),
                )
                .child(label)
        };
        let card = div()
            .id("port-tip")
            // a press on the card reaches nothing under it
            .map(crate::overlay::block_presses)
            .absolute()
            .top(px(-8.))
            // 18px left of the section
            .right(gpui::relative(1.0))
            .mr(px(18.))
            .w(px(352.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .bg(hex(0x1c1c1c))
            .border_1()
            .border_color(hex(0x424244))
            .rounded(px(8.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(16.), rgba8(0, 0, 0, 0.55)).blur_radius(px(48.)),
            ])
            .opacity(shown)
            .transform(ElementTransform::translate(px(12. * (1.0 - shown)), px(0.)))
            // the arrow toward the section
            .child(
                div()
                    .absolute()
                    .top(px(28.))
                    .right(px(-7.))
                    .size(px(12.))
                    .bg(hex(0x1c1c1c))
                    .border_t_1()
                    .border_r_1()
                    .border_color(hex(0x424244))
                    .transform(ElementTransform::rotate_degrees(45.)),
            )
            .child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .bg(hex(theme::MUTED))
                            .text_color(hex(theme::DARK_BACKGROUND))
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .line_height(gpui::relative(1.2))
                            .child(tr("recompilation.tip_new")),
                    )
                    .child(
                        div()
                            .id("port-tip-close")
                            .group("port-tip-close")
                            .size(px(28.))
                            .mt(px(-4.))
                            .mr(px(-6.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(hex(0x232323)))
                            .on_click(move |_, _, cx| {
                                let _ = weak_close.update(cx, |page, cx| page.close_port_tip(cx));
                            })
                            .child(
                                svg()
                                    .path(icon("x-16"))
                                    .size(px(16.))
                                    .text_color(hex(theme::SUBTLE))
                                    .id("port-tip-close-icon")
                                    .group_hover("port-tip-close", |s| {
                                        s.text_color(hex(theme::MUTED))
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(gpui::relative(1.35))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("recompilation.tip_title")),
                    )
                    .child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .line_height(gpui::relative(1.55))
                            .text_color(hex(theme::BODY))
                            .child(tr("recompilation.tip_body")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.))
                            .child(perk(tr("recompilation.tip_no_emulator")))
                            .child(perk(tr("recompilation.tip_quick_install"))),
                    )
                    .child(
                        button("port-tip-got-it", ButtonTheme::Primary)
                            .label(tr("recompilation.tip_got_it"))
                            .on_click(move |_, _, cx| {
                                let _ = weak_got_it.update(cx, |page, cx| page.close_port_tip(cx));
                            })
                            .track_focus(&focus),
                    ),
            );
        let layer = div()
            .absolute()
            .inset_0()
            // the dim, rgba(10, 10, 10, .6): a border around the section's
            // rounded box (no fill over the section)
            .child(
                div()
                    .absolute()
                    .top(px(-SPREAD))
                    .left(px(-SPREAD))
                    .right(px(-SPREAD))
                    .bottom(px(-SPREAD))
                    .rounded(px(SPREAD + 12.))
                    .border(px(SPREAD))
                    .border_color(rgba8(10, 10, 10, 0.6 * spot)),
            )
            // a 2px outline in the subtle color, around the 12px corners
            .child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .left(px(-2.))
                    .right(px(-2.))
                    .bottom(px(-2.))
                    .rounded(px(14.))
                    .border_2()
                    // the subtle color (#8e919b), faded in with the spotlight
                    .border_color(rgba8(0x8e, 0x91, 0x9b, spot)),
            )
            // the beacon; its pulse is a circle behind it, `ring` px wider
            // all around
            .child(
                div()
                    .absolute()
                    .top(px(22.))
                    .left(px(-4.))
                    .size(px(8.))
                    .opacity(beacon)
                    .when(ring > 0.0 && ring_alpha > 0.0, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(-ring))
                                .left(px(-ring))
                                .size(px(8. + 2. * ring))
                                .rounded_full()
                                .bg(rgba8(245, 245, 245, ring_alpha)),
                        )
                    })
                    .child(div().absolute().inset_0().rounded_full().bg(hex(0xf5f5f5))),
            )
            .child(card);
        // the page's scroll box clips it
        let mut layer = deferred(layer).priority(1);
        if let Some(bounds) = viewport {
            layer = layer.content_mask(ContentMask {
                bounds,
                ..Default::default()
            });
        }
        Some(div().absolute().inset_0().child(layer).into_any_element())
    }
}
