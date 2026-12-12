//! The souvenir lightbox: a souvenir over the backdrop: its screenshot
//! (fitted into the window's width less 144px, 1600px at most, by 90% of
//! its height less 200px; a 16:9 placeholder with the image icon until it
//! is decoded), the info row (the achievement's 80px icon, its name with
//! "+N others" and the rare / platinum badge, the description, the game
//! and "Unlocked ..."), and the actions (like; the owner's visibility and
//! delete, another user's report). The arrows step between souvenirs,
//! sliding 100% over 420ms (`cubic-bezier(0.4, 0, 0.2, 1)`); LB / RB, and
//! Left / Right past the first / last action, do too; B and Escape close
//! it.
//!
//! The writes are the profile page's (`pages::profile::souvenir_requests`):
//! like, visibility, delete (after its confirmation) and report (the report
//! modal with the souvenir reasons). They reach the account or other
//! people: refused in test mode, never pressed in a test.
//!
//! "+N others" shows the other achievements in a tooltip on hover or focus.
//! A souvenir of an adults-only game asks first (a confirmation, from a
//! card, the deep link or a step), allowed until the lightbox closes. The
//! deep link (`?souvenir=`) pages through older souvenirs until it finds
//! its target, as the profile page does.

use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, ImageSource, IntoElement, ObjectFit,
    ParentElement, Styled, Window, div, img, prelude::*, px,
};
use serde_json::Value;

use crate::app::{tr, tr_count, tr_with};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tooltip::{self, Tooltip};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::nav::elements::{Group, Layer};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;
use crate::theme::white;
use hydra_bp_nav::FocusDirection;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

/// The slide: 420ms, `cubic_bezier(0.4, 0, 0.2, 1)`.
const SLIDE_MS: f32 = 420.;
/// The height kept for the info row under the picture.
const INFO_HEIGHT: f32 = 200.;

struct Open {
    items: Vec<Value>,
    index: usize,
    /// The profile's user (the report's owner) and whether it is the
    /// signed-in user.
    owner_id: String,
    is_owner: bool,
    /// The souvenir left and the direction (1: the next one).
    slide: Option<(usize, i32, Instant)>,
    liking: HashSet<String>,
    updating: HashSet<String>,
    deleting: bool,
    reported: HashSet<String>,
    delete_motion: ModalMotion,
}

