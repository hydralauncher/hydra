//! The Screenshots settings tab: enable, the keyboard shortcut (recorded
//! from the next key press), the controller combo (slots, add, remove,
//! reset), sound, toast, the default visibility, hiding community
//! screenshots and the screenshots folder. Local preferences only.
//!
//! The recorder is the main window's `HotkeyRecorder`: other keys on
//! keydown, PrintScreen on keyup (Windows only sends its release), with the
//! 500 ms modifier grace.

use std::cell::RefCell;

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px, relative,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::screenshots::preferences as sp;
use serde_json::{Value, json};

use super::section::{header_return, settings_section, text, update_preference};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::{icon, toast};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

pub const ENABLED: &str = "screenshot-settings-enabled";
const HOTKEY: &str = "screenshot-settings-hotkey";
const HOTKEY_RESET: &str = "screenshot-settings-hotkey-reset";
const GAMEPAD_ENABLED: &str = "screenshot-settings-gamepad-enabled";
const GAMEPAD_ADD: &str = "screenshot-settings-gamepad-add";
const GAMEPAD_RESET: &str = "screenshot-settings-gamepad-reset";
const CAPTURE_SOUND: &str = "screenshot-settings-capture-sound";
const TOAST: &str = "screenshot-settings-toast";
const DEFAULT_VISIBILITY: &str = "screenshot-settings-default-visibility";
const HIDE_COMMUNITY: &str = "screenshot-settings-hide-community";
const FOLDER: &str = "screenshot-settings-folder";
const FOLDER_RESET: &str = "screenshot-settings-folder-reset";
const FOLDER_OPEN: &str = "screenshot-settings-folder-open";
const SECTION_REGION_ID: &str = "screenshot-settings-section";

thread_local! {
    /// The recorder's state and the combo draft, kept while Settings is
    /// mounted.
    static STATE: RefCell<State> = RefCell::new(State::default());
}

#[derive(Default)]
struct State {
    recording: bool,
    draft: Option<Vec<String>>,
    /// The main window's recorder logic.
    recorder: crate::pages::settings::screenshots::HotkeyRecorder,
}

/// A key the recorder took (keydown, or PrintScreen's keyup): the binding,
/// or Escape / an unsupported key.
fn record(key: &str, modifiers: gpui::Modifiers, pressed: bool, cx: &mut gpui::App) {
    use crate::pages::settings::screenshots::Recorded;
    let held = [
        modifiers.control,
        modifiers.alt,
        modifiers.shift,
        modifiers.platform,
    ];
    let outcome = STATE.with(|s| s.borrow().recorder.key(key, held, pressed));
    match outcome {
        Recorded::Ignore => {}
        Recorded::Cancel => set_recording(false, cx),
        Recorded::Unsupported => {
            set_recording(false, cx);
            toast::show_error(
                t("screenshots_hotkey_error_unsupported").to_string(),
                settings_toast(),
                cx,
            );
        }
        Recorded::Binding { hotkey, meta } => {
            set_recording(false, cx);
            match sp::validate_hotkey(&hotkey, meta) {
                Ok(()) => save_hotkey(&hotkey, cx),
                Err(error) => {
                    let key = match error {
                        sp::HotkeyError::Reserved => "screenshots_hotkey_error_reserved",
                        sp::HotkeyError::ModifierRequired => "screenshots_hotkey_error_typing",
                        sp::HotkeyError::UnsupportedKey => "screenshots_hotkey_error_unsupported",
                    };
                    toast::show_error(t(key).to_string(), settings_toast(), cx);
                }
            }
        }
    }
}

fn slot_id(index: usize) -> String {
    format!("screenshot-settings-gamepad-slot:{index}")
}

fn remove_id(index: usize) -> String {
    format!("screenshot-settings-gamepad-remove:{index}")
}

fn t(key: &str) -> SharedString {
    crate::app::tr(&format!("big_picture.{key}"))
}

fn settings_toast() -> ToastOptions<Handler> {
    ToastOptions {
        fallback_visual: Some(FallbackVisual::Settings),
        ..Default::default()
    }
}

