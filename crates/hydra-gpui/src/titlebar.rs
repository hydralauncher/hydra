//! The 40px title bar: the Hydra mark and the navigation arrows over the
//! sidebar, the library search, and the Windows caption buttons (hit-tested
//! by Windows itself, so snap layouts work).
//! No wordmark or version badge: the mark is the plain white logo, or the
//! moving cloud one (cloud_mark.rs) for Hydra Cloud subscribers.
//! On Linux the window has client-side decorations: the bar moves the window
//! (double-click maximizes) and the buttons call GPUI's window actions.
//! On macOS the traffic lights are the window controls: main.rs centers them
//! on the bar, the bar keeps their gutter clear and drops the mark, and the
//! sidebar's column runs up to the window's top edge.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity,
    Window, WindowControlArea, div, millis, prelude::*, px, svg,
};

thread_local! {
    /// Where the bar was pressed, until the pointer travels or lets go.
    static DRAG_PRESS: std::cell::Cell<Option<gpui::Point<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// The bar's drag area: Windows hit-tests it natively (snap layouts). Other
/// platforms start the move only after the pointer travels 4px, like GTK
/// header bars: the window manager owns the pointer once a move starts and
/// would swallow a double-click's second press (which maximizes).
/// The Friends and Messages windows' bars use it on macOS too.
pub(crate) fn drag_area(bar: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    if cfg!(windows) {
        bar.window_control_area(WindowControlArea::Drag)
    } else {
        bar.on_mouse_down(gpui::MouseButton::Left, |event, window, _| {
            if event.click_count >= 2 {
                DRAG_PRESS.with(|p| p.set(None));
                // macOS: System Settings' "Double-click a window's title bar
                // to" (zoom, minimize, fill or nothing)
                if cfg!(target_os = "macos") {
                    window.titlebar_double_click();
                } else {
                    window.zoom_window();
                }
            } else {
                DRAG_PRESS.with(|p| p.set(Some(event.position)));
            }
        })
        .on_mouse_move(|event, window, _| {
            let Some(press) = DRAG_PRESS.with(|p| p.get()) else {
                return;
            };
            if event.pressed_button != Some(gpui::MouseButton::Left) {
                DRAG_PRESS.with(|p| p.set(None));
                return;
            }
            let (dx, dy) = (
                f32::from(event.position.x - press.x).abs(),
                f32::from(event.position.y - press.y).abs(),
            );
            if dx > 4.0 || dy > 4.0 {
                DRAG_PRESS.with(|p| p.set(None));
                window.start_window_move();
            }
        })
        .on_mouse_up(gpui::MouseButton::Left, |_, _, _| {
            DRAG_PRESS.with(|p| p.set(None));
        })
    }
}
use gpui_elements::editable_text::{EditableTextState, StringStorage, TextChanged, text_input};

use crate::assets::icon;
use crate::cloud_mark::{self, CloudMark};
use crate::controllers;
use crate::custom_theme::{apply, slot};
use crate::data::Shared;
use crate::library::LibraryPage;
use crate::nav::NavEvent;
use crate::shell::TITLE_BAR_HEIGHT;
use crate::theme::{self, ease, ease_out, hex, white};
use crate::update_indicator::{self, UpdateIndicator};

/// macOS: the traffic lights' column (main.rs puts them 14px in, 20px apart),
/// kept clear of the bar's own controls. Full screen hides the lights.
const TRAFFIC_LIGHT_GUTTER: f32 = 80.0;

const NAV_ARROW_SIZE: f32 = 28.0;
/// Between the back and forward arrows.
const NAV_ARROW_GAP: f32 = 2.0;
/// The brand area's right inset (the arrows' right edge, like the profile row's).
const BRAND_RIGHT_INSET: f32 = 17.0;
/// Kept clear between the update indicator and the arrows.
const UPDATE_ARROWS_CLEARANCE: f32 = 8.0;

const BIG_PICTURE_GAP: f32 = 4.0;

const BIG_PICTURE_PADDING_X: f32 = 8.0;

const BIG_PICTURE_PADDING_Y: f32 = 4.0;

pub struct TitleBar {
    shared: Rc<Shared>,
    page: WeakEntity<LibraryPage>,
    search: Entity<EditableTextState>,
    search_focus: FocusHandle,
    debounce: Option<Task<()>>,
    /// Hydra Cloud subscribers' mark; None draws the white one.
    cloud_mark: Option<Entity<CloudMark>>,
    /// The update indicator right of the mark, and the room it has.
    update: Entity<UpdateIndicator>,
    update_room: Rc<Cell<f32>>,
    sidebar_width: f32,
    can_back: bool,
    can_forward: bool,
    /// The field's focus as last rendered (the dropdown opens and closes with it).
    was_focused: bool,
    on_library: bool,
    /// The page's path, sent with feedback.
    route: String,
    /// Only signed-in users can send feedback.
    signed_in: bool,
    /// Maximized, full screen and viewport size as last seen by the bounds
    /// observer.
    window_shape: Option<(bool, bool, gpui::Size<gpui::Pixels>)>,
    _subs: Vec<Subscription>,
}

impl gpui::EventEmitter<NavEvent> for TitleBar {}

impl TitleBar {
    pub fn new(
        shared: Rc<Shared>,
        page: WeakEntity<LibraryPage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
        let search_focus = search.read(cx).focus_handle(cx);
        // a tab stop
        crate::components::focus::register_field(search.entity_id(), search_focus.clone());
        let mut subs =
            vec![
                cx.subscribe(&search, |this: &mut Self, state, _: &TextChanged, cx| {
                    // The library search applies after 180ms (library_page.rs);
                    // elsewhere the search runs on Enter.
                    if this.on_library {
                        let text: String = state.read(cx).as_str().chars().take(255).collect();
                        let page = this.page.clone();
                        this.debounce = Some(cx.spawn(async move |_, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(180))
                                .await;
                            let _ = page.update(cx, |page, cx| page.set_query(text, cx));
                        }));
                    }
                    crate::search::on_edited(cx);
                    cx.notify();
                }),
            ];
        subs.push(cx.on_focus(&search_focus, window, |_, _, cx| cx.notify()));
        // the Big Picture button is lit under the controller's offer
        if let Some(offer) = controllers::offer::entity(cx) {
            subs.push(cx.observe(&offer, |_, _, cx| cx.notify()));
        }
        subs.push(cx.on_blur(&search_focus, window, |_, _, cx| cx.notify()));
        crate::search::set_field(search.downgrade(), cx);
        let session = crate::app::session(cx);
        subs.push(cx.observe(&session, |this: &mut Self, session, cx| {
            let signed_in = session.read(cx).signed_in;
            if this.signed_in != signed_in {
                this.signed_in = signed_in;
                cx.notify();
            }
        }));
        let signed_in = session.read(cx).signed_in;
        // Only a size or maximize change redraws the bar. Moves fire this
        // too, and a redraw per move made dragging the window lag.
        subs.push(cx.observe_window_bounds(window, |this, window, cx| {
            let shape = window_shape(window);
            if this.window_shape != Some(shape) {
                this.window_shape = Some(shape);
                cx.notify();
            }
        }));
        // macOS draws no mark (the traffic lights take that corner)
        let cloud_mark = (!cfg!(target_os = "macos")
            && crate::data::cached_user(&shared.db).is_some_and(|u| u.has_subscription))
        .then(|| cx.new(|cx| CloudMark::new(window, cx)));
        let sidebar_width = crate::data::SidebarFilters::stored(&shared.db).width;
        let update_room = Rc::new(Cell::new(0.0));
        let update = {
            let room = update_room.clone();
            cx.new(|cx| UpdateIndicator::new(room, cx))
        };
        TitleBar {
            shared,
            page,
            search,
            search_focus,
            debounce: None,
            cloud_mark,
            update,
            update_room,
            sidebar_width,
            can_back: false,
            can_forward: false,
            was_focused: false,
            on_library: true,
            route: "/".to_string(),
            signed_in,
            window_shape: Some(window_shape(window)),
            _subs: subs,
        }
    }

    pub fn set_nav(
        &mut self,
        can_back: bool,
        can_forward: bool,
        on_library: bool,
        route: String,
        cx: &mut Context<Self>,
    ) {
        self.can_back = can_back;
        self.can_forward = can_forward;
        self.on_library = on_library;
        self.route = route;
        cx.notify();
    }

    /// .title-bar__brand is as wide as the sidebar.
    fn sidebar_width(&self) -> f32 {
        crate::custom_theme::apply::themed_width(
            crate::custom_theme::slot::SIDEBAR,
            self.sidebar_width,
        )
    }

    /// The sidebar's width, as its drag moves.
    pub fn set_sidebar_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.sidebar_width != width {
            self.sidebar_width = width;
            cx.notify();
        }
    }
}