thread_local! {
    static STATE: RefCell<Option<Open>> = const { RefCell::new(None) };
    static OPENER: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn t(key: &str) -> gpui::SharedString {
    exact(&tr(&format!("user_profile.{key}")))
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn settings_toast() -> hydra_bp_data::toast::ToastOptions<Handler> {
    crate::big_picture::pages::screenshots::settings_toast()
}

/// One souvenir's focus ids.
struct Ids {
    root: String,
    summary: String,
    actions: String,
    others: String,
    like: String,
    visibility: String,
    delete: String,
    report: String,
}

fn ids(souvenir: &Value) -> Ids {
    let suffix = text(souvenir, "id");
    Ids {
        root: format!("souvenir-lightbox:{suffix}"),
        summary: format!("souvenir-lightbox-summary:{suffix}"),
        actions: format!("souvenir-lightbox-actions:{suffix}"),
        others: format!("souvenir-lightbox-other-achievements:{suffix}"),
        like: format!("souvenir-lightbox-like:{suffix}"),
        visibility: format!("souvenir-lightbox-visibility:{suffix}"),
        delete: format!("souvenir-lightbox-delete:{suffix}"),
        report: format!("souvenir-lightbox-report:{suffix}"),
    }
}

pub fn is_open() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

thread_local! {
    /// The profile's `?souvenir=` (a souvenir notification's target),
    /// waiting for the souvenirs to load.
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The deep link's pages already asked for, as `target:loaded count`.
    static ATTEMPTED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Asks for a souvenir: opened once the profile's souvenirs are in.
pub fn request(id: String) {
    PENDING.with(|p| *p.borrow_mut() = Some(id));
    ATTEMPTED.with(|a| a.borrow_mut().clear());
}

/// Finds the deep link's souvenir: by id, or by the legacy
/// `gameId:primaryAchievementName` key, ignoring case.
fn find_target(items: &[Value], target: &str) -> Option<usize> {
    let target = target.to_lowercase();
    items.iter().position(|souvenir| {
        text(souvenir, "id").to_lowercase() == target
            || format!(
                "{}:{}",
                text(souvenir, "gameId"),
                text(souvenir, "primaryAchievementName")
            )
            .to_lowercase()
                == target
    })
}

/// The souvenirs loaded (or another page came in): the requested one opens
/// when it is among them; otherwise the next page is asked for, once per
/// loaded count, while there are more; then the request is dropped.
pub fn open_pending(items: &[Value], owner: &str, has_more: bool, loading: bool, cx: &mut App) {
    let Some(target) = PENDING.with(|p| p.borrow().clone()) else {
        return;
    };
    if let Some(index) = find_target(items, &target) {
        PENDING.with(|p| *p.borrow_mut() = None);
        let (items, owner) = (items.to_vec(), owner.to_string());
        cx.defer(move |cx| open(items, index, owner, cx));
        return;
    }
    if loading {
        return;
    }
    let key = format!("{}:{}", target.to_lowercase(), items.len());
    if has_more && ATTEMPTED.with(|a| a.borrow_mut().insert(key)) {
        cx.defer(super::load_more_souvenirs);
        return;
    }
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// What the content warning opens once allowed.
enum WarningTarget {
    /// The lightbox, from a card or the deep link.
    Open {
        items: Vec<Value>,
        index: usize,
        owner_id: String,
    },
    /// A step inside the open lightbox.
    Step(usize),
}

/// The souvenir waiting for the content warning: the confirmation over
/// the page (or the lightbox) until it is allowed or refused.
struct Warning {
    /// None once answered (the modal fades out).
    target: Option<WarningTarget>,
    souvenir: Value,
    motion: ModalMotion,
}

/// The warning waits for an answer.
fn warning_pending() -> bool {
    WARNING.with(|w| w.borrow().as_ref().is_some_and(|w| w.target.is_some()))
}

thread_local! {
    static WARNING: RefCell<Option<Warning>> = const { RefCell::new(None) };
    /// The souvenirs allowed once, until the lightbox closes.
    static REVEALED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Not allowed yet, and the souvenir asks for the content warning
/// (`souvenirs::warn`).
fn needs_warning(souvenir: &Value) -> bool {
    !REVEALED.with(|r| r.borrow().contains(text(souvenir, "id")))
        && crate::pages::profile::souvenirs::warn(souvenir)
}

fn warn_before(target: WarningTarget, souvenir: Value, cx: &mut App) {
    let mut motion = ModalMotion::new();
    motion.set_visible(true, Instant::now());
    WARNING.with(|w| {
        *w.borrow_mut() = Some(Warning {
            target: Some(target),
            souvenir,
            motion,
        })
    });
    redraw(cx);
}

/// Opens a souvenir: one of an adults-only game asks first.
pub fn open(items: Vec<Value>, index: usize, owner_id: String, cx: &mut App) {
    if let Some(souvenir) = items.get(index).filter(|s| needs_warning(s)).cloned() {
        warn_before(
            WarningTarget::Open {
                items,
                index,
                owner_id,
            },
            souvenir,
            cx,
        );
        return;
    }
    open_now(items, index, owner_id, cx);
}

/// Opens the lightbox on the profile's souvenirs, at this one.
fn open_now(items: Vec<Value>, index: usize, owner_id: String, cx: &mut App) {
    let me = crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
    let is_owner = me.as_deref() == Some(owner_id.as_str());
    OPENER.with(|o| *o.borrow_mut() = nav::current_focus_id());
    STATE.with(|s| {
        *s.borrow_mut() = Some(Open {
            items,
            index,
            owner_id,
            is_owner,
            slide: None,
            liking: HashSet::new(),
            updating: HashSet::new(),
            deleting: false,
            reported: HashSet::new(),
            delete_motion: ModalMotion::new(),
        })
    });
    redraw(cx);
}

/// Closes the lightbox: the focus back to the card (in gamepad mode); what
/// was allowed asks again next time.
fn close(window: &mut Window, cx: &mut App) {
    STATE.with(|s| *s.borrow_mut() = None);
    REVEALED.with(|r| r.borrow_mut().clear());
    if let Some(id) = OPENER.with(|o| o.borrow_mut().take())
        && nav::input_mode() == hydra_bp_nav::input_mode::InputMode::Gamepad
    {
        nav::set_focus(&id, window);
    }
    redraw(cx);
}

/// Steps to another souvenir: not while a slide runs or the content
/// warning shows; a souvenir that needs the warning asks first (no slide).
fn navigate(next: usize, cx: &mut App) {
    let now = Instant::now();
    if warning_pending() {
        return;
    }
    let warn = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        let running = open.slide.is_some_and(|(_, direction, at)| {
            direction != 0 && now.duration_since(at).as_secs_f32() * 1000. < SLIDE_MS
        });
        if running || next == open.index {
            return None;
        }
        let item = open.items.get(next)?;
        if needs_warning(item) {
            return Some(item.clone());
        }
        let direction = if next > open.index { 1 } else { -1 };
        open.slide = Some((open.index, direction, now));
        open.index = next;
        None
    });
    if let Some(souvenir) = warn {
        warn_before(WarningTarget::Step(next), souvenir, cx);
        return;
    }
    redraw(cx);
}

/// The content warning allowed: allowed until the lightbox closes, and
/// opened (in place, no slide: the direction is 0).
fn confirm_warning(cx: &mut App) {
    let Some((target, id)) = WARNING.with(|w| {
        let mut w = w.borrow_mut();
        let warning = w.as_mut()?;
        let target = warning.target.take()?;
        warning.motion.set_visible(false, Instant::now());
        Some((target, text(&warning.souvenir, "id").to_string()))
    }) else {
        return;
    };
    REVEALED.with(|r| r.borrow_mut().insert(id));
    match target {
        WarningTarget::Open {
            items,
            index,
            owner_id,
        } => open_now(items, index, owner_id, cx),
        WarningTarget::Step(next) => {
            let now = Instant::now();
            STATE.with(|s| {
                if let Some(open) = s.borrow_mut().as_mut()
                    && open.items.get(next).is_some()
                {
                    open.slide = Some((open.index, 0, now));
                    open.index = next;
                }
            });
            redraw(cx);
        }
    }
}

/// The content warning refused.
fn dismiss_warning(cx: &mut App) {
    WARNING.with(|w| {
        if let Some(warning) = w.borrow_mut().as_mut() {
            warning.target = None;
            warning.motion.set_visible(false, Instant::now());
        }
    });
    redraw(cx);
}

/// The content warning (a `ConfirmationModal`, not closed from its
/// backdrop) while a souvenir waits for it.
pub fn render_warning(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    let (mounted, title) = WARNING.with(|w| {
        let w = w.borrow();
        w.as_ref()
            .map(|warning| {
                (
                    warning.motion.mounted(now),
                    text(&warning.souvenir, "gameTitle").to_string(),
                )
            })
            .unwrap_or((false, String::new()))
    });
    if !mounted {
        // refused and faded out
        WARNING.with(|w| {
            let mut w = w.borrow_mut();
            if w.as_ref()
                .is_some_and(|warning| !warning.motion.mounted(now))
            {
                *w = None;
            }
        });
        return None;
    }
    let motion = WARNING.with(|w| {
        w.borrow_mut()
            .as_mut()
            .map(|warning| std::mem::take(&mut warning.motion))
    })?;
    let title = if title.is_empty() {
        t("unknown_game").to_string()
    } else {
        title
    };
    let modal = ConfirmationModal {
        layer_id: "souvenir-content-warning".into(),
        title: t("souvenir_content_warning_title"),
        description: exact(&tr_with(
            "user_profile.souvenir_content_warning_description",
            &[("title", title.into())],
        )),
        confirm_label: exact(&tr("game_details.allow_nsfw_content")),
        cancel_label: exact(&tr("game_details.refuse_nsfw_content")),
        on_close: Handler::new(|_, cx| dismiss_warning(cx)),
        on_confirm: Handler::new(|_, cx| confirm_warning(cx)),
        loading: false,
        danger: false,
        close_on_backdrop: false,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    WARNING.with(|w| {
        if let Some(warning) = w.borrow_mut().as_mut() {
            warning.motion = motion;
        }
    });
    modal.map(|m| crate::big_picture::components::window_portal(m, window))
}

/// The profile's souvenirs changed (a like, a delete): the lightbox's list
/// follows by id.
pub fn sync(items: &[Value]) {
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut()
            // (the lightbox keeps its own likes and visibility: only a
            // page loaded or a souvenir gone changes the list)
            && open.items.len() != items.len()
        {
            let current = open
                .items
                .get(open.index)
                .map(|v| text(v, "id").to_string());
            open.items = items.to_vec();
            if let Some(at) =
                current.and_then(|id| open.items.iter().position(|v| text(v, "id") == id))
            {
                open.index = at;
            }
        }
    });
}

fn with_item(id: &str, f: impl FnOnce(&mut Value)) {
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut()
            && let Some(item) = open.items.iter_mut().find(|v| text(v, "id") == id)
        {
            f(item);
        }
    });
}

