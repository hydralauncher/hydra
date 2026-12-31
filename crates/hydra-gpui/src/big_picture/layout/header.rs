//! The header: the back button with the page's title, and the catalogue
//! search that opens across the header.
//!
//! The search opens on its own when the navigation focus lands on its
//! trigger (`header-search-input`), takes the keyboard, and closes on B,
//! Escape, a press outside, or the focus leaving it. Typing outside the
//! catalogue opens `/catalogue?title=...`; on the catalogue it rewrites
//! `?title=` in place.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use gpui_elements::editable_text::text_input;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::{icon, input::InputState};
use crate::big_picture::motion::{Tween, css_ease_in_out, ease_in_out};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::theme;
use crate::big_picture::theme::{rgba8, white};
use crate::theme::{hex, hsla};

const HEADER_BACK_BUTTON_ID: &str = "header-back-button";
pub const HEADER_SEARCH_INPUT_ID: &str = "header-search-input";
const MAX_SEARCH_LENGTH: usize = 255;
const VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX: &str = "big-picture-virtual-keyboard-key-";

/// One of the two search icons, which slide and fade in and out.
struct PresenceIcon {
    x: Tween,
    opacity: Tween,
    present: bool,
}

impl PresenceIcon {
    fn new(present: bool) -> Self {
        // 200ms ease-in-out, after 100ms
        let tween = |v| Tween::new(v, 200., ease_in_out).delay(100.);
        PresenceIcon {
            x: tween(0.),
            opacity: tween(if present { 1. } else { 0. }),
            present,
        }
    }

    fn enter(&mut self, from_x: f32, now: Instant) {
        self.present = true;
        self.x.animate(from_x, 0., now);
        self.opacity.animate(0., 1., now);
    }

    fn exit(&mut self, to_x: f32, now: Instant) {
        self.present = false;
        self.x.set(to_x, now);
        self.opacity.set(0., now);
    }

    /// Mounted: present, or still playing its exit.
    fn mounted(&self, now: Instant) -> bool {
        self.present || self.opacity.running(now)
    }

    fn running(&self, now: Instant) -> bool {
        self.x.running(now) || self.opacity.running(now)
    }
}

pub struct HeaderState {
    pub(in crate::big_picture) search: InputState,
    open: bool,
    hovered: bool,
    can_auto_open: bool,
    dismissed_while_focused: bool,
    /// Open or hovered, when the icons last switched.
    left_shown: bool,
    left: PresenceIcon,
    right: PresenceIcon,
    /// The search field's 200ms ease-in-out transition: 0 shut, 1 open
    /// (width, opacity, the placeholder's opacity).
    input_t: Tween,
    /// The search's 200ms background transition: 0 none, 1 hovered, 2 open.
    bg_hover: Tween,
    bg_open: Tween,
    /// The trigger takes the focus back on the next frame (after
    /// `close_search_keeping_focus`).
    refocus_trigger: bool,
}

impl HeaderState {
    pub fn new(cx: &mut Context<BigPicture>) -> Self {
        let search = InputState::new(cx);
        search.info_mut().max_length = Some(MAX_SEARCH_LENGTH);
        let text = search.text.clone();
        cx.subscribe(
            &text,
            |root: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = state.read(cx).as_str().to_string();
                root.header_search_changed(value, cx);
            },
        )
        .detach();
        HeaderState {
            search,
            open: false,
            hovered: false,
            // the first focus never opens the search
            can_auto_open: false,
            dismissed_while_focused: false,
            left_shown: false,
            left: PresenceIcon::new(false),
            right: PresenceIcon::new(true),
            input_t: Tween::new(0., 200., css_ease_in_out),
            bg_hover: Tween::new(0., 200., css_ease_in_out),
            bg_open: Tween::new(0., 200., css_ease_in_out),
            refocus_trigger: false,
        }
    }
}

