//! The name of a collection, in large letters under its covers: a new one's,
//! or another one for a collection that is there.

use std::time::Instant;

use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_elements::editable_text::text_input;
use hydra_bp_data::collections::{MAX_NAME_LENGTH, free_number, name_taken};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

use super::super::stage::{DEAL_STAGGER_MS, DROP, Flight, Pose, quint};
use super::super::{LibraryPage, fade, page_handler};
use super::draw::Picture;
use super::layout::{Area, cover};
use super::screens::light_text;
use super::{Screen, actions::name_hints};
use crate::big_picture::components::input::InputState;
use crate::big_picture::components::modal::{ModalMotion, layer_portal};
use crate::big_picture::components::tv_dialog::{Rows, Sizes, TvButton};
use crate::big_picture::components::{exact, outline_around_border, virtual_keyboard};
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;
use crate::theme::{hsla, rgba8, white};

const LAYER: &str = "library-collection-name";
const FIELD: &str = "library-collection-name-field";
const CANCEL: &str = "library-collection-name-cancel";
const SAVE: &str = "library-collection-name-save";

/// The covers over the name: at least this many, empty ones too.
const COVERS: usize = 3;
const MOST_COVERS: usize = 5;
const COVER_SPACING: f32 = 0.62;
const COVER_TURN: f32 = 8.;
const COVER_DROP: f32 = 0.07;
/// They are dealt from this far below, this small.
const DEAL_RISE: f32 = 60.;
const DEAL_SCALE: f32 = 0.6;
/// The room they take, in cover widths, and the space under it.
const COVERS_ROOM: (f32, f32) = (6., 1.6);
const COVERS_GAP: f32 = 14.;

/// How large the name and a cover over it are.
struct NameSizes {
    name: f32,
    cover: f32,
}

const NAME_TV: NameSizes = NameSizes {
    name: 64.,
    cover: 150.,
};
const NAME_HANDHELD: NameSizes = NameSizes {
    name: 38.,
    cover: 74.,
};
/// The field's share of the window, its padding (sides, top, bottom), and
/// its line without the focus.
const FIELD_WIDTH: f32 = 0.46;
const FIELD_PADDING: (f32, f32, f32) = (24., 2., 8.);
const FIELD_LINE: f32 = 1.3;
const REST_LINE: f32 = 0.4;
/// (width, distance, radius)
const FIELD_OUTLINE: (f32, f32, f32) = (3., 4., 4.);
const CARET_WIDTH: f32 = 2.;
/// The help under the field: larger than small text by this.
const HELP_GROWTH: f32 = 2.;
const HELP_LINE: f32 = 1.4;
const HELP_GAP: f32 = 16.;
/// How much of the page the dialog covers.
const BACKDROP: f32 = 0.9;

fn name_sizes(tv: bool) -> NameSizes {
    if tv { NAME_TV } else { NAME_HANDHELD }
}

fn error_text() -> gpui::Rgba {
    rgba8(255, 141, 153, 1.)
}

fn selection() -> gpui::Rgba {
    rgba8(0x3e, 0x62, 0xc0, 1.)
}
/// As fast as the keyboard comes and goes.
const LIFT_MS: f32 = 300.;

#[derive(Default)]
struct Dialog {
    /// The collection that gets another name.
    id: Option<String>,
    /// The game that goes into the new collection.
    game: Option<String>,
    /// What an empty name becomes.
    fallback: String,
    error: Option<&'static str>,
    opened: Option<Instant>,
}

pub(in super::super) struct NameScreen {
    input: InputState,
    motion: ModalMotion,
    /// How far (0..=1) the keyboard has pushed it up.
    lift: Tween,
    dialog: Dialog,
}

impl NameScreen {
    pub fn new(cx: &mut App) -> Self {
        NameScreen {
            input: InputState::new_in(cx),
            motion: ModalMotion::new(),
            lift: Tween::new(1., LIFT_MS, quint),
            dialog: Dialog::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.motion.visible()
    }

    pub fn close(&mut self) {
        self.motion.set_visible(false, Instant::now());
    }

    /// Closes it with the keyboard.
    pub fn close_now(&mut self, window: &mut Window) {
        virtual_keyboard::request_close(&self.input.focus, false, window);
        self.close();
    }

    pub fn refuse(&mut self, error: &'static str) {
        self.dialog.error = Some(error);
    }
}

fn numbered(n: usize) -> String {
    crate::app::tr_with(
        "big_picture.library_unnamed_collection",
        &[("number", n.to_string().into())],
    )
    .to_string()
}

impl LibraryPage {
    /// Asks for the name of a new collection (`game` goes into it), or for
    /// another name of `id`.
    pub(super) fn open_name(
        &mut self,
        id: Option<String>,
        game: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let names = self.collections.sorted();
        let current = id.as_ref().and_then(|id| self.collection_name(id));
        let fallback = if id.is_some() {
            String::new()
        } else {
            numbered(free_number(&names, numbered))
        };
        let screen = &mut self.shelf.name;
        screen.input.set_value(&current.unwrap_or_default(), cx);
        screen.dialog = Dialog {
            id,
            game,
            fallback,
            error: None,
            opened: Some(Instant::now()),
        };
        // the keyboard opens with it
        screen.lift.jump(1.);
        screen.motion = ModalMotion::new();
        screen.motion.set_visible(true, Instant::now());
        screen.input.focus.focus(window, cx);
        virtual_keyboard::request_open(screen.input.focus.downgrade(), window);
    }

