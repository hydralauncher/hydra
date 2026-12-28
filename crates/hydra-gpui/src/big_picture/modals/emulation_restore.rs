//! Restore an emulation cloud save into a memory card, or to the
//! emulator's save location. Shared by its two callers:
//! - the Settings > Emulation cloud saves section's `RestoreModal`
//!   (`pages/settings/emulation/cloud_modals.rs`: the
//!   `emulation-cloud-restore-*` ids, the settings modal width, the
//!   settings toasts);
//! - the game settings' cloud tab's restore modal
//!   (`modals/game_settings/emulation_saves.rs`: the `emu-saves-restore-*`
//!   ids, the default modal width and toasts).
//!
//! The caller keeps a [`RestoreModal`] (the modal's state) and passes
//! [`Props`] (its ids, width, toasts, what runs once restored, and how to
//! find the state from the root) to [`open`] and [`RestoreModal::render`].
//!
//! Data through the main window's backend: the restore targets
//! (`hydra_emulators::emulation_saves::restore_targets`), a card's format
//! (`inspect`) and the restore (`restore`).
//!
//! Test runs: the targets are the cards in `HYDRA_DEV_MEMCARD_DIR` inside
//! `hydra-bp-fixtures` (never the emulator's folders), Pick takes only
//! files there, Restore (it writes a memory card) only logs.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};
use hydra_bp_data::toast::ToastOptions;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::emulation_saves::{CloudSave, RestoreTarget};
use hydra_emulators::memcard::{Console, FormatState};

use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::{exact, toast};
use crate::big_picture::modals::file_explorer::{self, FileExplorerOptions};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

/// Finds the caller's [`RestoreModal`] from the root.
pub type StateAccess =
    Arc<dyn for<'a> Fn(&'a mut BigPicture) -> &'a mut RestoreModal + Send + Sync + 'static>;

/// A [`StateAccess`] from a closure (`|root| &mut root.<path>`).
pub fn access(
    f: impl for<'a> Fn(&'a mut BigPicture) -> &'a mut RestoreModal + Send + Sync + 'static,
) -> StateAccess {
    Arc::new(f)
}

/// What the caller passes (the save and its platform go to [`open`]).
#[derive(Clone)]
pub struct Props {
    pub access: StateAccess,
    /// The navigation layer id for the modal.
    pub layer_id: &'static str,
    pub region_id: &'static str,
    pub actions_region_id: &'static str,
    pub pick_id: &'static str,
    pub confirm_id: &'static str,
    /// The settings modal width: 820px, at most the window's less 64px.
    pub settings_modal_class: bool,
    /// The options the caller's success and error toasts take (the
    /// settings toasts' options, or none).
    pub toast_options: fn() -> ToastOptions<Handler>,
    /// Runs once restored (the caller's list loads again).
    pub on_restored: Arc<dyn Fn(&mut App) + Send + Sync + 'static>,
}

/// The modal's state while it is mounted.
#[derive(Default)]
pub struct RestoreModal {
    pub motion: ModalMotion,
    /// The save (kept while the modal leaves).
    save: Option<CloudSave>,
    platform: String,
    targets: Vec<RestoreTarget>,
    selected: Option<String>,
    format: Option<FormatState>,
    busy: bool,
    generation: u64,
    /// The focus moves on the next frame whenever the save or the selected
    /// target changes: requests made and the last one run (a late frame of
    /// the first must not eat the next).
    focus_requested: u64,
    focus_done: u64,
}

/// Runs `f` on the caller's state, then redraws.
fn with<R: Default>(
    access: &StateAccess,
    cx: &mut App,
    f: impl FnOnce(&mut RestoreModal) -> R,
) -> R {
    let mut out = R::default();
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            out = f(access(root));
            cx.notify();
        });
    }
    out
}

fn is_memory_card(platform: &str) -> bool {
    matches!(platform, "ps1" | "ps2")
}

/// A focus id token: every character but an ASCII letter, a digit, `_` or
/// `-` becomes `-` (one per UTF-16 unit), lower case.
fn token(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c.to_ascii_lowercase());
        } else {
            for _ in 0..c.len_utf16() {
                out.push('-');
            }
        }
    }
    out
}

/// A target's focus id.
fn target_id(card: &str) -> String {
    format!("emulation-cloud-restore-target-{}", token(card))
}

