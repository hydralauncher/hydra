//! The profile's read-only modals: all badges, all friends (pages of 20,
//! the next one near the end) and the avatar's fullscreen viewer.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    MouseButton, ParentElement, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled,
    Window, div, img, millis, prelude::*, px, svg,
};
use hydra_core::profile;
use serde_json::Value;

use super::rail::profile_avatar;
use super::{ProfilePage, opt_text, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame, modal_frame_pinned};
use crate::nav::NavEvent;
use crate::theme::{self, black, ease, hex, white};
use crate::ui_thread;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Badges,
    Friends,
    AddFriend,
    Report,
}

#[derive(Default)]
pub(super) struct Modals {
    pub open: Option<(Kind, ModalAnim)>,
    friends: Vec<Value>,
    friends_total: i64,
    friends_page: usize,
    friends_loading: bool,
    friends_request: u64,
    scroll: ScrollArea,
    /// the avatar's fullscreen viewer: its picture and image-appear (0.3s
    /// from when the picture arrives)
    avatar: Option<(Option<crate::anim_image::Picture>, Option<Instant>)>,
    /// its keys (Escape)
    avatar_focus: Option<gpui::FocusHandle>,
}

impl ProfilePage {
    pub(super) fn open_modal(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.modals.open = Some((kind, ModalAnim::opening()));
        self.modals.scroll.reset();
        if kind == Kind::Friends {
            self.modals.friends.clear();
            self.modals.friends_total = 0;
            self.modals.friends_page = 0;
            self.modals.friends_loading = false;
            self.fetch_friends(0, cx);
        }
        cx.notify();
    }

    pub(super) fn close_modal_pub(&mut self, cx: &mut Context<Self>) {
        self.close_modal(cx);
    }

    fn close_modal(&mut self, cx: &mut Context<Self>) {
        if let Some((_, anim)) = self.modals.open.as_mut() {
            anim.close();
        }
        cx.notify();
    }

    fn friends_has_more(&self) -> bool {
        self.modals.friends_page * profile::FRIENDS_PAGE_SIZE
            < self.modals.friends_total.max(0) as usize
            || (self.modals.friends_page == 0 && self.modals.friends_loading)
    }