    fn cancel_name(&mut self, window: &mut Window) {
        self.shelf.name.close_now(window);
        if let Some(open) = &self.shelf.open {
            let focus = open.focus.clone();
            self.shelf.focus_card(&focus, window);
        }
    }

    fn submit_name(&mut self, window: &mut Window, cx: &mut App) {
        let screen = &self.shelf.name;
        let typed = screen.input.value(cx).trim().to_string();
        let id = screen.dialog.id.clone();
        let game = screen.dialog.game.clone();
        let name = if typed.is_empty() {
            screen.dialog.fallback.clone()
        } else {
            typed
        };
        if name.is_empty() {
            return self.shelf.name.refuse("Collection name is required");
        }
        if name_taken(&self.collections.sorted(), &name, id.as_deref()) {
            return self.shelf.name.refuse("Collection name already in use");
        }
        if let Some(id) = &id
            && self.collection_name(id).as_deref() == Some(name.as_str())
        {
            return self.cancel_name(window);
        }
        self.save_name(id, game, name, cx);
    }

    pub(super) fn render_name_screen(&mut self, area: &Area, window: &mut Window) {
        let now = Instant::now();
        let motion = &self.shelf.name.motion;
        if !motion.mounted(now) {
            return;
        }
        if motion.running(now) {
            window.request_animation_frame();
        }
        let (opacity, visible) = (motion.opacity(now), motion.visible());
        let sizes = Sizes::of(window);
        let typing = virtual_keyboard::is_target(&self.shelf.name.input.focus);
        // the keyboard, which opened with the screen, gives the focus back to
        // the card under it
        if visible && !typing && nav::current_focus_id().is_none() {
            nav::set_focus(FIELD, window);
        }
        // above the keyboard, while it is open
        let lift = &mut self.shelf.name.lift;
        lift.set(if typing { 1. } else { 0. }, now);
        if lift.running(now) {
            window.request_animation_frame();
        }
        let room = area.h - virtual_keyboard::open_height(window) * lift.value(now);
        let covers = self.name_covers(area, now, window);
        let submit = page_handler(&self.this, |page, window, cx| page.submit_name(window, cx));
        let cancel = page_handler(&self.this, |page, window, _| page.cancel_name(window));
        if visible {
            let mut actions = ScreenActions::default();
            actions.press.b = Some(ScreenActionDefinition::Handler(cancel.clone()));
            nav::screen_actions(format!("{LAYER}-back"), actions);
        }
        let busy = self.shelf.busy;
        let screen = &self.shelf.name;
        let renames = screen.dialog.id.is_some();
        let on_field = nav::is_focused(FIELD);
        let help: SharedString = match screen.dialog.error {
            Some(error) => exact(error),
            None if renames => exact("Choose a new name for this collection."),
            None => crate::app::tr_with(
                "big_picture.library_empty_name",
                &[("name", screen.dialog.fallback.clone().into())],
            ),
        };
        let error = screen.dialog.error.is_some();
        let placeholder = if renames {
            exact("Enter collection name")
        } else {
            screen.dialog.fallback.clone().into()
        };
        let element = nav::elements::without_region(|| {
            Layer::new(LAYER)
                .generated()
                .root_region(LAYER)
                .initial_focus(FIELD)
                .restore_focus_on_unmount(false)
                .scope(|| {
                    Group::vertical(LAYER).scope(|| {
                        let rows = Rows::new([vec![FIELD], vec![CANCEL, SAVE]]);
                        let field = name_field(
                            &screen.input,
                            placeholder,
                            name_sizes(area.tv).name,
                            error,
                            submit.clone(),
                            &rows,
                            window,
                        );
                        let buttons = div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(sizes.gap))
                            .child(
                                div()
                                    .text_color(white(1.))
                                    .child(name_hints(typing, on_field, &sizes)),
                            )
                            .child(
                                TvButton::new(CANCEL, exact("Cancel"))
                                    .disabled(busy)
                                    .on_click(cancel)
                                    .render(&sizes, &rows, window),
                            )
                            .child(
                                TvButton::new(
                                    SAVE,
                                    exact(if renames {
                                        "Rename collection"
                                    } else {
                                        "Create"
                                    }),
                                )
                                .loading(busy)
                                .on_click(submit)
                                .render(&sizes, &rows, window),
                            );
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h(px(room))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(nav::elements::region_probe(LAYER))
                            .child(covers)
                            .child(field)
                            .child(
                                div()
                                    .my(px(HELP_GAP))
                                    .text_size(px(sizes.small + HELP_GROWTH))
                                    .line_height(px((sizes.small + HELP_GROWTH) * HELP_LINE))
                                    .text_color(if error { error_text() } else { light_text() })
                                    .child(help),
                            )
                            .child(buttons)
                    })
                })
        });
        layer_portal(
            div()
                .id(LAYER)
                .occlude()
                .absolute()
                .inset_0()
                .bg(fade(theme::background(), BACKDROP))
                .opacity(opacity)
                .grayscale_text()
                .child(element)
                .into_any_element(),
        );
    }

