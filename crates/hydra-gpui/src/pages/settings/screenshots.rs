//! The Screenshots tab (with its hotkey / gamepad pieces): the capture
//! preferences, the default upload visibility, the community toggle and the
//! screenshots folder.
//!
//! The capture service itself (hotkey/gamepad input) is `crate::screenshots`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    KeyUpEvent, ModifiersChangedEvent, MotionDurationExt, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, millis, prelude::*, px,
};
use hydra_core::screenshots::preferences::{self as sp, Hotkey};
use serde_json::{Map, Value, json};

use super::{SettingsPage, group};
use crate::app::tr;
use crate::components::checkbox::checkbox;
use crate::components::select::{Select, SelectOption};
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::services::prefs;
use crate::theme::{self, black, ease, hex, white};
use crate::ui_thread;

const PRINT_SCREEN_GRACE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct State {
    focus: Option<FocusHandle>,
    recording: bool,
    hotkey_error: String,
    /// the combo being edited (an invalid draft isn't saved)
    draft: Vec<String>,
    /// the saved combo the draft last followed
    saved: Vec<String>,
    /// The hotkey recorder (the modifiers' release times)
    recorder: HotkeyRecorder,
    visibility: Select,
    combo: [Select; 4],
    /// The input status: None until the first answer
    input_status: Option<crate::screenshots::InputStatus>,
}

/// The hotkey recorder (shared with Big Picture's Screenshots
/// tab): other keys record on keydown, PrintScreen on keyup (Windows only
/// sends its release), and a modifier released at most 500 ms before
/// PrintScreen's keyup still counts as held.
#[derive(Clone, Copy, Default)]
pub struct HotkeyRecorder {
    /// ctrl, alt, shift, meta: held, or released at
    modifiers: [Option<Option<Instant>>; 4],
}

/// What a key does to the recording.
pub enum Recorded {
    /// Not this event (a modifier alone, PrintScreen's keydown, another
    /// key's keyup, an unknown key's keyup).
    Ignore,
    /// Escape: stop without a binding.
    Cancel,
    /// A key Hydra can't bind.
    Unsupported,
    /// The binding to validate (`meta`: the platform key was held).
    Binding { hotkey: Hotkey, meta: bool },
}

impl HotkeyRecorder {
    /// Tracks the held modifiers (ctrl, alt, shift, meta).
    pub fn modifiers_changed(&mut self, held: [bool; 4]) {
        for (index, down) in held.into_iter().enumerate() {
            let slot = &mut self.modifiers[index];
            *slot = match (down, *slot) {
                (true, _) => Some(None),
                (false, Some(None)) => Some(Some(Instant::now())),
                (false, other) => other,
            };
        }
    }

    /// Forgets the modifiers.
    pub fn forget(&mut self) {
        self.modifiers = Default::default();
    }

    /// A key down (`pressed`) or up, for a GPUI key name and the modifiers
    /// held with it.
    pub fn key(&self, key: &str, held: [bool; 4], pressed: bool) -> Recorded {
        let Some(code) = key_code(key) else {
            return if pressed {
                Recorded::Unsupported
            } else {
                Recorded::Ignore
            };
        };
        let print_screen = code == "PrintScreen";
        // modifiers alone wait for the key
        let modifier = matches!(
            code.as_str(),
            "ControlLeft" | "ControlRight" | "AltLeft" | "AltRight" | "ShiftLeft" | "ShiftRight"
        );
        if pressed == print_screen || modifier {
            return Recorded::Ignore;
        }
        if code == "Escape" {
            return Recorded::Cancel;
        }
        let was_held = |index: usize| match self.modifiers[index] {
            Some(None) => true,
            Some(Some(at)) => at.elapsed() <= PRINT_SCREEN_GRACE,
            None => false,
        };
        let is_held = |index: usize| held[index] || (print_screen && was_held(index));
        Recorded::Binding {
            hotkey: Hotkey {
                key: code,
                ctrl: is_held(0),
                alt: is_held(1),
                shift: is_held(2),
            },
            meta: is_held(3),
        }
    }
}