fn window_shape(window: &Window) -> (bool, bool, gpui::Size<gpui::Pixels>) {
    (
        window.is_maximized(),
        window.is_fullscreen(),
        window.viewport_size(),
    )
}

/// .navigation-arrows__button: hover white .1, opacity 0.3 while disabled (100ms),
/// its `title` ("Back" / "Forward")
fn nav_arrow(id: &'static str, name: &'static str, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let title = crate::app::tr(if id == "back" {
        "header.back"
    } else {
        "header.forward"
    });
    let el = div()
        .id(id)
        .occlude()
        .w(px(NAV_ARROW_SIZE))
        .h(px(NAV_ARROW_SIZE))
        .rounded(px(4.))
        .bg(white(0.0))
        // button.navigation-arrows__button
        .relative()
        .map(|d| apply::surface(d, slot::TITLE_BAR_ARROW, 4.))
        .transitions(|t| {
            crate::custom_theme::apply::eased(
                t.bg(millis(100).with_easing(ease)),
                slot::TITLE_BAR_ARROW,
            )
        })
        .when(enabled, |d| {
            d.hover(|s| apply::hover(s.bg(white(0.1)), slot::TITLE_BAR_ARROW))
                .cursor_pointer()
        })
        // a disabled <button> isn't focusable
        .map(|d| {
            if enabled {
                crate::components::focus::keyboard_button(d)
            } else {
                d
            }
        })
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icon(name))
                .size(px(14.))
                .text_color(theme::with_alpha(
                    hex(theme::MUTED),
                    if enabled { 1.0 } else { 0.3 },
                )),
        );
    crate::components::title_tip::title(el, title)
}

