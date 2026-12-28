//! The Big Picture settings tab: Startup (launch in Big Picture, open it on
//! the library), Controller (what it does while Big Picture is closed),
//! Audio (navigation sounds), Input (the virtual keyboard) and Diagnostics
//! (the overlay and its position). Local preferences only.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::big_picture::{OnControllerConnect, preference_keys};
use serde_json::{Map, Value};

use super::section::{settings_section, text};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::nav::{self, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

/// The checkboxes' focus ids.
pub const LAUNCH_IN_BIG_PICTURE: &str = "launch-in-big-picture";
const LAUNCH_TO_LIBRARY_PAGE: &str = "launch-to-library-page";
const GUIDE_BUTTON: &str = "big-picture-guide-button";
const ON_CONNECT_SELECT_ID: &str = "big-picture-on-controller-connect-select";
const ENABLE_SOUNDS: &str = "enable-big-picture-sounds";
const ENABLE_VIRTUAL_KEYBOARD: &str = "enable-virtual-keyboard";
const ENABLE_DIAGNOSTICS: &str = "enable-diagnostics";
const POSITION_SELECT_ID: &str = "big-picture-diagnostics-position-select";

fn set(key: &'static str, value: Value, cx: &mut gpui::App) {
    let mut patch = Map::new();
    patch.insert(key.into(), value);
    // the shell's preferences service, then a redraw
    crate::services::prefs::update(patch, cx);
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

fn checkbox(
    id: &'static str,
    label: &str,
    checked: bool,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    key: &'static str,
) -> AnyElement {
    checkbox_box(id, label, checked, up, down, key).render()
}

fn checkbox_box(
    id: &'static str,
    label: &str,
    checked: bool,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    key: &'static str,
) -> Checkbox {
    Checkbox::new(id, checked)
        .label(crate::app::tr(&format!("big_picture.{label}")))
        .block(true)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, up)
                .with(FocusDirection::Down, down),
        )
        .on_change(move |checked, _, cx| set(key, Value::Bool(checked), cx))
}

fn group(region: &'static str, items: Vec<AnyElement>) -> AnyElement {
    Group::vertical(region).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(region))
            .children(items)
            .into_any_element()
    })
}