fn redraw(cx: &mut gpui::App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Starts or stops recording: the recorder takes every key while it
/// records.
fn set_recording(recording: bool, cx: &mut gpui::App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.recording = recording;
        // the held modifiers forgotten
        s.recorder.forget();
    });
    if recording {
        // every key down is the recorder's, before anything else; a
        // repeat is ignored
        nav::input::set_key_interceptor(Some(std::rc::Rc::new(|event, _, cx| {
            if !event.is_held {
                record(&event.keystroke.key, event.keystroke.modifiers, true, cx);
            }
            true
        })));
        // window keyup (PrintScreen) and the modifiers' presses / releases
        nav::input::set_key_up_interceptor(Some(std::rc::Rc::new(|event, _, cx| match event {
            nav::input::KeyUpOrModifiers::Up(event) => {
                record(&event.keystroke.key, event.keystroke.modifiers, false, cx)
            }
            nav::input::KeyUpOrModifiers::Modifiers(event) => {
                let m = event.modifiers;
                STATE.with(|s| {
                    s.borrow_mut()
                        .recorder
                        .modifiers_changed([m.control, m.alt, m.shift, m.platform])
                });
            }
        })));
    } else {
        nav::input::set_key_interceptor(None);
        nav::input::set_key_up_interceptor(None);
    }
    redraw(cx);
}

fn save_hotkey(binding: &sp::Hotkey, cx: &mut gpui::App) {
    update_preference(
        "screenshotHotkey",
        json!({
            "key": binding.key,
            "ctrl": binding.ctrl,
            "alt": binding.alt,
            "shift": binding.shift,
        }),
        cx,
    );
}

/// Takes the draft; saves it when it is a valid combo without repeats.
fn commit_combo(next: Vec<String>, cx: &mut gpui::App) {
    let unique = next.iter().collect::<std::collections::HashSet<_>>().len() == next.len();
    let savable = unique && sp::validate_gamepad_combo(&next).is_ok();
    STATE.with(|s| s.borrow_mut().draft = Some(next.clone()));
    if savable {
        update_preference("screenshotGamepadCombo", json!(next), cx);
    } else {
        redraw(cx);
    }
}

/// The screen leaves Settings: stop recording.
pub fn unmount() {
    STATE.with(|s| *s.borrow_mut() = State::default());
    nav::input::set_key_interceptor(None);
    nav::input::set_key_up_interceptor(None);
}

/// The focus overrides between the rows.
fn row_navigation(rows: &[Vec<String>]) -> std::collections::HashMap<String, FocusOverrides> {
    let mut map = std::collections::HashMap::new();
    for (r, row) in rows.iter().enumerate() {
        let previous = r.checked_sub(1).and_then(|p| rows.get(p));
        let next = rows.get(r + 1);
        for (c, id) in row.iter().enumerate() {
            let pick = |other: &Vec<String>| other[c.min(other.len() - 1)].clone();
            let mut o = FocusOverrides::new()
                .with(
                    FocusDirection::Up,
                    previous
                        .map(|p| FocusOverrideTarget::item(pick(p)))
                        .unwrap_or_else(header_return),
                )
                .with(
                    FocusDirection::Down,
                    next.map(|n| FocusOverrideTarget::item(pick(n)))
                        .unwrap_or(FocusOverrideTarget::Block),
                )
                .with(
                    FocusDirection::Right,
                    row.get(c + 1)
                        .map(|r| FocusOverrideTarget::item(r.clone()))
                        .unwrap_or(FocusOverrideTarget::Block),
                );
            if c > 0 {
                o = o.with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(row[c - 1].clone()),
                );
            }
            map.insert(id.clone(), o);
        }
    }
    map
}