thread_local! {
    /// The page the status listener (registered once) updates.
    static STATUS_PAGE: std::cell::RefCell<Option<gpui::WeakEntity<SettingsPage>>> =
        const { std::cell::RefCell::new(None) };
}

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

/// <Pictures>/Hydra
fn default_folder() -> PathBuf {
    dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Pictures")))
        .unwrap_or_default()
        .join("Hydra")
}

/// An absolute preference, normalized, else the default.
pub fn folder(p: &Map<String, Value>) -> PathBuf {
    p.get("screenshotsFolderPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && Path::new(s).is_absolute())
        .map(|s| PathBuf::from(s).components().collect())
        .unwrap_or_else(default_folder)
}

/// Opens the first candidate that can be created.
fn open_folder() {
    let mut candidates = vec![folder(&prefs::get()), default_folder()];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Pictures").join("Hydra"));
    }
    candidates.dedup();
    for directory in candidates {
        if std::fs::create_dir_all(&directory).is_err() {
            continue;
        }
        crate::game::options::reveal(&directory);
        return;
    }
}

/// The `KeyboardEvent.code` for a GPUI key name (the unshifted key).
pub fn key_code(key: &str) -> Option<String> {
    if let Some(n) = key.strip_prefix('f')
        && let Ok(n) = n.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Some(format!("F{n}"));
    }
    let named = match key {
        "escape" => "Escape",
        "enter" => "Enter",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "scrolllock" => "ScrollLock",
        "pause" => "Pause",
        "printscreen" | "print" | "snapshot" => "PrintScreen",
        "space" => "Space",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    let mut chars = key.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if c.is_ascii_alphabetic() {
        return Some(format!("Key{}", c.to_ascii_uppercase()));
    }
    if c.is_ascii_digit() {
        return Some(format!("Digit{c}"));
    }
    let code = match c {
        '`' => "Backquote",
        '-' => "Minus",
        '=' => "Equal",
        '[' => "BracketLeft",
        ']' => "BracketRight",
        '\\' => "Backslash",
        ';' => "Semicolon",
        '\'' => "Quote",
        ',' => "Comma",
        '.' => "Period",
        '/' => "Slash",
        _ => return None,
    };
    Some(code.to_string())
}

/// The text's width at `size` in the window's font.
fn text_width(text: &str, size: f32, window: &mut Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    let shaped =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_string()), px(size), &[run]);
    f32::from(shaped.width)
}