/// The feedback button left of Big Picture: an icon in the Big Picture
/// button's look (0.6 opacity, full with white .1 under the pointer).
fn feedback_button(route: String) -> impl IntoElement {
    div()
        .id("title-bar-feedback")
        .occlude()
        .map(crate::components::focus::keyboard_button)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .mr(px(4.))
        .rounded(px(4.))
        .opacity(0.6)
        .cursor_pointer()
        .transitions(|t| {
            t.opacity(millis(100).with_easing(ease))
                .bg(millis(100).with_easing(ease))
        })
        .hover(|s| s.opacity(1.).bg(white(0.1)))
        .child(
            svg()
                .path(icon("bug"))
                .size(px(14.))
                .text_color(hex(theme::MUTED)),
        )
        .on_click(move |_, window, cx| {
            let skipped = crate::services::rendering::skipped_legacy_gpu();
            let gpu = window.gpu_specs().map(|gpu| {
                // on the CPU because the GPU is on AMD's legacy driver: the
                // report names the GPU, not WARP
                if let Some(skipped) = skipped {
                    format!("{skipped} (software rendering, AMD legacy driver)")
                } else if gpu.driver_name.is_empty() {
                    gpu.device_name
                } else {
                    format!(
                        "{} ({} {})",
                        gpu.device_name, gpu.driver_name, gpu.driver_info
                    )
                    .trim_end()
                    .to_string()
                }
            });
            crate::components::feedback_modal::open(route.clone(), gpu, cx);
        })
}