    fn fetch_friends(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.modals.friends_loading {
            return;
        }
        let Some(profile) = &self.profile else { return };
        let user_id = (!self.is_me()).then(|| text(profile, "id").to_string());
        self.modals.friends_loading = true;
        self.modals.friends_request += 1;
        let request = self.modals.friends_request;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-friends",
            move || {
                profile::fetch_friends(
                    &api,
                    user_id.as_deref(),
                    profile::FRIENDS_PAGE_SIZE,
                    page * profile::FRIENDS_PAGE_SIZE,
                    &["steam", "launchbox"],
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page_view, cx| {
                    let m = &mut page_view.modals;
                    if m.friends_request != request {
                        return;
                    }
                    m.friends_loading = false;
                    match result {
                        Ok(response) => {
                            let list = response
                                .get("friends")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            m.friends_total = response
                                .get("totalFriends")
                                .and_then(Value::as_i64)
                                .unwrap_or(0);
                            if page == 0 {
                                m.friends = list;
                            } else {
                                m.friends.extend(list);
                            }
                            m.friends_page = page + 1;
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to fetch friends: {error}")
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// The avatar's fullscreen viewer: the full picture, 88% of the window.
    pub(super) fn open_avatar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = self
            .profile
            .as_ref()
            .and_then(|p| opt_text(p, "profileImageUrl"))
            .map(str::to_string)
        else {
            return;
        };
        // the overlay shows at once; the picture pops in once it loaded
        self.modals.avatar = Some((None, None));
        let focus = self
            .modals
            .avatar_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        window.focus(&focus, cx);
        let width = (f32::from(window.viewport_size().width) * app::scale()).ceil() as u32;
        let weak = cx.entity().downgrade();
        crate::images::load_processed_animated(
            url,
            move |img| crate::anim_image::fit_width(img.into_rgba8(), width),
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(avatar) = page.modals.avatar.as_mut() {
                        avatar.0 = Some(image);
                        avatar.1 = Some(Instant::now());
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// The viewer closes at once (no closing animation).
    fn close_avatar(&mut self, cx: &mut Context<Self>) {
        self.modals.avatar = None;
        cx.notify();
    }

    fn badges_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(profile) = self.profile.clone() else {
            return div().into_any_element();
        };
        let language = app::i18n().language().to_string();
        let unlock_dates: HashMap<String, String> = profile
            .get("badgesDetails")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|b| (text(b, "badge"), text(b, "unlockedAt")))
                    .collect()
            })
            .unwrap_or_default();
        let names: Vec<String> = profile
            .get("badges")
            .and_then(Value::as_array)
            .map(|b| {
                b.iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let catalog = self.badge_catalog.clone();
        let mut rows = Vec::new();
        for name in &names {
            let Some(badge) = catalog.iter().find(|b| text(b, "name") == *name) else {
                continue;
            };
            let url = badge
                .get("badge")
                .and_then(|b| b.get("url"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let icon_img = self.small_image(&url, 32.0, cx);
            let unlocked_on = unlock_dates
                .get(name)
                .and_then(|d| hydra_core::library::parse_iso_millis(d))
                .map(|ms| {
                    app::i18n().t_with(
                        "user_profile.badge_unlocked_on",
                        &[("date", hydra_i18n::date::format_date(&language, ms).into())],
                    )
                })
                .unwrap_or_default();
            rows.push(
                div()
                    .id(SharedString::from(format!("all-badges-{name}")))
                    .p(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .rounded(px(8.))
                    .bg(white(0.05))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(|s| s.bg(white(0.1)))
                    .child(crate::components::tooltip::attach(
                        div()
                            .id(SharedString::from(format!("all-badges-icon-{name}")))
                            .size(px(48.))
                            .flex_none()
                            .rounded(px(8.))
                            .overflow_hidden()
                            .bg(hex(theme::BACKGROUND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(icon_img.map(|i| {
                                img(i).size(px(32.)).object_fit(gpui::ObjectFit::Contain)
                            })),
                        format!("all-badges-{name}"),
                        unlocked_on,
                        crate::components::tooltip::Place::Top,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::BODY))
                                    .child(text(badge, "title")),
                            )
                            .child(
                                div()
                                    .min_h(px(20.))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(white(0.6))
                                    .child(text(badge, "description")),
                            ),
                    )
                    .into_any_element(),
            );
        }
        div()
            .pr(px(8.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(rows)
            .into_any_element()
    }

    fn friends_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.modals.friends.is_empty() && !self.modals.friends_loading {
            return div()
                .h(px(19. + 64.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(theme::BODY))
                .child(tr("user_profile.no_friends_added"))
                .into_any_element();
        }
        let friends = self.modals.friends.clone();
        let mut rows = Vec::new();
        for friend in &friends {
            let avatar = self.small_image(&text(friend, "profileImageUrl"), 40.0, cx);
            let has_avatar = opt_text(friend, "profileImageUrl").is_some();
            let game = friend.get("currentGame").filter(|g| g.is_object());
            let game_icon = game
                .and_then(|g| opt_text(g, "iconUrl"))
                .map(str::to_string);
            let game_img = game_icon
                .as_deref()
                .and_then(|u| self.small_image(u, 16.0, cx));
            let id = text(friend, "id");
            rows.push(
                div()
                    .id(SharedString::from(format!("all-friends-{id}")))
                    // focusable as a button (the ring), Enter / Space
                    .map(crate::components::focus::keyboard_button)
                    .p(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .rounded(px(8.))
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(|s| s.bg(white(0.05)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.close_modal(cx);
                        cx.emit(NavEvent::Navigate(format!("/profile/{id}")));
                    }))
                    .child(profile_avatar(avatar, has_avatar, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(crate::app::collapse_spaces(&text(
                                        friend,
                                        "displayName",
                                    ))),
                            )
                            .children(game.map(|g| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(match game_img {
                                        Some(i) => div()
                                            .size(px(16.))
                                            .rounded(px(4.))
                                            .overflow_hidden()
                                            .child(img(i).rounded(px(4.)).size_full())
                                            .into_any_element(),
                                        None if game_icon.is_some() => {
                                            div().size(px(16.)).into_any_element()
                                        }
                                        None => svg()
                                            .path(icon("steam-logo"))
                                            .size(px(16.))
                                            .text_color(hex(theme::MUTED))
                                            .into_any_element(),
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::MUTED))
                                            .child(text(g, "title")),
                                    )
                            })),
                    )
                    .into_any_element(),
            );
        }
        let loading = self.modals.friends_loading;
        let has_more = self.friends_has_more() && !loading && !friends.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .pr(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(rows),
            )
            .when(loading, |d| {
                d.child(
                    div()
                        .h(px(19. + 32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(hex(theme::BODY))
                        .child(format!("{}...", tr("user_profile.loading"))),
                )
            })
            .when(has_more, |d| {
                d.child(
                    div().pt(px(8.)).flex().justify_center().child(
                        div()
                            .id("all-friends-more")
                            .map(crate::components::focus::keyboard_button)
                            .h(px(40.))
                            .px(px(17.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme::border())
                            .hover(|s| s.bg(white(0.1)))
                            .cursor_pointer()
                            .text_size(px(theme::BUTTON_SIZE))
                            .text_color(hex(theme::MUTED))
                            .on_click(cx.listener(|page, _, _, cx| {
                                let next = page.modals.friends_page;
                                page.fetch_friends(next, cx);
                            }))
                            .child(tr("user_profile.load_more")),
                    ),
                )
            })
            .into_any_element()
    }

    /// The open modal (and the avatar viewer), over the window.
    pub(super) fn render_modals(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self
            .modals
            .open
            .as_ref()
            .is_some_and(|(_, anim)| anim.done(now))
        {
            self.modals.open = None;
        }
        if let Some(kind) = self.modals.open.as_ref().map(|(k, _)| *k) {
            let body = match kind {
                Kind::Badges => self.badges_body(cx),
                Kind::Friends => self.friends_body(cx),
                Kind::AddFriend => self.add_friend_body(cx),
                Kind::Report => self.report_body(window, cx),
            };
            let scrolls = matches!(kind, Kind::Badges | Kind::Friends);
            // up to 400px, then it scrolls; the next friends page near the end
            let limit = 400.0;
            let max = self.modals.scroll.max();
            if kind == Kind::Friends
                && max > 0.0
                && self.modals.scroll.offset(now) >= max - 40.0
                && self.friends_has_more()
                && !self.modals.friends_loading
            {
                let next = self.modals.friends_page;
                self.fetch_friends(next, cx);
            }
            let list = if !scrolls {
                body
            } else {
                let scrolled = self.modals.scroll.render(now, window, body);
                let list = div()
                    .id("profile-modal-list")
                    .h(px(self.modals.scroll.content_height().min(limit).max(1.0)))
                    .w(px(480.))
                    .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                        if page.modals.scroll.wheel(ev) {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(scrolled);
                list.into_any_element()
            };
            let (title, count) = match kind {
                Kind::Badges => {
                    let n = self
                        .profile
                        .as_ref()
                        .and_then(|p| p.get("badges"))
                        .and_then(Value::as_array)
                        .map(|b| b.len())
                        .unwrap_or(0);
                    (
                        tr("user_profile.badges"),
                        (n > 0).then(|| SharedString::from(n.to_string())),
                    )
                }
                Kind::Friends => {
                    let n = self.modals.friends_total;
                    (
                        tr("user_profile.friends"),
                        (n > 0).then(|| SharedString::from(n.to_string())),
                    )
                }
                Kind::AddFriend => (tr("user_profile.add_friends"), None),
                Kind::Report => (tr("user_profile.report_profile"), None),
            };
            let (_, anim) = self.modals.open.as_ref().unwrap();
            if anim.running(now) {
                window.request_animation_frame();
                crate::shell::animating();
            }
            let weak = cx.entity().downgrade();
            let spec = ModalSpec {
                title,
                description: None,
                large: false,
                no_padding: false,
                count,
            };
            let on_close = move |_: &mut Window, cx: &mut gpui::App| {
                let _ = weak.update(cx, |page, cx| page.close_modal(cx));
            };
            // the report modal: a click outside doesn't close it
            let frame = if kind == Kind::Report {
                modal_frame_pinned("profile-modal", spec, anim, now, list, on_close)
            } else {
                modal_frame("profile-modal", spec, anim, now, list, on_close)
            };
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                frame,
            ));
        }
        // the avatar viewer (not upscaled)
        if let Some((image, shown_at)) = self.modals.avatar.clone() {
            // @keyframes image-appear: opacity 0 -> 1, scale(.85) -> scale(1),
            // 0.3s cubic-bezier(0.34, 1.56, 0.64, 1) (it overshoots)
            let p = shown_at.map_or(0.0, |at| {
                (now.duration_since(at).as_secs_f32() / 0.3).min(1.0)
            });
            if shown_at.is_some() && p < 1.0 {
                window.request_animation_frame();
                crate::shell::animating();
            }
            let eased = theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, p);
            let viewport = window.viewport_size();
            // __image: max-width 100%, max-height 60vh, at its natural size
            let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height) * 0.6);
            // __close-button: hover scale(1.1) (transition: all ease 0.2s)
            let (close_scale, close_grow) = crate::components::grow::grow(
                "avatar-viewer-close-grow",
                crate::components::grow::GrowSpec {
                    hover: 1.1,
                    press: 1.1,
                    ms: 200.0,
                    easing: theme::ease,
                },
                true,
                window,
                cx,
            );
            let focus = self
                .modals
                .avatar_focus
                .get_or_insert_with(|| cx.focus_handle())
                .clone();
            let layer = div()
                .id("avatar-viewer")
                .absolute()
                .inset_0()
                .map(crate::overlay::block_presses)
                .track_focus(&focus)
                // Escape closes it (a window keydown listener)
                .on_key_down(cx.listener(|page, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        page.close_avatar(cx);
                        cx.stop_propagation();
                    }
                }))
                // .fullscreen-media-modal__overlay: rgba(0,0,0,.8), blur(2px)
                .bg(black(0.8))
                .backdrop_blur(px(2.))
                .flex()
                .items_center()
                .justify_center()
                // a mousedown anywhere but on the picture closes it (the X too)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|page, _, _, cx| page.close_avatar(cx)),
                )
                .children(image.map(|image| {
                    let size = image.size();
                    let (iw, ih) = (
                        size.width.0 as f32 / app::scale(),
                        size.height.0 as f32 / app::scale(),
                    );
                    let fit = (vw / iw.max(1.0)).min(vh / ih.max(1.0)).min(1.0);
                    // radius 8, box-shadow 0 8px 32px rgba(0,0,0,.5)
                    let picture = div()
                        .id("avatar-viewer-image")
                        .w(px(iw * fit))
                        .h(px(ih * fit))
                        .rounded(px(8.))
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(8.), black(0.5)).blur_radius(px(32.)),
                        ])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(img(image).size_full().rounded(px(8.)));
                    let picture = if p < 1.0 {
                        picture
                            .opacity(eased.clamp(0.0, 1.0))
                            .transform(gpui::ElementTransform::scale(0.85 + 0.15 * eased))
                    } else {
                        picture
                    };
                    picture.into_any_element()
                }))
                // __close-button: 40px from the top, 32px from the right, a
                // 24px X in a round black .5 button (.8 on hover)
                .child(
                    div()
                        .id("avatar-viewer-close")
                        .absolute()
                        .top(px(40.))
                        .right(px(32.))
                        .p(px(8.))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::border())
                        .bg(black(0.5))
                        .transitions(|tr| tr.bg(gpui::millis(200).with_easing(theme::ease)))
                        .hover(|s| s.bg(black(0.8)))
                        .cursor_pointer()
                        .map(|d| crate::components::grow::track(d, &close_grow))
                        .map(|d| crate::components::grow::scaled(d, close_scale))
                        .child(
                            gpui::svg()
                                .path(crate::assets::icon("x"))
                                .size(px(24.))
                                .text_color(hex(theme::BODY)),
                        ),
                );
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                layer,
            ));
        }
        out
    }
}