    /// The covers of the collection, dealt one after the other.
    fn name_covers(&mut self, area: &Area, now: Instant, window: &mut Window) -> Div {
        let width = name_sizes(area.tv).cover;
        let dialog = &self.shelf.name.dialog;
        let opened = dialog.opened.unwrap_or(now);
        let (id, game) = (dialog.id.clone(), dialog.game.clone());
        let mut rows = match (id, game) {
            (Some(id), _) => self.pile(&Screen::Browse, &id).covers.clone(),
            (_, Some(game)) => self.data.row(&game).cloned().into_iter().collect(),
            _ => Vec::new(),
        };
        rows.truncate(MOST_COVERS);
        let count = rows.len().max(COVERS);
        // the only cover goes in the middle
        let first = if rows.len() == 1 { count / 2 } else { 0 };
        let mut order: Vec<usize> = (0..count).collect();
        // the empty ones behind
        order.sort_by_key(|index| *index >= first && *index < first + rows.len());
        let (w, h) = (width * COVERS_ROOM.0, width * COVERS_ROOM.1);
        let geom = self.cover_geom(window);
        let mut covers = Vec::new();
        for index in order {
            let q = index as f32 - (count as f32 - 1.) / 2.;
            let pose = cover(
                w / 2. + q * width * COVER_SPACING,
                h / 2. + q.abs() * width * COVER_DROP,
                width,
            )
            .turn(q * COVER_TURN);
            let start = Pose::new(pose.x, pose.y + DEAL_RISE, pose.w, pose.h)
                .scaled(DEAL_SCALE)
                .opacity(0.);
            let flight = Flight::new(
                start,
                pose,
                DROP.delay(index as f32 * DEAL_STAGGER_MS),
                opened,
            );
            if flight.running(now) {
                window.request_animation_frame();
            }
            let picture = match index.checked_sub(first).and_then(|i| rows.get(i)) {
                Some(row) => Picture::cover(row.clone()),
                None => Picture::Frame(None),
            };
            covers.push(self.draw_picture("", &picture, &flight.value(now), geom, now, window));
        }
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .mb(px(COVERS_GAP))
            .children(covers)
    }
}

/// The name in large letters over a line.
#[allow(clippy::too_many_arguments)]
fn name_field(
    input: &InputState,
    placeholder: SharedString,
    size: f32,
    error: bool,
    submit: Handler,
    rows: &Rows,
    window: &Window,
) -> gpui::Stateful<Div> {
    {
        let mut info = input.info_mut();
        info.focus_item = Some(FIELD.into());
        info.submit = Some(submit);
        info.max_length = Some(MAX_NAME_LENGTH);
    }
    let focus = input.focus.clone();
    let open = Handler::new(move |window, cx| {
        focus.focus(window, cx);
        virtual_keyboard::request_open(focus.downgrade(), window);
    });
    let typing = input.focus.is_focused(window);
    let line = if error {
        theme::error()
    } else if typing {
        white(1.)
    } else {
        white(REST_LINE)
    };
    let focused = nav::is_focus_visible(FIELD) && !typing;
    FocusItem::new(FIELD)
        .label("name")
        .navigation_overrides(rows.overrides(FIELD))
        .primary(open.clone())
        .on_click(open)
        .wrap(
            div()
                .id(FIELD)
                .relative()
                .w(gpui::relative(FIELD_WIDTH))
                .px(px(FIELD_PADDING.0))
                .pt(px(FIELD_PADDING.1))
                .pb(px(FIELD_PADDING.2))
                .border_b_3()
                .border_color(line)
                .child(
                    text_input("library-collection-name-text")
                        .state(input.text.downgrade())
                        .placeholder(placeholder)
                        .placeholder_color(theme::text_secondary())
                        .selection_color(hsla(selection()))
                        .caret_color(hsla(white(1.)))
                        .caret_w(px(CARET_WIDTH))
                        .w_full()
                        .text_center()
                        .text_size(px(size))
                        .line_height(px((size * FIELD_LINE).round()))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(white(1.))
                        .whitespace_nowrap(),
                )
                .when(focused, |d| {
                    d.child(outline_around_border(
                        FIELD_OUTLINE.0,
                        FIELD_OUTLINE.1,
                        FIELD_OUTLINE.2,
                        0.,
                        white(1.),
                    ))
                }),
        )
}