/// The caption buttons: 10px line glyphs in #DADBE1, hover 10% of it
/// (close: #E81123 with a white glyph), pressed 20%.
pub(crate) fn caption_button(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    close: bool,
) -> impl IntoElement {
    let hover = if close {
        hex(0xe81123)
    } else {
        theme::rgba8(0xda, 0xdb, 0xe1, 0.1)
    };
    let pressed = if close {
        hex(0xe81123)
    } else {
        theme::rgba8(0xda, 0xdb, 0xe1, 0.2)
    };
    div()
        .id(id)
        .group(id)
        .occlude()
        .map(|d| {
            if cfg!(windows) {
                // Windows presses it: no click listener hears of it
                d.window_control_area(area)
                    .on_mouse_up(gpui::MouseButton::Left, move |_, _, _| {
                        crate::services::analytics::pressed(match area {
                            WindowControlArea::Min => "window_minimize",
                            WindowControlArea::Max => "window_maximize",
                            _ => "window_close",
                        });
                    })
            } else {
                d.on_click(move |_, window, cx| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    // the close button goes through main_window::on_close
                    _ => {
                        if crate::services::main_window::on_close(window, cx) {
                            window.remove_window();
                        }
                    }
                })
            }
        })
        .w(px(46.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::rgba8(0xda, 0xdb, 0xe1, 0.0))
        .transitions(|t| t.bg(millis(150).with_easing(ease_out)))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(10.))
                .text_color(hex(0xdadbe1))
                .when(close, |s| {
                    s.group_hover(id, |s| s.text_color(hex(0xffffff)))
                }),
        )
}

