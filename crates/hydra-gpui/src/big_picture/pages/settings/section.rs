//! A titled block (title, description, content) the settings sections are
//! made of.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px, relative,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::{Map, Value};

use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::copy_size;
use crate::big_picture::nav::{self, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

/// A settings section: the title, the description, then the content.
pub fn settings_section(
    title: &str,
    description: AnyElement,
    content: Option<AnyElement>,
) -> AnyElement {
    let title_size = copy_size::label(16.);
    let note_size = copy_size::note(14.);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(theme::SPACING_UNIT))
                .w_full()
                .min_w_0()
                .child(
                    // .settings-section__title: 16px bold, line-height 1
                    div()
                        .text_color(theme::text())
                        .opacity(0.8)
                        .text_size(px(title_size))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(title_size))
                        .child(crate::big_picture::components::exact(title)),
                )
                .child(
                    // .settings-section__description: 14px, line-height 1.4,
                    // max-width 72ch
                    div()
                        .w_full()
                        // 1ch: Space Grotesk's "0", 641 / 1000 em
                        .max_w(px(72. * 0.641 * note_size))
                        .text_color(theme::text())
                        .opacity(0.5)
                        .text_size(px(note_size))
                        .line_height(relative(1.4))
                        .child(description),
                ),
        )
        .when_some(content, |d, content| {
            d.child(div().w_full().min_w_0().child(content))
        })
        .into_any_element()
}

/// A plain-text description.
pub fn text(description: &str) -> AnyElement {
    div()
        .child(crate::big_picture::components::exact(description))
        .into_any_element()
}

/// One checkbox of a settings list: its focus id, label, state, and the
/// preference it writes.
pub struct CheckItem {
    pub id: &'static str,
    pub label: SharedString,
    pub checked: bool,
    pub disabled: bool,
    pub key: &'static str,
    /// Runs after the preference is written.
    pub after: Option<fn(&mut App)>,
}

/// Writes one preference through `services::prefs` (the local preferences
/// of this data folder; nothing reaches the account), then redraws.
pub fn update_preference(key: &str, value: Value, cx: &mut App) {
    let mut patch = Map::new();
    patch.insert(key.into(), value);
    crate::services::prefs::update(patch, cx);
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Up from a tab's first item: the header region.
pub fn header_return() -> FocusOverrideTarget {
    FocusOverrideTarget::Region {
        region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: None,
        prefer_remembered_focus: None,
    }
}

/// A vertical focus group of block checkboxes 8px apart (the settings
/// lists): the enabled ones step to each other with Up / Down, the first
/// goes `up`, the last `down`.
pub fn checkbox_list(
    region: &'static str,
    items: Vec<CheckItem>,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
) -> AnyElement {
    checkbox_list_with(region, items, up, down, |_| None)
}

/// [`checkbox_list`] with more content after the boxes, inside the same
/// group (built inside the group's scope).
pub fn checkbox_list_with(
    region: &'static str,
    items: Vec<CheckItem>,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    extra: impl FnOnce(()) -> Option<AnyElement>,
) -> AnyElement {
    let focusable: Vec<&'static str> = items
        .iter()
        .filter(|item| !item.disabled)
        .map(|item| item.id)
        .collect();
    Group::vertical(region).scope(|| {
        let boxes: Vec<AnyElement> = items
            .into_iter()
            .map(|item| {
                let mut overrides = FocusOverrides::new();
                if let Some(pos) = focusable.iter().position(|id| *id == item.id) {
                    overrides.set(
                        FocusDirection::Up,
                        Some(match pos {
                            0 => up.clone(),
                            _ => FocusOverrideTarget::item(focusable[pos - 1]),
                        }),
                    );
                    overrides.set(
                        FocusDirection::Down,
                        Some(match focusable.get(pos + 1) {
                            Some(next) => FocusOverrideTarget::item(*next),
                            None => down.clone(),
                        }),
                    );
                }
                let key = item.key;
                let after = item.after;
                Checkbox::new(item.id, item.checked)
                    .label(item.label)
                    .block(true)
                    .disabled(item.disabled)
                    .navigation_overrides(overrides)
                    .on_change(move |checked, _, cx| {
                        update_preference(key, Value::Bool(checked), cx);
                        if let Some(after) = after {
                            after(cx);
                        }
                    })
                    .render()
            })
            .collect();
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(region))
            .children(boxes)
            .children(extra(()))
            .into_any_element()
    })
}

/// Picks a folder for the preference `key`, starting in `current`.
pub fn pick_preference_folder(
    key: &'static str,
    title: SharedString,
    current: String,
    cx: &mut App,
) {
    use crate::big_picture::modals::file_explorer::{self, FileExplorerOptions};
    file_explorer::pick(
        FileExplorerOptions {
            title,
            initial_path: Some(current),
            select_directory: true,
            on_select: std::rc::Rc::new(move |path, cx| {
                file_explorer::close(&path, cx);
                update_preference(key, Value::String(path), cx);
            }),
            ..Default::default()
        },
        cx,
    );
}

/// Whether a button that opens a folder on the desktop shows: a controller
/// can't use the desktop's window. `beside` gets the focus the button
/// leaves behind when the player goes from the mouse to the controller.
pub fn shows_open_folder(id: &str, beside: &str, window: &mut Window) -> bool {
    let shown = nav::pointer_events();
    if !shown && nav::is_focused(id) {
        nav::request_focus_when_available(beside, window);
    }
    shown
}