/// The last part of a path, split at `/` and `\`.
fn basename(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// The test run's memory card folder: only one inside `hydra-bp-fixtures`;
/// `None` outside test mode.
fn test_cards() -> Option<Option<std::path::PathBuf>> {
    hydra_core::test_mode::account_writes_blocked().then(|| {
        std::env::var_os("HYDRA_DEV_MEMCARD_DIR")
            .map(std::path::PathBuf::from)
            .filter(|path| {
                path.components()
                    .any(|part| part.as_os_str().eq_ignore_ascii_case("hydra-bp-fixtures"))
            })
    })
}

/// Opens the modal for `save` and loads its targets.
pub fn open(props: &Props, save: CloudSave, platform: String, cx: &mut App) {
    let metadata = save.metadata.clone();
    let generation = with(&props.access, cx, |r| {
        r.generation += 1;
        r.save = Some(save);
        r.platform = platform.clone();
        r.targets.clear();
        r.selected = None;
        r.format = None;
        r.busy = false;
        r.focus_requested += 1;
        r.motion.set_visible(true, Instant::now());
        r.generation
    });
    let db = crate::app::db();
    let downloads = crate::emulation_saves::downloads_path();
    let access = props.access.clone();
    crate::ui_thread::spawn(
        "bp-cloud-restore-targets",
        move || restore_targets(&db, &platform, metadata.as_ref(), &downloads),
        move |targets, cx| {
            let selected = with(&access, cx, |r| {
                if r.generation != generation {
                    return None;
                }
                r.targets = targets;
                r.targets.first().map(|t| t.card_file_path.clone())
            });
            if let Some(card) = selected {
                select(&access, card, cx);
            }
        },
    );
}

/// Test runs only: `HYDRA_DEV_OPEN_RESTORE=<layer id>` opens that modal
/// once per process, for the first save its caller lists, as the caller's
/// opener would (the openers read "Restore", and a test never presses a
/// control so labelled). The caller then calls [`open`].
pub fn dev_open_due(layer_id: &str) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    hydra_core::test_mode::account_writes_blocked()
        && !DONE.load(Ordering::Relaxed)
        && std::env::var("HYDRA_DEV_OPEN_RESTORE").is_ok_and(|v| v == layer_id)
        && !DONE.swap(true, Ordering::Relaxed)
}

/// Closes the modal.
pub fn close(access: &StateAccess, cx: &mut App) {
    with(access, cx, |r| r.motion.set_visible(false, Instant::now()));
}