/// The like: optimistic, the main page's request, rolled back on error.
fn like(souvenir: &Value, cx: &mut App) {
    if crate::app::user_details().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let id = text(souvenir, "id").to_string();
    let Some(owner) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        open.liking
            .insert(id.clone())
            .then(|| open.owner_id.clone())
    }) else {
        return;
    };
    let count = souvenir
        .get("likeCount")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let liked = souvenir
        .get("likedByMe")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    with_item(&id, |item| {
        item["likeCount"] = Value::from((count + if liked { -1 } else { 1 }).max(0));
        item["likedByMe"] = Value::Bool(!liked);
    });
    redraw(cx);
    let done_id = id.clone();
    crate::pages::profile::souvenir_requests::like(&owner, &id, move |result, cx| {
        STATE.with(|s| {
            if let Some(open) = s.borrow_mut().as_mut() {
                open.liking.remove(&done_id);
            }
        });
        if let Err(error) = result {
            log::error!("Failed to like souvenir: {error}");
            with_item(&done_id, |item| {
                item["likeCount"] = Value::from(count);
                item["likedByMe"] = Value::Bool(liked);
            });
            crate::big_picture::components::toast::show_error(
                t("souvenir_like_failed").to_string(),
                settings_toast(),
                cx,
            );
        }
        redraw(cx);
    });
}