/// The Big Picture tab.
pub fn render(width: f32, window: &mut Window) -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);
    let launch_in = flag("launchInBigPicture", false);
    let to_library = prefs
        .get("bigPictureLaunchToLibraryPage")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| flag("launchToLibraryPage", false));
    let sounds = flag("bigPictureSoundsEnabled", true);
    let keyboard = flag("bigPictureVirtualKeyboardEnabled", true);
    let diagnostics = flag("bigPictureDiagnosticsEnabled", false);
    let position = prefs
        .get("bigPictureDiagnosticsPosition")
        .and_then(Value::as_str)
        .unwrap_or("bottom-center")
        .to_string();
    let header = FocusOverrideTarget::Region {
        region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: None,
        prefer_remembered_focus: None,
    };

    let startup = group(
        "big-picture-startup-section-region",
        vec![
            checkbox(
                LAUNCH_IN_BIG_PICTURE,
                "settings_launch_in_big_picture",
                launch_in,
                header,
                item(LAUNCH_TO_LIBRARY_PAGE),
                "launchInBigPicture",
            ),
            checkbox(
                LAUNCH_TO_LIBRARY_PAGE,
                "settings_launch_big_picture_in_library_page",
                to_library,
                item(LAUNCH_IN_BIG_PICTURE),
                item(GUIDE_BUTTON),
                "bigPictureLaunchToLibraryPage",
            ),
        ],
    );
    let controllers = crate::controllers::settings();
    let choices = OnControllerConnect::ALL
        .iter()
        .map(|choice| {
            DropdownOption::new(
                choice.as_str(),
                crate::app::tr(&format!(
                    "big_picture.settings_on_controller_connect_{}",
                    choice.as_str()
                )),
            )
        })
        .collect();
    let controller = group(
        "big-picture-controller-section-region",
        vec![
            checkbox_box(
                GUIDE_BUTTON,
                "settings_guide_button",
                controllers.guide,
                item(LAUNCH_TO_LIBRARY_PAGE),
                item(ON_CONNECT_SELECT_ID),
                preference_keys::GUIDE_BUTTON,
            )
            .secondary_text(crate::app::tr(&format!(
                "big_picture.settings_guide_button_hint_{}",
                crate::controllers::guide_hint()
            )))
            .render(),
            DropdownSelect::new(
                ON_CONNECT_SELECT_ID,
                controllers.on_connect.as_str(),
                choices,
                |value, _, cx| {
                    set(
                        preference_keys::ON_CONTROLLER_CONNECT,
                        Value::String(value.to_string()),
                        cx,
                    )
                },
            )
            .label(crate::app::tr("big_picture.settings_on_controller_connect"))
            .width(width)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(GUIDE_BUTTON))
                    .with(FocusDirection::Down, item(ENABLE_SOUNDS)),
            )
            .render(window),
        ],
    );
    let audio = group(
        "big-picture-audio-section-region",
        vec![checkbox(
            ENABLE_SOUNDS,
            "settings_enable_big_picture_sounds",
            sounds,
            item(ON_CONNECT_SELECT_ID),
            item(ENABLE_VIRTUAL_KEYBOARD),
            "bigPictureSoundsEnabled",
        )],
    );
    let input = group(
        "big-picture-section-region",
        vec![checkbox(
            ENABLE_VIRTUAL_KEYBOARD,
            "settings_enable_virtual_keyboard",
            keyboard,
            item(ENABLE_SOUNDS),
            item(ENABLE_DIAGNOSTICS),
            "bigPictureVirtualKeyboardEnabled",
        )],
    );
    let mut diagnostics_items = vec![checkbox(
        ENABLE_DIAGNOSTICS,
        "settings_enable_diagnostics",
        diagnostics,
        item(ENABLE_VIRTUAL_KEYBOARD),
        if diagnostics {
            item(POSITION_SELECT_ID)
        } else {
            FocusOverrideTarget::Block
        },
        "bigPictureDiagnosticsEnabled",
    )];
    // the position select is always there, disabled while diagnostics are
    // off (`bigPictureDiagnosticsEnabled`), with its label
    {
        let options: Vec<DropdownOption> = [
            "top-left",
            "top-center",
            "top-right",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ]
        .iter()
        .map(|p| {
            DropdownOption::new(
                *p,
                crate::app::tr(&format!(
                    "big_picture.settings_diagnostics_position_{}",
                    p.replace('-', "_")
                )),
            )
        })
        .collect();
        diagnostics_items.push(
            DropdownSelect::new(POSITION_SELECT_ID, position, options, |value, _, cx| {
                set(
                    "bigPictureDiagnosticsPosition",
                    Value::String(value.to_string()),
                    cx,
                )
            })
            .label(crate::app::tr("big_picture.settings_diagnostics_position"))
            .disabled(!diagnostics)
            .width(width)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(ENABLE_DIAGNOSTICS))
                    .with(FocusDirection::Down, FocusOverrideTarget::Block),
            )
            .render(window),
        );
    }
    let diagnostics_group = group("big-picture-diagnostics-section-region", diagnostics_items);

    let section = |title: &str, description: &str, content: AnyElement| {
        settings_section(
            &crate::app::tr(&format!("big_picture.{title}")),
            text(&crate::app::tr(&format!("big_picture.{description}"))),
            Some(content),
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(section(
            "settings_startup_section_title",
            "settings_startup_section_description",
            startup,
        ))
        .child(section(
            "settings_controller_section_title",
            "settings_controller_section_description",
            controller,
        ))
        .child(section(
            "settings_audio_section_title",
            "settings_audio_section_description",
            audio,
        ))
        .child(section(
            "settings_input_section_title",
            "settings_input_section_description",
            input,
        ))
        .child(section(
            "settings_diagnostics_section_title",
            "settings_diagnostics_section_description",
            diagnostics_group,
        ))
        .into_any_element()
}