/// A header button's focus ring: 2px of `--secondary-border`, 2px out.
fn outline() -> gpui::Div {
    div()
        .absolute()
        .top(px(-4.))
        .left(px(-4.))
        .right(px(-4.))
        .bottom(px(-4.))
        .border(px(2.))
        .border_color(theme::secondary_border())
}

impl BigPicture {
    /// The search is open (the test dump).
    pub(in crate::big_picture) fn header_search_open(&self) -> bool {
        self.header.open
    }

    fn is_on_catalogue(&self) -> bool {
        ids::normalize_big_picture_pathname(self.pathname()) == "/catalogue"
    }

    /// The catalogue's `?title=`, else empty.
    fn catalogue_title(&self) -> String {
        super::super::router::search_param(self.search(), "title").unwrap_or_default()
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let header = &mut self.header;
        header.dismissed_while_focused = false;
        header.open = true;
        header.input_t.set(1., now);
        window.focus(&header.search.focus, cx);
        crate::big_picture::components::virtual_keyboard::request_open(
            header.search.focus.downgrade(),
            window,
        );
        cx.notify();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.header.open = false;
        self.header.input_t.set(0., now);
        if self.header.search.focus.is_focused(window) {
            window.focus(&self.root_focus, cx);
        }
        cx.notify();
    }