/// Makes the souvenir public or private.
fn toggle_visibility(souvenir: &Value, cx: &mut App) {
    let id = text(souvenir, "id").to_string();
    let started = STATE.with(|s| {
        s.borrow_mut()
            .as_mut()
            .is_some_and(|open| open.updating.insert(id.clone()))
    });
    if !started {
        return;
    }
    let visibility = if text(souvenir, "visibility") == "PRIVATE" {
        "PUBLIC"
    } else {
        "PRIVATE"
    };
    redraw(cx);
    let done_id = id.clone();
    crate::pages::profile::souvenir_requests::set_visibility(&id, visibility, move |result, cx| {
        STATE.with(|s| {
            if let Some(open) = s.borrow_mut().as_mut() {
                open.updating.remove(&done_id);
            }
        });
        let toast = crate::big_picture::components::toast::show_success;
        match result {
            Ok(()) => {
                with_item(&done_id, |item| {
                    item["visibility"] = Value::from(visibility)
                });
                toast(
                    t(if visibility == "PRIVATE" {
                        "souvenir_hidden_successfully"
                    } else {
                        "souvenir_shown_successfully"
                    })
                    .to_string(),
                    settings_toast(),
                    cx,
                );
            }
            Err(error) => {
                log::error!("Failed to update souvenir visibility: {error}");
                crate::big_picture::components::toast::show_error(
                    t("souvenir_visibility_failed").to_string(),
                    settings_toast(),
                    cx,
                );
            }
        }
        redraw(cx);
    });
}

/// The delete confirmed: deleted, the confirmation and the viewer close.
fn confirm_delete(cx: &mut App) {
    let Some(id) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        open.deleting = true;
        open.items
            .get(open.index)
            .map(|v| text(v, "id").to_string())
    }) else {
        return;
    };
    redraw(cx);
    crate::pages::profile::souvenir_requests::delete(&id.clone(), move |result, cx| {
        match result {
            Ok(()) => {
                crate::big_picture::components::toast::show_success(
                    t("souvenir_deleted_successfully").to_string(),
                    settings_toast(),
                    cx,
                );
                crate::big_picture::pages::profile::souvenir_removed(&id, cx);
                STATE.with(|s| *s.borrow_mut() = None);
            }
            Err(error) => {
                log::error!("Failed to delete souvenir: {error}");
                crate::big_picture::components::toast::show_error(
                    t("souvenir_deletion_failed").to_string(),
                    settings_toast(),
                    cx,
                );
                STATE.with(|s| {
                    if let Some(open) = s.borrow_mut().as_mut() {
                        open.deleting = false;
                    }
                });
            }
        }
        redraw(cx);
    });
}

/// The report modal answered: reported (the button reads Reported).
pub fn mark_reported(id: &str) {
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut() {
            open.reported.insert(id.to_string());
        }
    });
}

/// A square picture of `size` (cropped to cover), its corners at `radius`.
fn square(url: &str, size: f32, radius: f32, scale: f32) -> Option<AnyElement> {
    let dev = (size * scale).round() as u32;
    let image = art::picture(
        &format!("bp-souvenir-square:{dev}:{url}"),
        url,
        move |image| Made::from(art::cover_fill(&image, dev, dev)),
    )
    .image()?;
    Some(
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .rounded(px(radius))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
    )
}

/// The souvenir's achievements other than the primary one: a 34px icon
/// (the trophy when it has none), the name and description on one line
/// each, cut with an ellipsis; scrolls past 308px or the window's height
/// less 128px, whichever is less.
fn achievement_list(souvenir: &Value, primary_name: &str, scale: f32, vh: f32) -> AnyElement {
    let secondary = theme::text_secondary();
    let rows = souvenir
        .get("achievements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| text(a, "name").to_uppercase() != primary_name)
        .map(|a| {
            let icon_url = text(a, "achievementIcon");
            let description = text(a, "description");
            div()
                .flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap(px(theme::spacing(1.)))
                .min_h(px(38.))
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(34.))
                        .overflow_hidden()
                        .rounded(px(5.))
                        .bg(white(0.08))
                        .child(
                            match (!icon_url.is_empty())
                                .then(|| square(icon_url, 34., 5., scale))
                                .flatten()
                            {
                                Some(picture) => picture,
                                None => icon("trophy", 16., secondary).into_any_element(),
                            },
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_color(theme::text())
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .font_weight(FontWeight::BOLD)
                                .child(text(a, "displayName").to_string()),
                        )
                        .when(!description.is_empty(), |d| {
                            d.child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_color(secondary)
                                    .text_size(px(12.))
                                    .line_height(theme::normal_line_height(12.))
                                    .child(description.to_string()),
                            )
                        }),
                )
                .into_any_element()
        })
        .collect::<Vec<_>>();
    div()
        .id(gpui::SharedString::from(format!(
            "souvenir-lightbox-achievement-list:{}",
            text(souvenir, "id")
        )))
        .flex()
        .flex_col()
        .gap(px(theme::spacing(0.5)))
        .w_full()
        .min_w_0()
        .max_h(px(308f32.min(vh - 128.).max(0.)))
        .pr(px(theme::spacing(0.5)))
        .overflow_y_scroll()
        .children(rows)
        .into_any_element()
}