/// The restore targets; in a test run only the fixture cards.
fn restore_targets(
    db: &hydra_db::Db,
    platform: &str,
    metadata: Option<&serde_json::Value>,
    downloads: &std::path::Path,
) -> Vec<RestoreTarget> {
    if !hydra_core::test_mode::account_writes_blocked() {
        return hydra_emulators::emulation_saves::restore_targets(
            db, platform, metadata, downloads,
        );
    }
    let (Some(Some(dir)), Some(console)) = (test_cards(), Console::from_platform(platform)) else {
        log::info!(
            "test mode: no restore targets (HYDRA_DEV_MEMCARD_DIR unset or not a card platform)"
        );
        return Vec::new();
    };
    let mut cards: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|e| {
                        console
                            .pick_extensions()
                            .iter()
                            .any(|x| e.eq_ignore_ascii_case(x))
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    cards.sort();
    cards
        .into_iter()
        .map(|p| {
            let path = p.to_string_lossy().into_owned();
            RestoreTarget {
                card_label: basename(&path),
                card_file_path: path,
            }
        })
        .collect()
}

/// Selects `card`, then reads its format ("formatted" off the
/// memory-card platforms).
fn select(access: &StateAccess, card: String, cx: &mut App) {
    let Some((platform, generation)) = with(access, cx, |r| {
        // the same card: nothing changes
        if r.selected.as_deref() == Some(card.as_str()) {
            return None;
        }
        r.selected = Some(card.clone());
        r.format = None;
        r.focus_requested += 1;
        Some((r.platform.clone(), r.generation))
    }) else {
        return;
    };
    if !is_memory_card(&platform) {
        with(access, cx, |r| r.format = Some(FormatState::Formatted));
        return;
    }
    let target = card.clone();
    let access = access.clone();
    crate::ui_thread::spawn(
        "bp-cloud-restore-inspect",
        move || hydra_emulators::emulation_saves::inspect(&platform, &target),
        move |format, cx| {
            with(&access, cx, |r| {
                if r.generation == generation && r.selected.as_deref() == Some(card.as_str()) {
                    r.format = Some(format);
                }
            });
        },
    );
}

/// Opens the file explorer on `console`'s memory cards, in the folder its
/// emulator keeps them in when there is one. That folder is looked up
/// first: it doesn't open if `wanted` says no by then.
pub(in crate::big_picture) fn pick_cards(
    console: Console,
    mut options: FileExplorerOptions,
    wanted: impl Fn(&mut App) -> bool + 'static,
    cx: &mut App,
) {
    options.start_on_places = true;
    options.no_files = "No memory cards in this folder";
    options.filters = vec![hydra_core::file_explorer::FileFilter {
        name: console.pick_filter_name().into(),
        extensions: console
            .pick_extensions()
            .iter()
            .map(|extension| extension.to_string())
            .collect(),
    }];
    let system = match console {
        Console::Ps1 => "ps1",
        Console::Ps2 => "ps2",
    };
    let emulator = hydra_emulators::known::known_binary(system)
        .map(|known| hydra_emulators::known::binary_label(known.binary));
    let db = crate::app::db();
    crate::ui_thread::spawn_local(
        cx,
        move || {
            let config = hydra_emulators::config::get_emulator_config(&db, system);
            hydra_emulators::memcard::memcard_dirs(console, config.executable_path.as_deref())
                .into_iter()
                .find(|folder| folder.is_dir())
                .map(|folder| folder.to_string_lossy().into_owned())
        },
        move |folder, cx| {
            if !wanted(cx) {
                return;
            }
            if let (Some(folder), Some(emulator)) = (folder, emulator) {
                let name = tr_with(
                    "big_picture.file_explorer_cards_of",
                    &[("emulator", emulator.into())],
                );
                options.initial_path = Some(folder.clone());
                options.own_place = Some((name, folder));
            }
            file_explorer::pick(options, cx);
        },
    );
}

/// Pick a file: a card file joins the targets, selected.
fn pick_file(access: &StateAccess, region: &'static str, cx: &mut App) {
    let (platform, generation) = with(access, cx, |r| (r.platform.clone(), r.generation));
    let Some(console) = Console::from_platform(&platform) else {
        return;
    };
    let opener = file_explorer::Opener::new(region);
    let modal = access.clone();
    let wanted = move |cx: &mut App| {
        opener.is_there()
            && with(&modal, cx, |r| {
                r.generation == generation && r.motion.visible()
            })
    };
    let access = access.clone();
    let options = FileExplorerOptions {
        title: exact("Pick a memory card"),
        subtitle: Some(exact("The save is written to the card you choose.")),
        on_select: std::rc::Rc::new(move |chosen, cx| {
            file_explorer::close(&chosen, cx);
            let same = with(&access, cx, |r| {
                if r.generation != generation {
                    return false;
                }
                if !r.targets.iter().any(|t| t.card_file_path == chosen) {
                    r.targets.push(RestoreTarget {
                        // the label is the file's name
                        card_label: basename(&chosen),
                        card_file_path: chosen.clone(),
                    });
                }
                true
            });
            if same {
                select(&access, chosen, cx);
            }
        }),
        ..Default::default()
    };
    pick_cards(console, options, wanted, cx);
}

/// Restores the save into the selected target, then the caller's success
/// or error toast, its reload and the close.
fn confirm_restore(props: &Props, cx: &mut App) {
    let Some((platform, save, target)) = with(&props.access, cx, |r| {
        Some((r.platform.clone(), r.save.clone()?, r.selected.clone()?))
    }) else {
        return;
    };
    if hydra_core::test_mode::block("restoring a cloud save into a memory card") {
        return;
    }
    with(&props.access, cx, |r| r.busy = true);
    let unformatted_key = if platform == "ps2" {
        "settings.cloud_restore_unformatted_ps2"
    } else {
        "settings.cloud_restore_unformatted"
    };
    let handles = crate::emulation_saves::handles();
    let downloads = crate::emulation_saves::downloads_path();
    let props = props.clone();
    crate::ui_thread::spawn(
        "bp-cloud-restore",
        move || {
            hydra_emulators::emulation_saves::restore(
                &handles.api,
                &handles.db,
                crate::emulation_saves::http(),
                &hydra_emulators::emulation_saves::RestoreRequest {
                    platform: &platform,
                    save_id: &save.id,
                    object_id: save.object_id.as_deref(),
                    label: save.label.as_deref(),
                    target: &target,
                    metadata: save.metadata.as_ref(),
                    source_file_name: Some(save.file_name.as_str()),
                    downloads: &downloads,
                },
            )
        },
        move |result, cx| {
            with(&props.access, cx, |r| r.busy = false);
            if result.ok {
                toast::show_success(
                    tr(if result.reason == Some("manual-import-required") {
                        "settings.cloud_restore_wii_downloaded"
                    } else {
                        "settings.cloud_restore_success"
                    })
                    .to_string(),
                    (props.toast_options)(),
                    cx,
                );
                (props.on_restored)(cx);
                close(&props.access, cx);
            } else {
                toast::show_error(
                    tr(if result.reason == Some("unformatted") {
                        unformatted_key
                    } else {
                        "settings.cloud_restore_failed"
                    })
                    .to_string(),
                    (props.toast_options)(),
                    cx,
                );
            }
        },
    );
}

/// Text at `size` with `line-height: normal`.
fn line(size: f32) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
}