    /// Closes the search; it stays closed while its trigger keeps the focus.
    fn dismiss_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.header.dismissed_while_focused = true;
        self.close_search(window, cx);
    }

    /// `dismiss_search`, and the on-screen keyboard closes too when it types
    /// into the search.
    fn dismiss_search_and_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.header_is_keyboard_target() {
            self.keyboard_close(false, true, window, cx);
        }
        self.dismiss_search(window, cx);
    }

    /// The on-screen keyboard types into the search.
    fn header_is_keyboard_target(&self) -> bool {
        crate::big_picture::components::virtual_keyboard::is_target(&self.header.search.focus)
    }

    /// The on-screen keyboard closed without giving the field the focus
    /// back.
    pub(in crate::big_picture) fn header_dismiss_from_keyboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.header.dismissed_while_focused = true;
        self.close_search(window, cx);
    }

    pub(in crate::big_picture) fn header_refocus_search_trigger(&mut self) {
        self.clear_pending_route_focus();
        self.header.refocus_trigger = true;
    }

    /// Closes the search, keyboard included; its trigger takes the focus
    /// back on the next frame.
    pub(in crate::big_picture) fn close_search_keeping_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_search_and_keyboard(window, cx);
        self.clear_pending_route_focus();
        self.header.refocus_trigger = true;
        // an event handler: the next frame comes from the notify
        cx.notify();
    }

    /// The search text changed: on the catalogue it updates `?title=`,
    /// elsewhere a non-blank text opens the catalogue.
    pub(in crate::big_picture) fn header_search_changed(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) {
        let next: String = value.chars().take(MAX_SEARCH_LENGTH).collect();
        if next != value {
            self.header.search.set_value(&next, cx);
            return;
        }
        crate::services::analytics::searched("search", &next);
        if self.is_on_catalogue() {
            self.set_catalogue_title(&next, cx);
            return;
        }
        if !next.trim().is_empty() {
            let query = super::super::router::encode_search(&[("title", &next)]);
            self.navigate(&format!("/catalogue?{query}"), false, cx);
        }
    }

    /// Sets the catalogue's `?title=`, in place of the current entry.
    fn set_catalogue_title(&mut self, value: &str, cx: &mut Context<Self>) {
        let mut params = super::super::router::parse_search(self.search());
        params.retain(|(key, _)| key != "title");
        if !value.trim().is_empty() {
            params.push(("title".into(), value.to_string()));
        }
        let refs: Vec<(&str, &str)> = params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let query = super::super::router::encode_search(&refs);
        let path = if query.is_empty() {
            self.pathname().to_string()
        } else {
            format!("{}?{query}", self.pathname())
        };
        self.navigate(&path, true, cx);
    }

    /// The search was submitted: it closes, and outside the catalogue a
    /// non-blank text opens the catalogue.
    pub(in crate::big_picture) fn submit_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_on_catalogue() {
            self.dismiss_search(window, cx);
            return;
        }
        let value = self.header.search.value(cx);
        if value.trim().is_empty() {
            return;
        }
        let query = super::super::router::encode_search(&[("title", &value)]);
        self.dismiss_search(window, cx);
        self.navigate(&format!("/catalogue?{query}"), false, cx);
    }

    /// What follows the focus and the open state, once per frame.
    pub(in crate::big_picture) fn header_effects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.header.refocus_trigger {
            // the trigger takes the focus back
            if nav::input_mode() != hydra_bp_nav::input_mode::InputMode::Gamepad {
                self.header.refocus_trigger = false;
            } else if nav::active_layer_id().as_deref()
                != Some(hydra_bp_nav::virtual_keyboard::VIRTUAL_KEYBOARD_LAYER_ID)
            {
                nav::request_focus_when_available(HEADER_SEARCH_INPUT_ID, window);
                self.header.refocus_trigger = false;
            }
        }
        let current = nav::current_focus_id();
        let search_focused = current.as_deref() == Some(HEADER_SEARCH_INPUT_ID);
        let input_focused = self.header.search.focus.is_focused(window);
        let keyboard_target = self.header_is_keyboard_target();
        if !search_focused && !keyboard_target && !input_focused {
            if current.is_some() {
                self.header.can_auto_open = true;
            }
            let in_keyboard = current
                .as_deref()
                .is_some_and(|id| id.starts_with(VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX));
            if current.is_some() && !in_keyboard {
                self.header.dismissed_while_focused = false;
            }
            if self.header.open {
                self.close_search(window, cx);
            }
        } else if !keyboard_target
            && self.header.can_auto_open
            && !self.header.open
            && !self.header.dismissed_while_focused
        {
            self.open_search(window, cx);
        }
        // on the catalogue the field follows ?title=
        if self.is_on_catalogue() {
            let title = self.catalogue_title();
            if self.header.search.value(cx) != title {
                crate::services::analytics::filled(&title);
                self.header.search.set_value(&title, cx);
            }
        }
        // the left icon while open or hovered, else the right
        let show_left = self.header.open || self.header.hovered;
        if show_left != self.header.left_shown {
            let now = Instant::now();
            self.header.left_shown = show_left;
            if show_left {
                self.header.left.enter(24., now);
                self.header.right.exit(-24., now);
            } else {
                self.header.right.enter(-24., now);
                self.header.left.exit(24., now);
            }
        }
        // B closes the open search
        let mut actions = ScreenActions::default();
        if self.header.open {
            let this = cx.entity().downgrade();
            actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| {
                    let _ = this.update(cx, |root, cx| root.close_search_keeping_focus(window, cx));
                },
            )));
        }
        nav::screen_actions("header", actions);
    }

    pub(in crate::big_picture) fn render_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Instant::now();
        let this = cx.entity().downgrade();
        let pointer = nav::pointer_events();
        let open = self.header.open;
        let hovered = self.header.hovered && pointer;
        self.header
            .bg_hover
            .set(if hovered && !open { 1. } else { 0. }, now);
        self.header.bg_open.set(if open { 1. } else { 0. }, now);
        let header = &self.header;
        let animating = header.left.running(now)
            || header.right.running(now)
            || header.input_t.running(now)
            || header.bg_hover.running(now)
            || header.bg_open.running(now);
        if animating {
            window.request_animation_frame();
        }

        // the current page's title, through the exact-text translation as
        // every Big Picture literal ("Downloads" shows as "Download" in
        // English)
        let title: SharedString = crate::big_picture::components::exact(
            &nav::history_top_title().unwrap_or_else(|| "Home".into()),
        );
        let back_visible = nav::is_focus_visible(HEADER_BACK_BUTTON_ID);
        let trigger_visible = nav::is_focus_visible(HEADER_SEARCH_INPUT_ID);

        // the header region (a horizontal group) around both focus items, so
        // they are its nodes (a page's override up to the header region lands
        // on them; declared before the scope, they belonged to the content
        // region and that override fell through to the spatial move)
        Group::horizontal(ids::BIG_PICTURE_HEADER_REGION_ID).scope(|| {
            // the back button
            let go_back = {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.go(-1, cx));
                })
            };
            let back = FocusItem::new(HEADER_BACK_BUTTON_ID)
                .on_click(go_back)
                .wrap(
                    div()
                        .id(HEADER_BACK_BUTTON_ID)
                        .relative()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(px(theme::spacing(4.)))
                        .py(px(theme::spacing(4.)))
                        .px(px(theme::spacing(6.)))
                        .transitions(|t| t.opacity(super::super::components::ease_in_out_200()))
                        .when(pointer, |d| d.hover(|s| s.opacity(0.8)))
                        .child(icon("arrow-left-bold", 24., hex(crate::theme::BODY)))
                        .child(
                            div()
                                .text_color(theme::primary())
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .line_height(theme::normal_line_height(16.))
                                .whitespace_nowrap()
                                .child(title),
                        )
                        .when(back_visible, |d| d.child(outline())),
                );

            // the search icons
            let icon_opacity = if hovered && !open { 0.8 } else { 1. };
            let search_icon = |presence: &PresenceIcon, left: bool| {
                div()
                    .absolute()
                    .top(px(14.))
                    .h(px(28.))
                    .w(px(24.))
                    .map(|d| {
                        if left {
                            d.left(px(theme::spacing(6.)))
                        } else {
                            d.right(px(theme::spacing(6.)))
                        }
                    })
                    .opacity(presence.opacity.value(now) * icon_opacity)
                    .transform(gpui::ElementTransform::translate(
                        px(presence.x.value(now)),
                        px(0.),
                    ))
                    .child(icon("magnifying-glass", 24., hex(crate::theme::BODY)))
            };
            let mut icons = Vec::new();
            if header.left.mounted(now) {
                icons.push(search_icon(&header.left, true));
            }
            if header.right.mounted(now) {
                icons.push(search_icon(&header.right, false));
            }

            let open_handler = {
                let this = this.clone();
                Handler::new(move |window, cx| {
                    let _ = this.update(cx, |root, cx| root.open_search(window, cx));
                })
            };
            let mut trigger = FocusItem::new(HEADER_SEARCH_INPUT_ID)
                .primary(open_handler.clone())
                .navigation_overrides(FocusOverrides::new().with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(HEADER_BACK_BUTTON_ID),
                ));
            // the open search's trigger takes no clicks
            if !open {
                trigger = trigger.on_click(open_handler.clone());
            }
            let trigger =
                trigger.wrap(div().id("header-search-trigger").absolute().inset_0().when(
                    pointer && !open,
                    |d| {
                        let this = this.clone();
                        d.on_hover(move |hovered, _, cx| {
                            let hovered = *hovered;
                            let _ = this.update(cx, |root, cx| {
                                if root.header.hovered != hovered {
                                    root.header.hovered = hovered;
                                    cx.notify();
                                }
                            });
                        })
                    },
                ));

            let input_t = header.input_t.value(now);
            let input_visible = open || input_t > 0.0;
            let input = {
                let this = this.clone();
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    // width: 0 -> 100% (the 96px of padding stay)
                    .w(relative(input_t))
                    .when(input_visible, |d| {
                        d.min_w(px(96.)).pr(px(theme::spacing(6.))).pl(px(72.))
                    })
                    // the input's opacity (0 to 1) is folded into its colors: an
                    // element at opacity 0 isn't painted, and the field must
                    // take the keyboard on the frame the search opens. The
                    // placeholder fades in on its own as well (t * t).
                    .child(
                        text_input("header-search-text")
                            // the field's text is drawn grayscale
                            .grayscale_text()
                            .accepts_input(open)
                            .state(header.search.text.downgrade())
                            .placeholder("Looking for anything in particular?")
                            .placeholder_color(white(0.5 * input_t * input_t))
                            .selection_color(hsla(rgba8(0x3e, 0x62, 0xc0, input_t)))
                            .caret_color(hsla(crate::big_picture::theme::white(input_t)))
                            .caret_w(px(1.))
                            .flex_1()
                            .min_w_0()
                            .text_size(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(theme::normal_line_height(16.))
                            .text_color(crate::big_picture::theme::white(input_t))
                            .whitespace_nowrap(),
                    )
                    .on_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "enter" {
                            let _ = this.update(cx, |root, cx| root.submit_search(window, cx));
                            cx.stop_propagation();
                        } else if key == "escape" {
                            // Escape closes the open search
                            let _ = this.update(cx, |root, cx| {
                                if root.header.open {
                                    root.close_search_keeping_focus(window, cx);
                                }
                            });
                            cx.stop_propagation();
                        }
                    })
            };

            let bg = crate::theme::mix(
                rgba8(14, 14, 14, 0.0),
                rgba8(14, 14, 14, 0.8),
                header.bg_hover.value(now),
            );
            let bg = crate::theme::mix(bg, theme::surface(), header.bg_open.value(now));
            let open_t = header.bg_open.value(now);
            let form = div()
                .id("header-search")
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .h(px(56.))
                .bg(bg)
                .when(open_t > 0., |d| {
                    d.shadow(vec![
                        gpui::BoxShadow::new(
                            px(0.),
                            px(8.),
                            crate::big_picture::theme::black(0.6 * open_t),
                        )
                        .blur_radius(px(24. / 2.)),
                    ])
                })
                .on_mouse_down_out({
                    let this = this.clone();
                    move |event, window, cx| {
                        let position = event.position;
                        let _ = this.update(cx, |root, cx| {
                            // a press on the keyboard typing into the search
                            if root.header_is_keyboard_target()
                                && root.keyboard_dock_bounds(window).contains(&position)
                            {
                                return;
                            }
                            if root.header.open {
                                root.dismiss_search_and_keyboard(window, cx);
                            }
                        });
                    }
                })
                .children(icons);
            let form = if open {
                form.child(trigger).child(input)
            } else {
                form.child(input).child(trigger)
            }
            .when(trigger_visible, |d| d.child(outline()));

            let gradient = |from: gpui::Rgba, to: gpui::Rgba| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(theme::HEADER_HEIGHT))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(from, 0.),
                        linear_color_stop(to, 1.),
                    ))
            };

            // Text antialiasing: the header's text is LCD on Settings only;
            // elsewhere the header overlaps a composited page (a hero, a
            // scroller under it) and is a layer of its own, grayscale.
            let header_layer = ids::normalize_big_picture_pathname(self.pathname()) != "/settings";
            // the header
            div()
                .when(header_layer, |d| d.compositing_layer())
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .min_h(px(theme::HEADER_HEIGHT))
                // the top shade
                .child(gradient(rgba8(14, 14, 14, 0.5), rgba8(14, 14, 14, 0.0)))
                .child(
                    // the row: the back button and the search
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .px(px(theme::spacing(16.)))
                        .child(nav::elements::region_probe(
                            ids::BIG_PICTURE_HEADER_REGION_ID,
                        ))
                        .child(back)
                        .child(form),
                )
                // a second shade: the background at 33%
                .child(gradient(rgba8(8, 8, 8, 0.33), rgba8(8, 8, 8, 0.0)))
                .into_any_element()
        })
    }
}