/// One souvenir's dialog.
fn dialog(souvenir: &Value, open: &Open, interactive: bool, window: &mut Window) -> AnyElement {
    let scale = window.scale_factor();
    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let max_w = (vw - 144.).clamp(1., 1600.);
    let max_h = (vh * 0.9 - INFO_HEIGHT).max(1.);
    let ids = ids(souvenir);
    let achievement = crate::pages::profile::souvenirs::primary(souvenir);
    let rare = achievement.get("isRare").and_then(Value::as_bool) == Some(true);
    let platinum = achievement.get("isPlatinum").and_then(Value::as_bool) == Some(true);
    let primary_name = text(&achievement, "name").to_uppercase();
    let others = souvenir
        .get("achievements")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|a| text(a, "name").to_uppercase() != primary_name)
                .count()
        })
        .unwrap_or(0);

    // the picture: decoded at the fitted size (the placeholder until then)
    let url = text(souvenir, "imageUrl").to_string();
    let decoded = (!url.is_empty())
        .then(|| {
            let key = format!("bp-souvenir-full:{url}");
            art::picture(&key, &url, |image| Made::from(image.to_rgba8())).image()
        })
        .flatten();
    let frame = match decoded {
        Some(image) => {
            let size = image.size(0);
            let (iw, ih) = (
                (size.width.0 as f32).max(1.),
                (size.height.0 as f32).max(1.),
            );
            let fit = (max_w / iw).min(max_h / ih);
            let (w, h) = (iw * fit, ih * fit);
            // contained, bilinear into its snapped rect, at the frame's size;
            // the decoded picture scaled by the GPU until that is made
            let (dw, dh) = ((w * scale).round() as u32, (h * scale).round() as u32);
            // the frame's fractional offset from the pixel GPUI snaps it to
            // (its unsnapped box, probed last frame: the dialog's top is
            // fractional, 113.59 at 1920x1080)
            const PROBE: &str = "souvenir-lightbox-frame";
            let fraction = |v: gpui::Pixels| {
                let d = f64::from(f32::from(v) * scale);
                d - (d + 0.5).floor()
            };
            let (ox, oy) = crate::big_picture::components::fx::bounds(PROBE)
                .filter(|_| interactive)
                .map(|b| (fraction(b.origin.x), fraction(b.origin.y)))
                .unwrap_or((0., 0.));
            let content = [ox, oy, f64::from(w * scale), f64::from(h * scale)];
            let image = art::picture(
                &format!("bp-souvenir-fit:{dw}x{dh}:{ox:.3},{oy:.3}:{url}"),
                &url,
                move |image| Made::from(art::contain_fill_blink(&image, dw, dh, content)),
            )
            .image()
            .unwrap_or(image);
            div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .overflow_hidden()
                .rounded_t(px(16.))
                .bg(theme::surface())
                .when(interactive, |d| {
                    d.child(crate::big_picture::components::fx::probe_exact(PROBE))
                })
                .child(
                    // (a div's clip is square: the picture rounds itself)
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded_t(px(16.))
                        .object_fit(ObjectFit::Contain),
                )
        }
        None => {
            // no picture yet: the placeholder
            let w = (vw - 144.).min(1280.).max(1.);
            div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(w * 9. / 16.))
                .rounded_t(px(16.))
                .bg(theme::surface())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .opacity(0.55)
                        .child(icon("image", 64., theme::text_secondary())),
                )
        }
    };

    let secondary = theme::text_secondary();
    let icon_url = text(&achievement, "achievementIcon");
    let summary_icon = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(80.))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme::surface())
        .child(
            match (!icon_url.is_empty())
                .then(|| square(icon_url, 80., 8., scale))
                .flatten()
            {
                Some(picture) => picture,
                None => icon("trophy", 28., secondary).into_any_element(),
            },
        );
    let rarity = (platinum || rare).then(|| {
        let (border, bg, fg, label) = if platinum {
            (
                theme::rgba8(12, 241, 202, 0.7),
                theme::rgba8(4, 44, 40, 0.88),
                crate::theme::hex(0x7af7e2),
                "platinum_souvenir",
            )
        } else {
            (
                theme::rgba8(244, 165, 16, 0.65),
                theme::rgba8(48, 32, 4, 0.88),
                crate::theme::hex(0xffd36d),
                "rare_souvenir",
            )
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(theme::spacing(0.5)))
            .py(px(theme::spacing(0.75)))
            .px(px(theme::spacing(1.)))
            .border_1()
            .border_color(border)
            .rounded(px(6.))
            .bg(bg)
            .text_color(fg)
            .text_size(px(13.))
            .line_height(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon("trophy-fill", 16., fg))
            .child(t(label))
    });
    // (made inside the summary's group: focus items join the group they are
    // made in)
    let make_others = || {
        (others > 0).then(|| {
            let focused = nav::is_focus_visible(&ids.others);
            let trigger = crate::big_picture::nav::elements::FocusItem::new(ids.others.clone())
                .wrap(
                    div()
                        .id(gpui::SharedString::from(ids.others.clone()))
                        .relative()
                        .flex_none()
                        .text_color(secondary)
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(focused, |d| {
                            d.child(crate::big_picture::components::outline(
                                1.,
                                2.,
                                2.,
                                theme::primary(),
                            ))
                        })
                        .child(exact(&tr_count(
                            "user_profile.souvenir_other_achievements",
                            others as f64,
                            &[],
                        ))),
                );
            // the tooltip with the other achievements, shown on hover or focus
            let list = achievement_list(souvenir, &primary_name, scale, vh);
            Tooltip::new(format!("{}-tip", ids.others), "")
                .position(tooltip::Position::Top)
                .focused(nav::is_focused(&ids.others))
                .rich(
                    list,
                    tooltip::Rich {
                        width: 460f32.min(vw - 160.).max(0.),
                        max_height: 340f32.min(vh - 96.).max(0.),
                        padding: theme::spacing(2.),
                    },
                )
                .render_any(trigger.into_any_element())
        })
    };
    let language = crate::app::i18n().language().to_string();
    let unlocked = hydra_bp_data::helpers::date::format_relative_date(
        achievement
            .get("unlockTime")
            .and_then(Value::as_f64)
            .map(hydra_bp_data::helpers::date::DateInput::Millis),
        Some(&language),
        None,
        chrono::Utc::now().timestamp_millis() as f64,
    );
    let game_icon = text(souvenir, "gameIconUrl");
    let description = text(&achievement, "description");
    let copy = div()
        .flex()
        .flex_1()
        .flex_col()
        .gap(px(theme::spacing(1.)))
        .min_w_0()
        .child(Group::horizontal(ids.summary.clone()).scope(|| {
            div()
                .relative()
                .flex()
                .items_start()
                .gap(px(theme::spacing(1.5)))
                .min_w_0()
                .child(nav::elements::region_probe(&ids.summary))
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(24.))
                        .line_height(theme::normal_line_height(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_clamp(2)
                        .child(text(&achievement, "displayName").to_string()),
                )
                .children(make_others())
                .children(rarity)
        }))
        .when(!description.is_empty(), |d| {
            d.child(
                div()
                    .text_color(secondary)
                    .line_clamp(3)
                    .child(description.to_string()),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(theme::spacing(1.)))
                .text_color(secondary)
                .text_size(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(1.)))
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded(px(4.))
                                .overflow_hidden()
                                .child(
                                    match (!game_icon.is_empty())
                                        .then(|| square(game_icon, 24., 4., scale))
                                        .flatten()
                                    {
                                        Some(picture) => picture,
                                        None => icon("game-controller", 16., secondary)
                                            .into_any_element(),
                                    },
                                ),
                        )
                        .child(if text(souvenir, "gameTitle").is_empty() {
                            t("unknown_game").to_string()
                        } else {
                            text(souvenir, "gameTitle").to_string()
                        }),
                )
                .child(
                    div()
                        .size(px(4.))
                        .flex_none()
                        .rounded_full()
                        .bg(secondary)
                        .opacity(0.7),
                )
                .child(div().opacity(0.65).child(exact(&tr_with(
                    "user_profile.souvenir_unlocked_on",
                    &[("date", unlocked.into())],
                )))),
        );

    // the actions
    let id = text(souvenir, "id").to_string();
    let signed_in = crate::app::user_details().is_some();
    let liked = souvenir.get("likedByMe").and_then(Value::as_bool) == Some(true);
    let target = souvenir.clone();
    let actions = Group::horizontal(ids.actions.clone()).scope(|| {
        let like_button = Button::new(
            ids.like.clone(),
            souvenir
                .get("likeCount")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .to_string(),
        )
        .variant(Variant::Secondary)
        .size(Size::Small)
        .icon(if liked { "heart-fill" } else { "heart" }, 20.)
        .disabled(!signed_in)
        .loading(open.liking.contains(&id))
        .on_click({
            let target = target.clone();
            Handler::new(move |_, cx| like(&target, cx))
        })
        .render(window);
        let mut row = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(&ids.actions))
            .child(like_button);
        if open.is_owner {
            let private = text(souvenir, "visibility") == "PRIVATE";
            let visibility = Button::new(
                ids.visibility.clone(),
                t(if private {
                    "show_souvenir"
                } else {
                    "hide_souvenir"
                }),
            )
            .variant(Variant::Secondary)
            .size(Size::Small)
            .icon(if private { "eye-closed" } else { "eye" }, 20.)
            .loading(open.updating.contains(&id))
            .on_click({
                let target = target.clone();
                Handler::new(move |_, cx| toggle_visibility(&target, cx))
            })
            .render(window);
            let mut delete = Button::new(ids.delete.clone(), "")
                .variant(Variant::Danger)
                .size(Size::Icon)
                .icon("trash", 20.)
                .disabled(open.deleting)
                .on_click(Handler::new(|_, cx| {
                    STATE.with(|s| {
                        if let Some(open) = s.borrow_mut().as_mut() {
                            open.delete_motion.set_visible(true, Instant::now());
                        }
                    });
                    redraw(cx);
                }));
            delete.label = None;
            row = row.child(visibility).child(delete.render(window));
        } else {
            let reported = open.reported.contains(&id);
            let owner = open.owner_id.clone();
            let report_id = id.clone();
            row = row.child(
                Button::new(
                    ids.report.clone(),
                    t(if reported { "reported" } else { "report" }),
                )
                .variant(Variant::Secondary)
                .size(Size::Small)
                .icon("flag", 20.)
                .disabled(reported)
                .on_click(Handler::new(move |_, cx| {
                    if crate::app::user_details().is_none() {
                        crate::services::auth::sign_in(cx);
                        return;
                    }
                    crate::big_picture::pages::screenshots::report_modal::open_souvenir(
                        &owner, &report_id, cx,
                    )
                }))
                .render(window),
            );
        }
        row
    });

    let info = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .min_w_0()
        .p(px(theme::spacing(3.)))
        .border_t_1()
        .border_color(white(0.1))
        .rounded_b(px(16.))
        .bg(theme::surface())
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(theme::spacing(3.)))
                .min_w_0()
                .child(summary_icon)
                .child(copy),
        )
        .child(actions);
    let body = div()
        .flex()
        .flex_col()
        .max_w(px(max_w))
        .rounded(px(16.))
        .bg(theme::surface())
        .child(frame)
        .child(info);
    if interactive {
        Group::vertical(ids.root.clone()).scope(|| {
            div()
                .relative()
                .child(nav::elements::region_probe(&ids.root))
                .child(body)
                .into_any_element()
        })
    } else {
        body.into_any_element()
    }
}