fn muted() -> gpui::Rgba {
    theme::rgba8(0x8e, 0x91, 0x9b, 1.)
}

/// One target's button.
fn render_target(
    access: &StateAccess,
    pick_id: &str,
    target: &RestoreTarget,
    first: bool,
    last: bool,
    selected: bool,
    pointer: bool,
) -> AnyElement {
    let id = target_id(&target.card_file_path);
    let visible = nav::is_focus_visible(&id);
    // up from the first target is blocked, down from the last goes to Pick
    let mut overrides = FocusOverrides::new();
    if first {
        overrides = overrides.with(FocusDirection::Up, FocusOverrideTarget::Block);
    }
    if last {
        overrides = overrides.with(FocusDirection::Down, FocusOverrideTarget::item(pick_id));
    }
    let card = target.card_file_path.clone();
    let access = access.clone();
    let mut focus = FocusItem::new(id.clone())
        .label(target.card_label.clone())
        .on_click(Handler::new(move |_, cx| select(&access, card.clone(), cx)));
    if first || last {
        focus = focus.navigation_overrides(overrides);
    }
    // the primary colour is white in Big Picture: 10% white over #0d0d0d
    // is 0.1 * 255 + 0.9 * 13 = 37.2
    let background = if selected {
        theme::rgba8(37, 37, 37, 1.)
    } else {
        theme::rgba8(0x0d, 0x0d, 0x0d, 1.)
    };
    focus
        .wrap(
            div()
                .id(SharedString::from(id))
                .relative()
                .flex()
                .flex_col()
                .gap(px(2.))
                .w_full()
                .bg(background)
                .border_1()
                .border_color(if selected {
                    theme::primary()
                } else {
                    theme::rgba8(0x1c, 0x1c, 0x1c, 1.)
                })
                .rounded(px(8.))
                .px(px(12.))
                .py(px(10.))
                .when(pointer, |d| d.cursor_pointer())
                .child(
                    line(14.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::rgba8(0xfa, 0xfa, 0xfa, 1.))
                        .child(target.card_label.clone()),
                )
                .child(
                    line(12.)
                        .text_color(muted())
                        .child(target.card_file_path.clone()),
                )
                // focus visible: a 1px primary ring on each side of the
                // border
                .when(visible, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(-2.))
                            .left(px(-2.))
                            .right(px(-2.))
                            .bottom(px(-2.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(theme::primary()),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .rounded(px(7.))
                            .border_1()
                            .border_color(theme::primary()),
                    )
                }),
        )
        .into_any_element()
}

