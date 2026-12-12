//! The sensitive screenshot gate: a hidden sensitive screenshot asks
//! before it opens or shows.
//!
//! [`guard`] runs the action at once for a screenshot that isn't hidden;
//! otherwise the modal opens (Cancel focused). Reveal marks the screenshot
//! revealed (and a spoiler's spoiler), closes the modal and runs the
//! action once its exit has played. "Don't hide again" writes
//! `showSensitiveScreenshots: true` to the preferences first (the main
//! app's `preferences::update`, a local write) and keeps the modal busy
//! meanwhile. The backdrop doesn't close it; B does unless it saves.
//!
//! One gate for the window (only one modal is ever open). The pages that
//! hold screenshots (the game page, the profile) draw it after the
//! lightbox ([`render`]).

use std::cell::RefCell;
use std::time::Instant;

use gpui::{App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::screenshots::feed::Screenshot;

use crate::app::tr;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::exact;
use crate::big_picture::components::modal::{Modal, ModalMotion, layer_portal};
use crate::big_picture::nav::{self, Handler, elements::Group};

const INSTANCE: &str = "r0";

fn ids() -> (String, String, String, String, String) {
    (
        format!("sensitive-screenshot-modal-content:{INSTANCE}"),
        format!("sensitive-screenshot-modal-actions:{INSTANCE}"),
        format!("sensitive-screenshot-modal-dont-hide:{INSTANCE}"),
        format!("sensitive-screenshot-modal-cancel:{INSTANCE}"),
        format!("sensitive-screenshot-modal-confirm:{INSTANCE}"),
    )
}

type Continue = Box<dyn FnOnce(&mut Window, &mut App)>;

/// A reveal request: the screenshot and the action it guards.
struct Request {
    screenshot_id: String,
    is_spoiler: bool,
    continue_with: Option<Continue>,
}

#[derive(Default)]
struct Gate {
    request: Option<Request>,
    /// Shown or hidden.
    motion: ModalMotion,
    /// Reveal was pressed; the action runs after the exit.
    confirmed: bool,
    dont_hide: bool,
    saving: bool,
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::new(Gate::default());
}

fn with<R>(f: impl FnOnce(&mut Gate) -> R) -> R {
    GATE.with(|g| f(&mut g.borrow_mut()))
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Runs `continue_with` at once for a screenshot that isn't hidden, else
/// asks first.
pub fn guard(
    shot: &Screenshot,
    continue_with: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    if !super::sensitive_hidden(shot) {
        continue_with(window, cx);
        return;
    }
    let (_, _, _, cancel, _) = ids();
    with(|g| {
        g.request = Some(Request {
            screenshot_id: shot.id.clone(),
            is_spoiler: shot.is_spoiler,
            continue_with: Some(Box::new(continue_with)),
        });
        g.confirmed = false;
        // a fresh checkbox, not saving
        g.dont_hide = false;
        g.saving = false;
        g.motion.set_visible(true, Instant::now());
    });
    // the focus on Cancel on the next frame
    window.on_next_frame(move |window, _| {
        nav::set_focus(&cancel, window);
    });
    redraw(cx);
}

/// A card's activation through the gate.
pub fn guarded(shot: &Screenshot, action: Handler) -> Handler {
    let shot = shot.clone();
    Handler::new(move |window, cx| {
        let action = action.clone();
        guard(&shot, move |window, cx| (action.0)(window, cx), window, cx)
    })
}

/// Hides the modal (no action).
fn close(cx: &mut App) {
    let closed = with(|g| {
        if g.saving || !g.motion.visible() {
            return false;
        }
        g.motion.set_visible(false, Instant::now());
        true
    });
    if closed {
        redraw(cx);
    }
}

/// The gate's confirm: reveal, then hide; the action waits for the exit.
fn reveal(cx: &mut App) {
    let revealed = with(|g| {
        let request = g.request.as_ref()?;
        if !g.motion.visible() {
            return None;
        }
        g.confirmed = true;
        g.motion.set_visible(false, Instant::now());
        Some((request.screenshot_id.clone(), request.is_spoiler))
    });
    if let Some((id, spoiler)) = revealed {
        super::reveal_sensitive(&id);
        if spoiler {
            super::reveal_spoiler(&id);
        }
    }
    redraw(cx);
}

/// The modal's confirm: the preference first when "don't hide again" is
/// checked.
fn confirm(cx: &mut App) {
    let dont_hide = with(|g| g.dont_hide && !g.saving);
    if !dont_hide {
        reveal(cx);
        return;
    }
    // `showSensitiveScreenshots: true`: the main app's preference write
    // (local, answers at once)
    let mut patch = serde_json::Map::new();
    patch.insert(
        "showSensitiveScreenshots".into(),
        serde_json::Value::Bool(true),
    );
    crate::services::prefs::update(patch, cx);
    reveal(cx);
}

/// The modal while it is mounted, into the modal layer (None: it is in the
/// layer); once its exit has played, the request goes and a confirmed
/// action runs.
pub fn render(window: &mut Window) -> Option<gpui::AnyElement> {
    draw(window);
    None
}

fn draw(window: &mut Window) {
    let now = Instant::now();
    let finished = with(|g| {
        (g.request.is_some() && !g.motion.mounted(now)).then(|| {
            let request = g.request.take();
            let confirmed = std::mem::take(&mut g.confirmed);
            request.and_then(|r| r.continue_with).filter(|_| confirmed)
        })
    });
    if let Some(action) = finished {
        // the exit played: the action runs, outside this render
        if let Some(action) = action {
            window.on_next_frame(move |window, cx| action(window, cx));
        }
        return;
    }
    let Some((is_spoiler, dont_hide, saving)) = with(|g| {
        g.request
            .as_ref()
            .map(|r| (r.is_spoiler, g.dont_hide, g.saving))
    }) else {
        return;
    };
    let (content_region, actions_region, checkbox_id, cancel_id, confirm_id) = ids();
    // out of the gate while it draws (the handlers borrow the gate later)
    let motion = with(|g| std::mem::take(&mut g.motion));
    let modal = Modal {
        layer_id: format!("sensitive-screenshot-modal:{INSTANCE}"),
        title: exact(&tr("big_picture.screenshots_sensitive_warning")),
        description: Some(exact(&tr(if is_spoiler {
            "big_picture.screenshots_sensitive_modal_description_spoiler"
        } else {
            "big_picture.screenshots_sensitive_modal_description"
        }))),
        initial_focus_id: Some(cancel_id.clone()),
        on_close: Handler::new(|_, cx| close(cx)),
        close_on_backdrop: false,
        close_on_b: !saving,
        busy: saving,
        style: crate::big_picture::modals::confirmation::style(window),
        cover_image: None,
    }
    .render(&motion, window, move |window| {
        Group::vertical(content_region.clone()).scope(|| {
            let to_checkbox = || {
                FocusOverrides::new()
                    .with(FocusDirection::Up, FocusOverrideTarget::item(&checkbox_id))
                    .with(FocusDirection::Down, FocusOverrideTarget::Block)
            };
            let checkbox = Checkbox::new(checkbox_id.clone(), dont_hide)
                .label(exact(&tr(
                    "big_picture.screenshots_sensitive_modal_dont_hide",
                )))
                .secondary_text(exact(&tr(
                    "big_picture.screenshots_sensitive_modal_settings_hint",
                )))
                .block(true)
                .disabled(saving)
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(FocusDirection::Up, FocusOverrideTarget::Block)
                        .with(FocusDirection::Down, FocusOverrideTarget::item(&cancel_id))
                        .with(FocusDirection::Left, FocusOverrideTarget::Block)
                        .with(FocusDirection::Right, FocusOverrideTarget::Block),
                )
                .on_change(|checked, _, cx| {
                    with(|g| g.dont_hide = checked);
                    redraw(cx);
                })
                .render();
            let actions = Group::horizontal(actions_region.clone()).scope(|| {
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(16.))
                    .w_full()
                    .child(nav::elements::region_probe(&actions_region))
                    .child(
                        Button::new(
                            cancel_id.clone(),
                            exact(&tr("big_picture.screenshots_cancel")),
                        )
                        .variant(Variant::Secondary)
                        .disabled(saving)
                        .navigation_overrides(to_checkbox())
                        .on_click(Handler::new(|_, cx| close(cx)))
                        .render(window),
                    )
                    .child(
                        Button::new(
                            confirm_id.clone(),
                            exact(&tr("big_picture.screenshots_sensitive_reveal")),
                        )
                        .variant(Variant::Primary)
                        .loading(saving)
                        .navigation_overrides(to_checkbox())
                        .on_click(Handler::new(|_, cx| confirm(cx)))
                        .render(window),
                    )
            });
            // 16px apart (the confirmation modal's gap)
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .w_full()
                .child(nav::elements::region_probe(&content_region))
                .child(checkbox)
                .child(actions)
                .into_any_element()
        })
    });
    with(|g| g.motion = motion);
    if let Some(modal) = modal {
        layer_portal(modal);
    }
}

/// Whether the gate's modal is open (for a page's own B handling).
pub fn is_open() -> bool {
    with(|g| g.request.is_some())
}