/// The lightbox (a layer over the window) while open.
pub fn render(window: &mut Window) -> Option<AnyElement> {
    let now = Instant::now();
    let snapshot = STATE.with(|s| {
        let s = s.borrow();
        let open = s.as_ref()?;
        Some((
            open.items.clone(),
            open.index,
            open.slide,
            open.is_owner,
            open.reported.clone(),
            open.delete_motion.mounted(now),
            open.deleting,
        ))
    })?;
    let (items, index, slide, is_owner, reported, confirming, deleting) = snapshot;
    let souvenir = items.get(index)?.clone();
    let ids = ids(&souvenir);
    let has_previous = index > 0;
    let has_next = index + 1 < items.len();
    let progress =
        slide.map(|(_, _, at)| (now.duration_since(at).as_secs_f32() * 1000. / SLIDE_MS).min(1.));
    if progress.is_some_and(|p| p < 1.) {
        window.request_animation_frame();
    }
    // a slide runs (the swap after the content warning has no direction
    // and isn't one)
    let navigating =
        progress.is_some_and(|p| p < 1.) && slide.is_some_and(|(_, direction, _)| direction != 0);
    let warning = warning_pending();
    // the last action: delete (owner), report (when it can take the
    // focus), else like
    let last_action = if is_owner {
        ids.delete.clone()
    } else if !reported.contains(text(&souvenir, "id")) {
        ids.report.clone()
    } else {
        ids.like.clone()
    };
    // B closes; Left on like / Right on the last action step; LB / RB
    // step (none while a confirmation shows)
    if !confirming && !warning {
        let mut actions = ScreenActions::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
            |window, cx| close(window, cx),
        )));
        let like_id = ids.like.clone();
        actions.direction.left = Some(ScreenActionDefinition::Handler(Handler::new(
            move |window, cx| {
                if has_previous && nav::current_focus_id().as_deref() == Some(like_id.as_str()) {
                    navigate(index - 1, cx);
                } else {
                    nav::move_focus(FocusDirection::Left, window);
                }
            },
        )));
        let last = last_action.clone();
        actions.direction.right = Some(ScreenActionDefinition::Handler(Handler::new(
            move |window, cx| {
                if has_next && nav::current_focus_id().as_deref() == Some(last.as_str()) {
                    navigate(index + 1, cx);
                } else {
                    nav::move_focus(FocusDirection::Right, window);
                }
            },
        )));
        nav::screen_actions("souvenir-lightbox", actions);
        use crate::big_picture::nav::input::{Listen, PadButton, listen};
        if has_previous {
            listen(
                "souvenir-lightbox-lb",
                Listen::Button(PadButton::LeftBumper),
                Handler::new(move |_, cx| navigate(index - 1, cx)),
            );
        }
        if has_next {
            listen(
                "souvenir-lightbox-rb",
                Listen::Button(PadButton::RightBumper),
                Handler::new(move |_, cx| navigate(index + 1, cx)),
            );
        }
    }

    let vw = f32::from(window.viewport_size().width);
    let open = STATE.with(|s| {
        let s = s.borrow();
        s.as_ref().map(|o| Open {
            items: Vec::new(),
            index: o.index,
            owner_id: o.owner_id.clone(),
            is_owner: o.is_owner,
            slide: o.slide,
            liking: o.liking.clone(),
            updating: o.updating.clone(),
            deleting: o.deleting,
            reported: o.reported.clone(),
            delete_motion: ModalMotion::new(),
        })
    })?;
    // the slide: the new one from `direction * 100%`, the old one out to
    // `-direction * 100%`
    let ease = |p: f32| crate::theme::cubic_bezier(0.4, 0., 0.2, 1., p);
    let mut slides: Vec<AnyElement> = Vec::new();
    if let (Some((previous, direction, _)), Some(p)) = (slide, progress.filter(|p| *p < 1.))
        && let Some(old) = items.get(previous)
    {
        let x = -(direction as f32) * vw * ease(p);
        slides.push(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .transform(ElementTransform::translate(px(x), px(0.)))
                .child(dialog(old, &open, false, window))
                .into_any_element(),
        );
    }
    let entering_x = match (slide, progress) {
        (Some((_, direction, _)), Some(p)) if p < 1. => direction as f32 * vw * (1. - ease(p)),
        _ => 0.,
    };
    let initial = if slide.is_some_and(|(_, d, _)| d > 0) {
        last_action.clone()
    } else {
        ids.like.clone()
    };
    let current = nav::elements::without_region(|| {
        Layer::new(format!("souvenir-lightbox-layer:{}", text(&souvenir, "id")))
            .generated()
            .root_region(ids.root.clone())
            .initial_focus(initial)
            .scope(|| dialog(&souvenir, &open, true, window))
    });
    slides.push(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .transform(ElementTransform::translate(px(entering_x), px(0.)))
            .child(current)
            .into_any_element(),
    );

    let nav_button = |left: bool| {
        let pointer = nav::pointer_events();
        let id = if left {
            "souvenir-lightbox-nav-left"
        } else {
            "souvenir-lightbox-nav-right"
        };
        let target = if left {
            index.saturating_sub(1)
        } else {
            index + 1
        };
        div()
            .id(id)
            .absolute()
            .top(gpui::relative(0.5))
            .mt(px(-24.))
            .map(|d| {
                if left {
                    d.left(px(theme::spacing(3.)))
                } else {
                    d.right(px(theme::spacing(3.)))
                }
            })
            .flex()
            .items_center()
            .justify_center()
            .size(px(48.))
            .rounded_full()
            .border_1()
            .border_color(theme::secondary_border())
            .bg(crate::theme::black(0.65))
            .when(navigating || warning, |d| d.opacity(0.6))
            .when(pointer && !navigating && !warning, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(white(0.15)))
                    .on_click(move |_, _, cx| navigate(target, cx))
            })
            .child(icon(
                if left { "caret-left" } else { "caret-right" },
                32.,
                theme::text(),
            ))
    };

    let fade = crate::big_picture::components::fx::level(
        "souvenir-lightbox-backdrop",
        true,
        200.,
        crate::theme::ease_in_out,
        window,
    );
    let el = crate::big_picture::components::backdrop::backdrop(fade, None)
        .id("souvenir-lightbox-backdrop")
        .child(
            div()
                .id("souvenir-lightbox-overlay")
                .absolute()
                .inset_0()
                .overflow_hidden()
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    if !navigating && !warning {
                        close(window, cx);
                    }
                })
                .children(slides)
                .when(has_previous, |d| d.child(nav_button(true)))
                .when(has_next, |d| d.child(nav_button(false))),
        )
        .into_any_element();
    let _ = deleting;
    Some(crate::big_picture::components::window_portal(el, window))
}