impl RestoreModal {
    /// The modal while it shows (the caller puts it in the modal layer).
    pub fn render(&self, props: &Props, window: &mut Window) -> Option<AnyElement> {
        let viewport_w = f32::from(window.viewport_size().width);
        let memory_card = is_memory_card(&self.platform);
        // the unformatted hint's string
        let ps2 = self.platform == "ps2";
        if self.focus_requested != self.focus_done && self.motion.visible() {
            let target = self
                .selected
                .as_deref()
                .map(target_id)
                .unwrap_or_else(|| props.pick_id.to_string());
            let request = self.focus_requested;
            let access = props.access.clone();
            window.on_next_frame(move |window, cx| {
                // a newer request (a target selected since) runs on its own
                // frame
                let current = with(&access, cx, |r| {
                    let current = r.focus_requested == request;
                    if current {
                        r.focus_done = request;
                    }
                    current
                });
                if current {
                    nav::request_focus_when_available(&target, window);
                }
            });
        }
        let pointer = nav::pointer_events();
        let targets = self.targets.clone();
        let selected = self.selected.clone();
        let unformatted = self.format == Some(FormatState::Unformatted);
        let can_restore = selected.is_some() && self.format.is_some() && !unformatted;
        let busy = self.busy;
        let props = props.clone();
        let close_access = props.access.clone();
        let mut style = ModalStyle::default();
        if props.settings_modal_class {
            // the settings modal width
            style.width = 820f32.min(viewport_w - 64.);
        }
        Modal {
            layer_id: props.layer_id.into(),
            title: tr(if memory_card {
                "settings.cloud_restore_title"
            } else {
                "settings.cloud_restore_emulator_title"
            }),
            description: Some(tr(if memory_card {
                "settings.cloud_restore_description"
            } else {
                "settings.cloud_restore_emulator_description"
            })),
            initial_focus_id: None,
            on_close: Handler::new(move |_, cx| close(&close_access, cx)),
            close_on_backdrop: true,
            close_on_b: true,
            busy: false,
            style,
            cover_image: None,
        }
        .render(&self.motion, window, move |window| {
            Group::vertical(props.region_id).scope(|| {
                let count = targets.len();
                let list: AnyElement = if targets.is_empty() {
                    // no targets
                    line(13.)
                        .text_color(muted())
                        .child(tr(if memory_card {
                            "settings.cloud_restore_no_cards"
                        } else {
                            "settings.cloud_restore_no_destination"
                        }))
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(targets.iter().enumerate().map(|(index, target)| {
                            render_target(
                                &props.access,
                                props.pick_id,
                                target,
                                index == 0,
                                index + 1 == count,
                                selected.as_deref() == Some(target.card_file_path.as_str()),
                                pointer,
                            )
                        }))
                        .into_any_element()
                };
                // the targets: padding 4, max height 280 (it scrolls only
                // past that)
                let list_box = div()
                    .id("emu-save-modal-targets")
                    .p(px(4.))
                    .max_h(px(280.))
                    .when(count > 4, |d| d.overflow_y_scroll())
                    .child(list);
                let hint = unformatted.then(|| {
                    // the hint: 13px / 1.4, the warning colour #e3b341
                    div()
                        .text_size(px(13.))
                        .line_height(px(13. * 1.4))
                        .text_color(theme::rgba8(0xe3, 0xb3, 0x41, 1.))
                        .child(tr(if ps2 {
                            "settings.cloud_restore_unformatted_ps2"
                        } else {
                            "settings.cloud_restore_unformatted"
                        }))
                });
                // up from the buttons: the selected target
                let overrides = selected.as_deref().map(|card| {
                    FocusOverrides::new().with(
                        FocusDirection::Up,
                        FocusOverrideTarget::item(target_id(card)),
                    )
                });
                // the buttons' focus ring: the primary colour, 1px
                let pick = memory_card.then(|| {
                    let (access, region) = (props.access.clone(), props.region_id);
                    let mut b = Button::new(props.pick_id, tr("settings.cloud_restore_pick_file"))
                        .variant(Variant::Secondary)
                        .ring_color(theme::primary())
                        .disabled(busy)
                        .on_click(Handler::new(move |_, cx| pick_file(&access, region, cx)));
                    if let Some(o) = overrides.clone() {
                        b = b.navigation_overrides(o);
                    }
                    b.render(window)
                });
                let mut confirm = Button::new(
                    props.confirm_id,
                    tr(if memory_card {
                        "settings.cloud_restore_confirm"
                    } else {
                        "settings.cloud_restore_emulator_confirm"
                    }),
                )
                .ring_color(theme::primary())
                .loading(busy)
                .disabled(!can_restore)
                .on_click({
                    let props = props.clone();
                    Handler::new(move |_, cx| confirm_restore(&props, cx))
                });
                if let Some(o) = overrides {
                    confirm = confirm.navigation_overrides(o);
                }
                let confirm = confirm.render(window);
                let actions = Group::horizontal(props.actions_region_id).scope(|| {
                    // the actions: centred, 16px apart
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(16.))
                        .children(pick)
                        .child(confirm)
                        .into_any_element()
                });
                // the body: a column, gap 16, min width 420; its text is
                // drawn grayscale
                div()
                    .grayscale_text()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .min_w(px(420.))
                    .child(nav::elements::region_probe(props.region_id))
                    .child(list_box)
                    .children(hint)
                    .child(actions)
                    .into_any_element()
            })
        })
    }
}