/// Frameless Linux: Hydra's own window controls (.title-bar__window-control):
/// 46px, a 16px icon in muted that brightens under the pointer over a
/// white .08 (close: the error red, white icon), 0.2s ease.
pub(crate) fn linux_control(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    close: bool,
) -> impl IntoElement {
    div()
        .id(id)
        .group(id)
        .occlude()
        // .title-bar__window-control: a tab stop with `outline: none`
        .map(crate::components::focus::keyboard_button_plain)
        .on_click(move |_, window, cx| match area {
            WindowControlArea::Min => window.minimize_window(),
            WindowControlArea::Max => window.zoom_window(),
            _ => {
                if crate::services::main_window::on_close(window, cx) {
                    window.remove_window();
                }
            }
        })
        .w(px(46.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(white(0.0))
        .transitions(|t| t.bg(millis(200).with_easing(theme::ease)))
        .hover(move |s| {
            s.bg(if close {
                hex(theme::ERROR).into()
            } else {
                white(0.08)
            })
        })
        .child(
            svg()
                .path(icon(glyph))
                .size(px(16.))
                .text_color(hex(theme::MUTED))
                .group_hover(id, move |s| {
                    s.text_color(hex(if close { 0xffffff } else { 0xdadbe1 }))
                })
                .transitions(|t| t.text_color(millis(200).with_easing(theme::ease))),
        )
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.search_focus.is_focused(window);
        // focus / blur: the search dropdown opens, or closes after 200ms
        if focused != self.was_focused {
            self.was_focused = focused;
            cx.defer(move |cx| {
                if focused {
                    crate::search::on_focus(cx);
                } else {
                    crate::search::on_blur(cx);
                }
            });
        }
        let has_text = !self.search.read(cx).as_str().is_empty();
        let maximized = window.is_maximized();
        let search = self.search.clone();
        // the system's frame (Linux, useNativeWindowDecorations) has the
        // title and the buttons, except on Hyprland, which draws no title
        let native = crate::services::prefs::native_decorations();
        let mac = cfg!(target_os = "macos");
        let sidebar_width = self.sidebar_width();

        let nav = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(NAV_ARROW_GAP))
            .child(
                nav_arrow("back", "arrow-left", self.can_back)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Back))),
            )
            .child(
                nav_arrow("forward", "arrow-right", self.can_forward)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Forward))),
            );

        // As wide as the sidebar: the mark's left edge on the sidebar's icon
        // column (16px padding + 8px inside a row), the arrows' right edge
        // inset 17px like the profile row's. macOS: the traffic lights'
        // gutter instead of the mark.
        let left = if !mac {
            24.
        } else if window.is_fullscreen() {
            0.
        } else {
            TRAFFIC_LIGHT_GUTTER
        };
        // the update indicator gets what the mark and the arrows leave, less
        // 8px so it never touches the arrows
        let mark = !mac && (!native || crate::services::prefs::hyprland());
        // `h4 { font-size: 0 }`: the theme hides the title, so the mark
        // leaves its width to the update indicator
        let title_hidden = apply::font_size(slot::TITLE_BAR_TITLE) == Some(0.0);
        let mark_w = if mark && !title_hidden {
            cloud_mark::MARK_W
        } else {
            0.0
        };
        let arrows_w = NAV_ARROW_SIZE * 2.0 + NAV_ARROW_GAP;
        self.update_room.set(
            sidebar_width
                - left
                - BRAND_RIGHT_INSET
                - mark_w
                - update_indicator::MARGIN
                - UPDATE_ARROWS_CLEARANCE
                - arrows_w,
        );
        let brand = div()
            .w(px(sidebar_width))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(left))
            .pr(px(BRAND_RIGHT_INSET))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    // .title-bar__brand { overflow: hidden }: a theme's long
                    // title text stops before the arrows
                    .overflow_hidden()
                    // .title-bar__brand h4: a theme's title, the mark here (a
                    // theme hiding or recoloring the title does it to the
                    // mark); a theme's .title-bar::before / h4::before text,
                    // the mark, then the ::after texts (`content: "ALL BLACK"`)
                    .when(mark, |row| {
                        use hydra_theme::PseudoElement::{After, Before};
                        let before = apply::generated(slot::TITLE_BAR_TITLE, Before);
                        let after = apply::generated(slot::TITLE_BAR_TITLE, After);
                        // a theme that decorates the h4 (its own logo in a
                        // ::before) styles a "Hydra" title text, not the
                        // mark: the text, so the logo isn't doubled
                        let as_text =
                            self.cloud_mark.is_none() && (before.is_some() || after.is_some());
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .children(before)
                                .when(as_text, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_size(px(theme::BODY_SIZE))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(white(1.0))
                                            .map(|d| apply::text(d, slot::TITLE_BAR_TITLE))
                                            .when(title_hidden, |d| d.hidden())
                                            .child("Hydra"),
                                    )
                                })
                                .when(!as_text, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .map(|d| apply::text(d, slot::TITLE_BAR_TITLE))
                                            // `h4 { font-size: 0 }`: the theme
                                            // replaces the title (its ::before
                                            // and ::after draw instead)
                                            .when(title_hidden, |d| d.hidden())
                                            .child(match &self.cloud_mark {
                                                Some(mark) => mark.clone().into_any_element(),
                                                None => svg()
                                                    .path(icon("hydra-logo"))
                                                    .flex_none()
                                                    .w(px(cloud_mark::MARK_W))
                                                    .h(px(cloud_mark::MARK_H))
                                                    .text_color(
                                                        apply::text_color(slot::TITLE_BAR_TITLE)
                                                            .unwrap_or(white(1.0)),
                                                    )
                                                    .into_any_element(),
                                            }),
                                    )
                                })
                                .children(after),
                        )
                    })
                    .child(self.update.clone()),
            )
            .child(nav);

        let border = if focused {
            hex(0xdadbe1)
        } else {
            theme::border()
        };
        let field = div()
            .id("search-field")
            .occlude()
            .w_full()
            .max_w(px(440.))
            .h(px(28.))
            .rounded(px(6.))
            .border_1()
            .border_color(border)
            .bg(hex(theme::BACKGROUND))
            .map(|d| {
                if focused {
                    // .title-bar-search--focused
                    apply::focused(
                        apply::base(d, slot::TITLE_BAR_SEARCH),
                        slot::TITLE_BAR_SEARCH,
                    )
                } else {
                    apply::surface(d, slot::TITLE_BAR_SEARCH, 6.)
                }
            })
            .transitions(|t| {
                crate::custom_theme::apply::eased(
                    t.border_color(millis(200).with_easing(ease)),
                    slot::TITLE_BAR_SEARCH,
                )
            })
            .when(!focused, |d| {
                d.hover(|s| apply::hover(s.border_color(white(0.2)), slot::TITLE_BAR_SEARCH))
            })
            .flex()
            .items_center()
            .px(px(10.))
            // after the native padding: the theme's padding, height and width
            // (`max-width` too) win
            .map(|d| {
                apply::boxed(
                    d,
                    slot::TITLE_BAR_SEARCH,
                    apply::BoxProps {
                        padding: true,
                        gap: true,
                        width: true,
                        height: true,
                        margin: false,
                    },
                )
            })
            .gap(px(8.))
            .on_click({
                let focus = self.search_focus.clone();
                move |_, window, cx| focus.focus(window, cx)
            })
            .track_focus(&self.search_focus.clone().tab_stop(true))
            // the dropdown hangs under the field; Up / Down / Escape / Enter
            .child(
                gpui::canvas(
                    |bounds, _, cx| {
                        if let Some(search) = crate::search::entity(cx) {
                            search.update(cx, |s, _| s.anchor = Some(bounds));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .key_context("TitleSearch")
            .on_action(|_: &crate::search::SearchUp, _, cx| crate::search::on_up(cx))
            .on_action(|_: &crate::search::SearchDown, _, cx| crate::search::on_down(cx))
            .on_action(|_: &crate::search::SearchEscape, window, cx| {
                crate::search::on_escape(window, cx)
            })
            .on_action(
                |_: &gpui_elements::editable_text::actions::Enter, window, cx| {
                    crate::search::on_enter(window, cx)
                },
            )
            .child(
                svg()
                    .path(icon("search"))
                    .size(px(14.))
                    .flex_none()
                    .text_color(hex(theme::SUBTLE)),
            )
            .child(
                text_input("title-bar-search")
                    .state(search.downgrade())
                    // the text takes the press: the field's own click never comes
                    .capture_any_mouse_down(move |ev, _, _| {
                        if !focused && ev.button == gpui::MouseButton::Left {
                            crate::services::analytics::pressed("search_open");
                        }
                    })
                    .placeholder(if self.on_library {
                        self.shared.tr("header.search_library")
                    } else {
                        self.shared.tr("header.search")
                    })
                    // input.title-bar-search__input::placeholder / ::selection
                    .placeholder_color(apply::placeholder(
                        slot::TITLE_BAR_SEARCH_INPUT,
                        hex(theme::SUBTLE),
                    ))
                    .selection_color(
                        apply::selection(slot::TITLE_BAR_SEARCH_INPUT)
                            .unwrap_or(theme::hsla(hex(0x3e62c0))),
                    )
                    .caret_color(theme::hsla(hex(0xdadbe1)))
                    .caret_w(px(1.))
                    .flex_1()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(
                        apply::text_color(slot::TITLE_BAR_SEARCH_INPUT).unwrap_or(hex(0xdadbe1)),
                    )
                    .map(|input| crate::components::input_viewport::input_viewport(input, &search)),
            )
            .when(has_text, |d| {
                d.child(
                    div()
                        .id("search-clear")
                        // a <button> (its mousedown keeps the field focused)
                        .map(crate::components::focus::keyboard_button)
                        .map(crate::components::focus::keep_focus)
                        .cursor_pointer()
                        .group("search-clear")
                        .flex_none()
                        .child(
                            svg()
                                .path(icon("x-small"))
                                .size(px(12.))
                                .text_color(hex(theme::SUBTLE))
                                .group_hover("search-clear", |s| s.text_color(hex(theme::MUTED))),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.search.update(cx, |s, cx| s.emplace("", cx));
                            this.search_focus.focus(window, cx);
                        })),
                )
            });

        div()
            .id("title-bar")
            .relative()
            .w_full()
            .h(px(TITLE_BAR_HEIGHT))
            .flex()
            .flex_row()
            .items_center()
            .bg(hex(theme::DARK_BACKGROUND))
            .map(|d| apply::surface(d, slot::TITLE_BAR, 0.))
            .map(drag_area)
            // header.title-bar::before / ::after: the bar's first and last
            // flex items, around the brand, the search and the buttons
            .children(
                (!native && !mac)
                    .then(|| apply::generated(slot::TITLE_BAR, hydra_theme::PseudoElement::Before))
                    .flatten(),
            )
            .child(brand)
            .child(
                div()
                    .flex_1()
                    .min_w(px(64.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(16.))
                    .child(field),
            )
            .when(self.signed_in, |bar| {
                let route = self.route.clone();
                bar.child(feedback_button(route))
            })
            // .title-bar__big-picture: opens Big Picture
            .child(
                div()
                    .id("title-bar-big-picture")
                    .occlude()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(BIG_PICTURE_GAP))
                    .px(px(BIG_PICTURE_PADDING_X))
                    .py(px(BIG_PICTURE_PADDING_Y))
                    .rounded(px(4.))
                    .text_color(hex(theme::MUTED))
                    .text_size(px(theme::SMALL_SIZE))
                    .whitespace_nowrap()
                    .opacity(if controllers::offer::is_open(cx) {
                        1.
                    } else {
                        0.6
                    })
                    // button.title-bar__big-picture
                    .relative()
                    .map(|d| {
                        apply::text(
                            apply::surface(d, slot::TITLE_BAR_BIG_PICTURE, 4.),
                            slot::TITLE_BAR_BIG_PICTURE,
                        )
                    })
                    .cursor_pointer()
                    .transitions(|t| {
                        crate::custom_theme::apply::eased(
                            {
                                t.opacity(millis(100).with_easing(ease))
                                    .bg(millis(100).with_easing(ease))
                            },
                            slot::TITLE_BAR_BIG_PICTURE,
                        )
                    })
                    .hover(|s| {
                        apply::hover(s.opacity(1.).bg(white(0.1)), slot::TITLE_BAR_BIG_PICTURE)
                    })
                    .child(
                        svg()
                            .path(icon("video"))
                            .size(px(14.))
                            .flex_none()
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(self.shared.tr("sidebar.big_picture"))
                    // where the controller's offer opens from
                    .child(
                        gpui::canvas(|b, _, _| controllers::offer::set_anchor(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_click(|_, _, cx| crate::big_picture::open(cx)),
            )
            .children(
                (!native && !mac)
                    .then(|| apply::generated(slot::TITLE_BAR, hydra_theme::PseudoElement::After))
                    .flatten(),
            )
            // the system's buttons are elsewhere (the frame's, the traffic lights)
            .when(native || mac, |bar| bar.pr(px(12.)))
            .when(!native && cfg!(target_os = "linux"), |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_none()
                        .h_full()
                        .pl(px(8.))
                        .child(linux_control(
                            "minimize",
                            "dash",
                            WindowControlArea::Min,
                            false,
                        ))
                        .child(linux_control(
                            "maximize",
                            if maximized {
                                "screen-normal"
                            } else {
                                "screen-full"
                            },
                            WindowControlArea::Max,
                            false,
                        ))
                        .child(linux_control(
                            "close",
                            "x-small",
                            WindowControlArea::Close,
                            true,
                        )),
                )
            })
            .when(!native && cfg!(windows), |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_none()
                        .h_full()
                        .child(caption_button(
                            "minimize",
                            "caption-minimize",
                            WindowControlArea::Min,
                            false,
                        ))
                        .child(caption_button(
                            "maximize",
                            if maximized {
                                "caption-restore"
                            } else {
                                "caption-maximize"
                            },
                            WindowControlArea::Max,
                            false,
                        ))
                        .child(caption_button(
                            "close",
                            "caption-close",
                            WindowControlArea::Close,
                            true,
                        )),
                )
            })
            // border-bottom: 1px solid $border-color. macOS: under the content
            // column only, and the sidebar's border-right runs up through the
            // bar, so the sidebar reaches the window's top edge.
            .when(!apply::has_border(slot::TITLE_BAR), |bar| {
                bar.child(
                    div()
                        .absolute()
                        .left(px(if mac { sidebar_width } else { 0. }))
                        .right_0()
                        .bottom_0()
                        .h(px(1.))
                        .bg(theme::border()),
                )
            })
            .when(mac, |bar| {
                bar.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(sidebar_width - 1.))
                        .w(px(1.))
                        .h_full()
                        .bg(theme::border()),
                )
            })
            .map(|bar| apply::over(bar, slot::TITLE_BAR, 0.))
    }
}