/// The delete confirmation, over the lightbox.
pub fn render_delete(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    let (mounted, loading) = STATE.with(|s| {
        let s = s.borrow();
        s.as_ref()
            .map(|o| (o.delete_motion.mounted(now), o.deleting))
            .unwrap_or((false, false))
    });
    if !mounted {
        return None;
    }
    let motion = STATE.with(|s| {
        s.borrow_mut()
            .as_mut()
            .map(|o| std::mem::take(&mut o.delete_motion))
    })?;
    let modal = ConfirmationModal {
        layer_id: "souvenir-lightbox-delete-confirmation".into(),
        title: t("delete_souvenir_modal_title"),
        description: t("delete_souvenir_modal_description"),
        confirm_label: t("delete_souvenir_modal_delete_button"),
        cancel_label: exact(&tr("modal.cancel")),
        on_close: Handler::new(|_, cx| {
            STATE.with(|s| {
                if let Some(open) = s.borrow_mut().as_mut()
                    && !open.deleting
                {
                    open.delete_motion.set_visible(false, Instant::now());
                }
            });
            redraw(cx);
        }),
        on_confirm: Handler::new(|_, cx| confirm_delete(cx)),
        loading,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut() {
            open.delete_motion = motion;
        }
    });
    modal.map(|m| crate::big_picture::components::window_portal(m, window))
}