/// The Screenshots settings section.
pub fn render(width: f32, window: &mut Window) -> AnyElement {
    let prefs_value = crate::app::preferences();
    let prefs = prefs_value.as_object().cloned().unwrap_or_default();
    let p = sp::resolve(&prefs);
    let has_custom_folder = prefs
        .get("screenshotsFolderPath")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    let folder_path = crate::pages::settings::screenshots::folder(&prefs)
        .to_string_lossy()
        .into_owned();
    let (recording, draft) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        // the draft follows the saved combo unless it is the same buttons
        let saved = p.gamepad_combo.clone();
        let draft = match &s.draft {
            Some(d) if sp::same_gamepad_combo(d, &saved) || !savable_combo(d) => d.clone(),
            _ => saved,
        };
        s.draft = Some(draft.clone());
        (s.recording, draft)
    });
    // B stops the recording
    let mut actions = ScreenActions::default();
    if recording {
        actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
            set_recording(false, cx)
        })));
    }
    nav::screen_actions("settings-screenshots-recorder", actions);
    let settings_disabled = !p.enabled;
    let combo_disabled = settings_disabled || !p.gamepad_enabled;
    let default_hotkey = p.hotkey == sp::Hotkey::default_binding();
    let defaults: Vec<String> = sp::DEFAULT_GAMEPAD_COMBO
        .iter()
        .map(|s| s.to_string())
        .collect();
    let is_default_combo = sp::same_gamepad_combo(&draft, &defaults);
    let unused = sp::GAMEPAD_BUTTONS
        .iter()
        .find(|b| !draft.iter().any(|d| d == *b))
        .map(|b| b.to_string());
    let can_add = draft.len() < sp::GAMEPAD_COMBO_MAX_BUTTONS && unused.is_some();
    let has_duplicates =
        draft.iter().collect::<std::collections::HashSet<_>>().len() != draft.len();

    // the rows
    let mut combo_row: Vec<String> = Vec::new();
    for index in 0..draft.len() {
        combo_row.push(slot_id(index));
        if index >= sp::GAMEPAD_COMBO_MIN_BUTTONS {
            combo_row.push(remove_id(index));
        }
    }
    let mut combo_actions: Vec<String> = Vec::new();
    if can_add {
        combo_actions.push(GAMEPAD_ADD.into());
    }
    if !is_default_combo {
        combo_actions.push(GAMEPAD_RESET.into());
    }
    let mut hotkey_row = vec![HOTKEY.to_string()];
    if !default_hotkey {
        hotkey_row.push(HOTKEY_RESET.into());
    }
    let mut folder_row = vec![FOLDER.to_string()];
    if has_custom_folder {
        folder_row.push(FOLDER_RESET.into());
    }
    folder_row.push(FOLDER_OPEN.into());
    let inactive = |id: &str| {
        (settings_disabled && [HOTKEY, HOTKEY_RESET, DEFAULT_VISIBILITY].contains(&id))
            || (settings_disabled && [GAMEPAD_ENABLED, CAPTURE_SOUND, TOAST].contains(&id))
            || (combo_disabled
                && (combo_row.iter().any(|c| c == id) || combo_actions.iter().any(|c| c == id)))
    };
    let rows: Vec<Vec<String>> = vec![
        vec![ENABLED.to_string()],
        hotkey_row,
        vec![GAMEPAD_ENABLED.to_string()],
        combo_row.clone(),
        combo_actions.clone(),
        vec![CAPTURE_SOUND.to_string()],
        vec![TOAST.to_string()],
        vec![DEFAULT_VISIBILITY.to_string()],
        vec![HIDE_COMMUNITY.to_string()],
        folder_row,
    ]
    .into_iter()
    .map(|row| {
        row.into_iter()
            .filter(|id| !inactive(id))
            .collect::<Vec<_>>()
    })
    .filter(|row| !row.is_empty())
    .collect();
    let navigation = row_navigation(&rows);
    let overrides = |id: &str| navigation.get(id).cloned().unwrap_or_default();

    let checkbox =
        |id: &'static str, label: &str, checked: bool, disabled: bool, key: &'static str| {
            Checkbox::new(id, checked)
                .label(t(label))
                .block(true)
                .disabled(disabled)
                .navigation_overrides(overrides(id))
                .on_change(move |checked, _, cx| update_preference(key, Value::Bool(checked), cx))
                .render()
        };
    // the label and the hint
    let label = |key: &str| {
        div()
            .text_size(px(crate::big_picture::components::copy_size::label(16.)))
            .font_weight(FontWeight::SEMIBOLD)
            .child(t(key))
    };
    let hint = |text: SharedString| {
        div()
            .text_color(theme::text_secondary())
            .text_size(px(crate::big_picture::components::copy_size::note(13.)))
            .line_height(relative(1.4))
            .child(text)
    };
    let row = |children: Vec<AnyElement>| {
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .py(px(theme::spacing(2.)))
            .children(children)
            .into_any_element()
    };
    let controls = |children: Vec<AnyElement>| {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .children(children)
            .into_any_element()
    };
    let field_border = |focused: bool| {
        if focused {
            theme::white(0.6)
        } else {
            theme::secondary_border()
        }
    };
    let pointer = nav::pointer_events();

    let content = Group::vertical(SECTION_REGION_ID).scope(|| {
        // the shortcut
        let keycap_focus = nav::is_focus_visible(HOTKEY);
        let keycap = div()
            .id(HOTKEY)
            .relative()
            .flex()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .min_w(px(180.))
            .h(px(crate::big_picture::components::copy_size::field(40.)))
            .px(px(theme::spacing(4.)))
            .border_1()
            .border_color(if recording {
                theme::primary()
            } else {
                field_border(keycap_focus)
            })
            .rounded(px(theme::SPACING_UNIT))
            .bg(theme::background())
            .text_color(if recording {
                theme::primary()
            } else {
                theme::text()
            })
            .text_size(px(crate::big_picture::components::copy_size::label(14.)))
            .font_weight(FontWeight::SEMIBOLD)
            .when(settings_disabled, |d| d.opacity(0.5))
            .when(pointer && !settings_disabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(theme::white(0.6)))
            })
            .child(icon(
                "keyboard",
                18.,
                if recording {
                    theme::primary()
                } else {
                    theme::text()
                },
            ))
            .child(if recording {
                t("screenshots_settings_hotkey_recording")
            } else {
                sp::format_hotkey(&p.hotkey).into()
            });
        let toggle = Handler::new(move |_, cx| {
            let recording = STATE.with(|s| s.borrow().recording);
            set_recording(!recording, cx);
        });
        let keycap = FocusItem::new(HOTKEY)
            .focusable(!settings_disabled)
            .primary(toggle.clone())
            .on_click(toggle)
            .navigation_overrides(overrides(HOTKEY))
            .wrap(keycap)
            .into_any_element();
        let mut hotkey_controls = vec![keycap];
        if !default_hotkey {
            hotkey_controls.push(
                Button::new(HOTKEY_RESET, t("screenshots_settings_hotkey_reset"))
                    .variant(Variant::Secondary)
                    .size(Size::Small)
                    .disabled(settings_disabled)
                    .navigation_overrides(overrides(HOTKEY_RESET))
                    .on_click(Handler::new(|_, cx| {
                        set_recording(false, cx);
                        save_hotkey(&sp::Hotkey::default_binding(), cx);
                    }))
                    .render(window),
            );
        }
        let status = crate::screenshots::input_status();
        let status_key = if status.keyboard_backend == "unavailable" {
            "screenshots_input_unavailable"
        } else if status.active {
            "screenshots_input_active"
        } else {
            "screenshots_input_idle"
        };
        let hotkey_row = row(vec![
            label("screenshots_settings_hotkey").into_any_element(),
            controls(hotkey_controls),
            hint(t(if recording {
                "screenshots_settings_hotkey_recording_hint"
            } else {
                "screenshots_settings_hotkey_hint"
            }))
            .into_any_element(),
            div()
                .flex()
                .flex_col()
                .child(hint(crate::app::tr(&format!("settings.{status_key}"))))
                .children(
                    status
                        .hint
                        .map(|h| hint(crate::app::tr(&format!("screenshots_input.{h}")))),
                )
                .into_any_element(),
        ]);

        // the controller combo
        let options: Vec<DropdownOption> = sp::GAMEPAD_BUTTONS
            .iter()
            .map(|b| DropdownOption::new(*b, t(&format!("screenshots_gamepad_button_{b}"))))
            .collect();
        let slots: Vec<AnyElement> = draft
            .iter()
            .enumerate()
            .map(|(index, button)| {
                let select = DropdownSelect::new(
                    slot_id(index),
                    button.clone(),
                    options.clone(),
                    move |value, _, cx| {
                        let mut next = STATE.with(|s| s.borrow().draft.clone().unwrap_or_default());
                        if let Some(slot) = next.get_mut(index) {
                            *slot = value.to_string();
                        }
                        commit_combo(next, cx);
                    },
                )
                .hide_label(true)
                .disabled(combo_disabled)
                .min_width(160.)
                .navigation_overrides(overrides(&slot_id(index)))
                .render(window);
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(2.)))
                    .when(index > 0, |d| {
                        d.child(
                            div()
                                .text_color(theme::text_secondary())
                                .text_size(px(18.))
                                .child("+"),
                        )
                    })
                    .child(select)
                    .when(index >= sp::GAMEPAD_COMBO_MIN_BUTTONS, |d| {
                        d.child(
                            Button::new(remove_id(index), "")
                                .variant(Variant::Secondary)
                                .size(Size::Icon)
                                .icon("x", 18.)
                                .disabled(combo_disabled)
                                .navigation_overrides(overrides(&remove_id(index)))
                                .on_click(Handler::new(move |_, cx| {
                                    let mut next = STATE
                                        .with(|s| s.borrow().draft.clone().unwrap_or_default());
                                    if index < next.len() {
                                        next.remove(index);
                                    }
                                    commit_combo(next, cx);
                                }))
                                .render(window),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        let mut combo_children = vec![
            label("screenshots_settings_gamepad_combo").into_any_element(),
            controls(slots),
        ];
        if can_add || !is_default_combo {
            let mut actions = Vec::new();
            if can_add {
                let unused = unused.clone();
                actions.push(
                    Button::new(GAMEPAD_ADD, t("screenshots_settings_gamepad_add"))
                        .variant(Variant::Secondary)
                        .size(Size::Small)
                        .icon("plus", 18.)
                        .disabled(combo_disabled)
                        .navigation_overrides(overrides(GAMEPAD_ADD))
                        .on_click(Handler::new(move |_, cx| {
                            if let Some(unused) = &unused {
                                let mut next =
                                    STATE.with(|s| s.borrow().draft.clone().unwrap_or_default());
                                next.push(unused.clone());
                                commit_combo(next, cx);
                            }
                        }))
                        .render(window),
                );
            }
            if !is_default_combo {
                actions.push(
                    Button::new(GAMEPAD_RESET, t("screenshots_settings_gamepad_reset"))
                        .variant(Variant::Secondary)
                        .size(Size::Small)
                        .disabled(combo_disabled)
                        .navigation_overrides(overrides(GAMEPAD_RESET))
                        .on_click(Handler::new(|_, cx| {
                            commit_combo(
                                sp::DEFAULT_GAMEPAD_COMBO
                                    .iter()
                                    .map(|s| s.to_string())
                                    .collect(),
                                cx,
                            )
                        }))
                        .render(window),
                );
            }
            combo_children.push(controls(actions));
        }
        if has_duplicates {
            combo_children.push(
                div()
                    .text_color(theme::error())
                    .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                    .child(t("screenshots_settings_gamepad_duplicate"))
                    .into_any_element(),
            );
        }

        // visibility: 360px wide at most
        let visibility_options = vec![
            DropdownOption::new("PUBLIC", t("screenshots_visibility_public")),
            DropdownOption::new("FRIENDS", t("screenshots_visibility_friends")),
            DropdownOption::new("PRIVATE", t("screenshots_visibility_private")),
        ];
        let visibility = DropdownSelect::new(
            DEFAULT_VISIBILITY,
            p.default_visibility.clone(),
            visibility_options,
            |value, _, cx| {
                update_preference(
                    "screenshotDefaultVisibility",
                    Value::String(value.to_string()),
                    cx,
                )
            },
        )
        .label(t("screenshots_settings_default_visibility"))
        .disabled(settings_disabled)
        .width(width.min(360.))
        .navigation_overrides(overrides(DEFAULT_VISIBILITY))
        .render(window);

        // the folder
        let folder_focus = nav::is_focus_visible(FOLDER);
        let choose = {
            let current = folder_path.clone();
            Handler::new(move |_, _| {
                let current = current.clone();
                crate::ui_thread::spawn(
                    "bp-screenshots-folder",
                    move || {
                        crate::services::file_dialog::FileDialog::new()
                            .set_directory(&current)
                            .pick_folder()
                    },
                    |picked, cx| {
                        if let Some(path) = picked {
                            update_preference(
                                "screenshotsFolderPath",
                                Value::String(path.to_string_lossy().into_owned()),
                                cx,
                            );
                        }
                    },
                );
            })
        };
        let path = div()
            .id(FOLDER)
            .relative()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h(px(crate::big_picture::components::copy_size::field(44.)))
            .px(px(theme::spacing(4.)))
            .py(px(theme::spacing(2.)))
            .border_1()
            .border_color(field_border(folder_focus))
            .rounded(px(theme::spacing(2.)))
            .bg(theme::background())
            .text_color(theme::text())
            .text_size(px(crate::big_picture::components::copy_size::label(14.)))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .when(pointer, |d| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(theme::white(0.6)))
            })
            .child(folder_path.clone());
        let mut folder_controls = vec![
            FocusItem::new(FOLDER)
                .primary(choose.clone())
                .on_click(choose)
                .navigation_overrides(overrides(FOLDER))
                .wrap(path)
                .into_any_element(),
        ];
        if has_custom_folder {
            folder_controls.push(
                Button::new(FOLDER_RESET, "")
                    .variant(Variant::Secondary)
                    .size(Size::Icon)
                    .icon("arrow-counter-clockwise", 18.)
                    .navigation_overrides(overrides(FOLDER_RESET))
                    .on_click(Handler::new(|_, cx| {
                        update_preference("screenshotsFolderPath", Value::Null, cx)
                    }))
                    .render(window),
            );
        }
        let open_path = folder_path.clone();
        folder_controls.push(
            Button::new(FOLDER_OPEN, t("screenshots_settings_folder_open"))
                .variant(Variant::Secondary)
                .icon("folder-open", 18.)
                .navigation_overrides(overrides(FOLDER_OPEN))
                .on_click(Handler::new(move |_, cx| {
                    let path = std::path::PathBuf::from(&open_path);
                    match std::fs::create_dir_all(&path) {
                        Ok(()) => crate::game::options::reveal(&path),
                        Err(error) => {
                            log::error!("Failed to create the screenshots folder: {error}");
                            toast::show_error(
                                t("screenshots_settings_folder_open_failed").to_string(),
                                settings_toast(),
                                cx,
                            );
                        }
                    }
                }))
                .render(window),
        );
        // the controls wrap; the path grows
        let folder_row = row(vec![
            label("screenshots_settings_folder").into_any_element(),
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .w_full()
                .children(folder_controls)
                .into_any_element(),
        ]);

        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(3.)))
            .child(nav::elements::region_probe(SECTION_REGION_ID))
            .child(checkbox(
                ENABLED,
                "screenshots_settings_enabled",
                p.enabled,
                false,
                "screenshotsEnabled",
            ))
            .child(hotkey_row)
            .child(checkbox(
                GAMEPAD_ENABLED,
                "screenshots_settings_gamepad_enabled",
                p.gamepad_enabled,
                settings_disabled,
                "screenshotGamepadEnabled",
            ))
            .child(row(combo_children))
            .child(checkbox(
                CAPTURE_SOUND,
                "screenshots_settings_capture_sound",
                p.capture_sound_enabled,
                settings_disabled,
                "screenshotCaptureSoundEnabled",
            ))
            .child(checkbox(
                TOAST,
                "screenshots_settings_toast",
                p.toast_enabled,
                settings_disabled,
                "screenshotToastEnabled",
            ))
            .child(visibility)
            .child(checkbox(
                HIDE_COMMUNITY,
                "screenshots_settings_hide_community",
                p.hide_community,
                false,
                "hideCommunityScreenshots",
            ))
            .child(folder_row)
            .into_any_element()
    });
    settings_section(
        &t("screenshots_settings_title"),
        text(&t("screenshots_settings_description")),
        Some(content),
    )
}

fn savable_combo(combo: &[String]) -> bool {
    combo.iter().collect::<std::collections::HashSet<_>>().len() == combo.len()
        && sp::validate_gamepad_combo(combo).is_ok()
}