impl SettingsPage {
    /// The input status when the tab opens (it probes the backends when not
    /// listening), then its changes.
    pub(super) fn shots_refresh_status(&mut self, cx: &mut Context<Self>) {
        let first = STATUS_PAGE.with(|p| p.borrow_mut().replace(cx.entity().downgrade()).is_none());
        if first {
            crate::screenshots::on_input_status_change(|status, cx| {
                let page = STATUS_PAGE.with(|p| p.borrow().clone());
                if let Some(page) = page {
                    let status = status.clone();
                    let _ = page.update(cx, |page, cx| {
                        page.shots.input_status = Some(status);
                        cx.notify();
                    });
                }
            });
        }
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "screenshot-input-status",
            crate::screenshots::input_status,
            move |status, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.shots.input_status = Some(status);
                    cx.notify();
                });
            },
        );
    }

    fn shots_save_hotkey(&mut self, hotkey: &Hotkey, cx: &mut Context<Self>) {
        self.set_pref("screenshotHotkey", hotkey.to_json(), cx);
    }

    /// Keeps an invalid or duplicated draft on screen, saves a valid one.
    fn shots_update_draft(&mut self, next: Vec<String>, cx: &mut Context<Self>) {
        self.shots.draft = next.clone();
        if sp::validate_gamepad_combo(&next).is_ok() && !sp::has_duplicates(&next) {
            self.set_pref("screenshotGamepadCombo", json!(next), cx);
        }
        cx.notify();
    }

    fn shots_toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        let resolved = sp::resolve(&prefs::get());
        let current = match key {
            "screenshotsEnabled" => resolved.enabled,
            "screenshotGamepadEnabled" => resolved.gamepad_enabled,
            "screenshotCaptureSoundEnabled" => resolved.capture_sound_enabled,
            "screenshotToastEnabled" => resolved.toast_enabled,
            "hideCommunityScreenshots" => resolved.hide_community,
            _ => return,
        };
        if key != "screenshotsEnabled" && key != "hideCommunityScreenshots" && !resolved.enabled {
            return;
        }
        // the screenshot input picks up the new preferences (prefs.rs)
        if key == "screenshotsEnabled" && current {
            // disabled: stop recording
            self.shots.recording = false;
        }
        self.set_pref(key, json!(!current), cx);
    }

    fn shots_combo_selected(&mut self, index: usize, value: SharedString, cx: &mut Context<Self>) {
        let mut draft = self.shots.draft.clone();
        if let Some(slot) = draft.get_mut(index)
            && sp::GAMEPAD_BUTTONS.contains(&value.as_ref())
        {
            *slot = value.to_string();
            self.shots_update_draft(draft, cx);
        }
    }

    /// A key (keydown, and keyup for PrintScreen, which Windows only
    /// sends on release): validate the binding, save it or show the error.
    fn shots_record_key(
        &mut self,
        key: &str,
        held: [bool; 4],
        pressed: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.shots.recording {
            return;
        }
        match self.shots.recorder.key(key, held, pressed) {
            Recorded::Ignore => {}
            Recorded::Unsupported => {
                // a key Hydra can't bind: the validation's unsupported message
                self.shots.recording = false;
                self.shots.hotkey_error =
                    tr("screenshots_input.hotkey_unsupported_key").to_string();
                cx.notify();
            }
            Recorded::Cancel => {
                self.shots.recording = false;
                cx.notify();
            }
            Recorded::Binding { hotkey, meta } => {
                self.shots.recording = false;
                if let Err(error) = sp::validate_hotkey(&hotkey, meta) {
                    self.shots.hotkey_error =
                        tr(&format!("screenshots_input.{}", error.as_str())).to_string();
                    cx.notify();
                    return;
                }
                self.shots_save_hotkey(&hotkey, cx);
            }
        }
    }

    /// The modifiers changed while recording: when each was released.
    fn shots_modifiers(&mut self, held: [bool; 4]) {
        self.shots.recorder.modifiers_changed(held);
    }

    fn shots_change_folder(&mut self, cx: &mut Context<Self>) {
        let current = folder(&prefs::get());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-screenshots-folder",
            move || {
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                    return Some(PathBuf::from(path));
                }
                crate::services::file_dialog::FileDialog::new()
                    .set_directory(&current)
                    .pick_folder()
            },
            move |picked: Option<PathBuf>, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    page.set_pref("screenshotsFolderPath", json!(picked.to_string_lossy()), cx)
                });
            },
        );
    }

    /// The Screenshots panel.
    pub(super) fn screenshots_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = prefs::get();
        let resolved = sp::resolve(&p);
        // a new saved combo replaces the draft unless it's
        // the same set (an invalid draft stays until it's fixed)
        if self.shots.saved != resolved.gamepad_combo {
            self.shots.saved = resolved.gamepad_combo.clone();
            if !sp::same_gamepad_combo(&self.shots.draft, &self.shots.saved) {
                self.shots.draft = self.shots.saved.clone();
            }
        }
        if !resolved.enabled {
            self.shots.recording = false;
        }
        let focus = self
            .shots
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        // focus went elsewhere: keys no longer reach the recorder
        if self.shots.recording && !focus.is_focused(window) {
            self.shots.recording = false;
        }
        let capture_off = !resolved.enabled;
        let combo_locked = capture_off || !resolved.gamepad_enabled;
        let recording = self.shots.recording;
        let draft = self.shots.draft.clone();
        let button_label = |b: &str| t(&format!("screenshots_gamepad_button_{b}"));
        let options: Vec<SelectOption> = sp::GAMEPAD_BUTTONS
            .iter()
            .map(|b| SelectOption::new(*b, button_label(b)))
            .collect();
        let visibility: Vec<SelectOption> = ["PUBLIC", "FRIENDS", "PRIVATE"]
            .iter()
            .map(|v| {
                SelectOption::new(
                    *v,
                    tr(&format!(
                        "screenshots_capture.visibility_{}",
                        v.to_lowercase()
                    )),
                )
            })
            .collect();
        // a native <select> as wide as its longest option
        let fit = |labels: &[SelectOption], window: &mut Window| {
            labels
                .iter()
                .map(|o| text_width(&o.label, theme::BODY_SIZE, window))
                .fold(0.0f32, f32::max)
                + 44.0
        };
        let button_width = fit(&options, window);
        let visibility_width = fit(&visibility, window);
        let combo_error = if sp::has_duplicates(&draft) {
            t("screenshots_gamepad_duplicate").to_string()
        } else if let Err(error) = sp::validate_gamepad_combo(&draft) {
            tr(&format!("screenshots_input.{}", error.as_str())).to_string()
        } else {
            String::new()
        };
        let combo_default =
            sp::same_gamepad_combo(&draft, &sp::DEFAULT_GAMEPAD_COMBO.map(String::from));
        let folder_path = folder(&p).to_string_lossy().into_owned();
        let custom_folder = p
            .get("screenshotsFolderPath")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let check = |id: &'static str,
                     key: &'static str,
                     label: SharedString,
                     checked: bool,
                     disabled: bool,
                     cx: &mut Context<Self>| {
            checkbox(id, checked, label, disabled)
                .on_click(cx.listener(move |page, _, _, cx| {
                    if !disabled {
                        page.shots_toggle(key, cx);
                    }
                }))
                .map(super::group_checkbox)
        };
        let muted_label = |text: SharedString| {
            div()
                .h(px(19.))
                .flex()
                .items_center()
                .text_color(hex(theme::MUTED))
                .child(text)
        };

        // the hotkey: the keycap (presses down 2px) and Reset
        let keycap_text = if recording {
            t("screenshots_hotkey_recording")
        } else {
            sp::format_hotkey(&resolved.hotkey).into()
        };
        let keycap = div()
            .id("screenshots-keycap")
            .h(px(32.))
            .px(px(13.))
            .rounded(px(6.))
            .border_1()
            .border_b(px(3.))
            .border_color(if recording {
                hex(0xdadbe1)
            } else {
                theme::border()
            })
            .bg(hex(theme::DARK_BACKGROUND))
            .shadow(vec![gpui::BoxShadow::new(px(0.), px(2.), black(0.35))])
            .flex()
            .items_center()
            .justify_center()
            .text_color(hex(theme::MUTED))
            .font_weight(FontWeight::BOLD)
            .relative()
            .transitions(|t| {
                t.border_color(millis(200).with_easing(ease))
                    .top(millis(80).with_easing(ease))
                    .h(millis(80).with_easing(ease))
                    .border_b(millis(80).with_easing(ease))
            })
            .when(capture_off, |d| {
                d.opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            })
            .when(!capture_off, |d| {
                d.cursor_pointer()
                    .when(!recording, |d| d.hover(|s| s.border_color(white(0.5))))
                    // transform: translateY(2px) on :active (0.08s): the
                    // face drops 2px, its 3px bottom edge thins to 1px and
                    // the shadow under it goes
                    .active(|s| s.top(px(2.)).h(px(30.)).border_b(px(1.)).shadow(Vec::new()))
            })
            .on_click(cx.listener(move |page, _, window, cx| {
                if capture_off {
                    return;
                }
                page.shots.hotkey_error.clear();
                page.shots.recording = !page.shots.recording;
                page.shots.recorder.forget();
                if page.shots.recording
                    && let Some(focus) = page.shots.focus.clone()
                {
                    window.focus(&focus, cx);
                }
                cx.notify();
            }))
            .child(keycap_text);
        let hotkey = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(muted_label(t("screenshots_hotkey")))
            .child(
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    // a 32px slot: the pressed face (30px) sits 2px down in it
                    .child(div().h(px(32.)).flex_none().child(keycap))
                    .when(resolved.hotkey != Hotkey::default(), |d| {
                        d.child(
                            button("screenshots-hotkey-reset", ButtonTheme::Outline)
                                .small(true)
                                .label(t("screenshots_hotkey_reset"))
                                .disabled(capture_off || recording)
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.shots.hotkey_error.clear();
                                    page.shots_save_hotkey(&Hotkey::default(), cx);
                                })),
                        )
                    }),
            )
            .when(!self.shots.hotkey_error.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::ERROR))
                        .child(self.shots.hotkey_error.clone()),
                )
            });
        // the input status: unavailable (warning), listening (teal)
        // or idle, the hint on its own line. The slot keeps one line while
        // the first answer is pending.
        let status = match self.shots.input_status.as_ref() {
            None => div().min_h(px(17.)),
            Some(status) => {
                let (key, color) = if status.keyboard_backend == "unavailable" {
                    ("screenshots_input_unavailable", theme::WARNING)
                } else if status.active {
                    ("screenshots_input_active", theme::BRAND_TEAL)
                } else {
                    ("screenshots_input_idle", theme::BODY)
                };
                div()
                    .min_h(px(17.))
                    .flex()
                    .flex_col()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(color))
                    .child(t(key))
                    .children(
                        status
                            .hint
                            .map(|hint| div().child(tr(&format!("screenshots_input.{hint}")))),
                    )
            }
        };

        // the gamepad combo: the buttons joined by "+", add, remove, reset
        let mut combo_row = div().h(px(40.)).flex().items_center().gap(px(8.));
        for (i, value) in draft.iter().enumerate().take(4) {
            if i > 0 {
                combo_row = combo_row.child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        .child("+"),
                );
            }
            let select = match i {
                0 => self.shots.combo[0].render(
                    "screenshots-combo-0",
                    &options,
                    value,
                    false,
                    window,
                    cx,
                    |p: &mut SettingsPage| &mut p.shots.combo[0],
                    |p: &mut SettingsPage, v, _, cx| p.shots_combo_selected(0, v, cx),
                ),
                1 => self.shots.combo[1].render(
                    "screenshots-combo-1",
                    &options,
                    value,
                    false,
                    window,
                    cx,
                    |p: &mut SettingsPage| &mut p.shots.combo[1],
                    |p: &mut SettingsPage, v, _, cx| p.shots_combo_selected(1, v, cx),
                ),
                2 => self.shots.combo[2].render(
                    "screenshots-combo-2",
                    &options,
                    value,
                    false,
                    window,
                    cx,
                    |p: &mut SettingsPage| &mut p.shots.combo[2],
                    |p: &mut SettingsPage, v, _, cx| p.shots_combo_selected(2, v, cx),
                ),
                _ => self.shots.combo[3].render(
                    "screenshots-combo-3",
                    &options,
                    value,
                    false,
                    window,
                    cx,
                    |p: &mut SettingsPage| &mut p.shots.combo[3],
                    |p: &mut SettingsPage, v, _, cx| p.shots_combo_selected(3, v, cx),
                ),
            };
            // a disabled <select>: no popup
            combo_row = combo_row.child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(button_width))
                    .child(select)
                    .when(combo_locked, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("screenshots-combo-lock-{i}")))
                                .absolute()
                                .inset_0()
                                .occlude()
                                .cursor(gpui::CursorStyle::OperationNotAllowed),
                        )
                    }),
            );
            if i >= 2 {
                combo_row = combo_row.child(tooltip::attach(
                    div()
                        .id(SharedString::from(format!(
                            "screenshots-combo-remove-tip-{i}"
                        )))
                        .child(
                            button(
                                SharedString::from(format!("screenshots-combo-remove-{i}")),
                                ButtonTheme::Outline,
                            )
                            .small(true)
                            .glyph("x-16", 14.)
                            .disabled(combo_locked)
                            .on_click(cx.listener(move |page, _, _, cx| {
                                let mut draft = page.shots.draft.clone();
                                if i < draft.len() {
                                    draft.remove(i);
                                    page.shots_update_draft(draft, cx);
                                }
                            }))
                            .w(px(40.))
                            .px_0(),
                        ),
                    format!("screenshots-combo-remove-{i}"),
                    t("screenshots_gamepad_remove"),
                    Place::Top,
                ));
            }
        }
        if draft.len() < 4 {
            combo_row = combo_row.child(tooltip::attach(
                div().id("screenshots-combo-add-tip").child(
                    button("screenshots-combo-add", ButtonTheme::Outline)
                        .small(true)
                        .glyph("plus", 14.)
                        .disabled(combo_locked)
                        .on_click(cx.listener(|page, _, _, cx| {
                            let mut draft = page.shots.draft.clone();
                            if let Some(unused) = sp::GAMEPAD_BUTTONS
                                .iter()
                                .find(|b| !draft.iter().any(|d| d == *b))
                            {
                                draft.push(unused.to_string());
                                page.shots_update_draft(draft, cx);
                            }
                        }))
                        .w(px(40.))
                        .h(px(40.))
                        .px_0(),
                ),
                "screenshots-combo-add",
                t("screenshots_gamepad_add"),
                Place::Top,
            ));
        }
        if !combo_default {
            // __combo-reset: margin-left 8
            combo_row = combo_row.child(
                div().pl(px(8.)).child(
                    button("screenshots-combo-reset", ButtonTheme::Outline)
                        .small(true)
                        .label(t("screenshots_gamepad_reset"))
                        .disabled(combo_locked)
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.shots_update_draft(
                                sp::DEFAULT_GAMEPAD_COMBO
                                    .iter()
                                    .map(|b| b.to_string())
                                    .collect(),
                                cx,
                            )
                        })),
                ),
            );
        }
        let gamepad = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(combo_locked, |d| d.opacity(theme::DISABLED_OPACITY))
            .child(muted_label(t("screenshots_gamepad_combo")))
            // __hint: 12px, opacity .8
            .child(
                div()
                    .h(px(17.))
                    .flex()
                    .items_center()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(theme::with_alpha(hex(theme::BODY), 0.8))
                    .child(t("screenshots_gamepad_combo_hint")),
            )
            .child(combo_row)
            .when(!combo_error.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::ERROR))
                        .child(combo_error),
                )
            });

        let visibility_select = self.shots.visibility.render_with(
            "screenshots-visibility",
            &visibility,
            &resolved.default_visibility,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |p: &mut SettingsPage| &mut p.shots.visibility,
            |p: &mut SettingsPage, v, _, cx| {
                if ["PUBLIC", "FRIENDS", "PRIVATE"].contains(&v.as_ref()) {
                    p.set_pref("screenshotDefaultVisibility", json!(v.to_string()), cx);
                }
            },
        );

        let folder_row = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .h(px(19.))
                            .flex()
                            .items_center()
                            .text_color(hex(theme::BODY))
                            // the text field's <label>
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::TEXT_FIELD_LABEL,
                                )
                            })
                            .child(t("screenshots_directory")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(40.))
                                    .px(px(8.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(hex(theme::DARK_BACKGROUND))
                                    .flex()
                                    .items_center()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(0xdadbe1))
                                    .child(folder_path),
                            )
                            .child(
                                button("screenshots-folder-change", ButtonTheme::Outline)
                                    .glyph("file-directory-14", 14.)
                                    .label(t("change_screenshots_directory"))
                                    .on_click(
                                        cx.listener(|page, _, _, cx| page.shots_change_folder(cx)),
                                    ),
                            )
                            // __icon-button: min-width 34, padding-inline 8
                            .when(custom_folder, |d| {
                                d.child(tooltip::attach(
                                    div().id("screenshots-folder-reset-tip").child(
                                        button("screenshots-folder-reset", ButtonTheme::Outline)
                                            .glyph("history-14", 14.)
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                // the screenshotsFolderPath preference goes
                                                prefs::remove(&["screenshotsFolderPath"], cx);
                                                cx.notify();
                                            }))
                                            .min_w(px(34.))
                                            .px(px(8.)),
                                    ),
                                    "screenshots-folder-reset",
                                    t("reset_screenshots_directory"),
                                    Place::Top,
                                ))
                            }),
                    ),
            )
            .child(
                div().flex().child(
                    button("screenshots-folder-open", ButtonTheme::Outline)
                        .glyph("file-directory-14", 14.)
                        .label(t("open_screenshots_directory"))
                        .on_click(|_, _, _| open_folder()),
                ),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            // window keydown/keyup listeners while recording
            .track_focus(&focus)
            .on_key_down(cx.listener(|page, ev: &KeyDownEvent, _, cx| {
                if page.shots.recording {
                    let m = ev.keystroke.modifiers;
                    let key = ev.keystroke.key.clone();
                    page.shots_record_key(&key, [m.control, m.alt, m.shift, m.platform], true, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|page, ev: &KeyUpEvent, _, cx| {
                if page.shots.recording {
                    let m = ev.keystroke.modifiers;
                    let key = ev.keystroke.key.clone();
                    page.shots_record_key(&key, [m.control, m.alt, m.shift, m.platform], false, cx);
                    cx.stop_propagation();
                }
            }))
            .on_modifiers_changed(cx.listener(|page, ev: &ModifiersChangedEvent, _, _| {
                if page.shots.recording {
                    let m = ev.modifiers;
                    page.shots_modifiers([m.control, m.alt, m.shift, m.platform]);
                }
            }))
            .child(
                group(t("screenshots_capture_group"))
                    .child(check(
                        "screenshots-enabled",
                        "screenshotsEnabled",
                        t("screenshots_enable"),
                        resolved.enabled,
                        false,
                        cx,
                    ))
                    .child(hotkey)
                    .child(status)
                    .child(check(
                        "screenshots-gamepad",
                        "screenshotGamepadEnabled",
                        t("screenshots_gamepad_enable"),
                        resolved.gamepad_enabled,
                        capture_off,
                        cx,
                    ))
                    .child(gamepad)
                    .child(check(
                        "screenshots-sound",
                        "screenshotCaptureSoundEnabled",
                        t("screenshots_capture_sound"),
                        resolved.capture_sound_enabled,
                        capture_off,
                        cx,
                    ))
                    .child(check(
                        "screenshots-toast",
                        "screenshotToastEnabled",
                        t("screenshots_toast"),
                        resolved.toast_enabled,
                        capture_off,
                        cx,
                    )),
            )
            .child(
                group(t("screenshots_upload_group")).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .h(px(19.))
                                .flex()
                                .items_center()
                                .text_color(hex(theme::BODY))
                                .child(t("screenshots_default_visibility")),
                        )
                        .child(div().w(px(visibility_width)).child(visibility_select)),
                ),
            )
            .child(group(t("screenshots_community_group")).child(check(
                "screenshots-hide-community",
                "hideCommunityScreenshots",
                t("screenshots_hide_community"),
                resolved.hide_community,
                false,
                cx,
            )))
            .child(group(t("screenshots_folder_group")).child(folder_row))
            .into_any_element()
    }
}
