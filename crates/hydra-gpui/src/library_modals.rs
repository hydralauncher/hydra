//! The library's own modals: "Add game" (a custom game) and the scan games
//! modal with its state: a scan and its result outlive the modal and the
//! page, and the scan's notification opens the modal again.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MotionDurationExt, ParentElement, Render,
    RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::scan::{self, Ambiguous, FoundGame, ScanResult};
use hydra_media::images::{self as media, Op};

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::scroll_area::{Thumb, scrollbar_track};
use crate::components::smooth_wheel::SmoothWheel;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, checkbox::checkbox, toast};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    CustomGame,
    Scan,
}

#[derive(Default)]
struct Scan {
    /// "automatic" (Windows) | "manual"
    manual: bool,
    add_to_library: bool,
    folders: Vec<String>,
    scanning: bool,
    cancel: Option<Arc<AtomicBool>>,
    result: Option<ScanResult>,
    pending: Vec<Ambiguous>,
    /// executable path -> picked object id
    picks: HashMap<String, String>,
    resolving: bool,
    resolved: Vec<FoundGame>,
}

pub struct LibraryModals {
    kind: Option<(Kind, ModalAnim)>,
    /// The custom game's executable (the title follows it until edited).
    custom_path: String,
    custom_title: Entity<EditableTextState>,
    custom_adding: bool,
    /// The title as set from the executable (edits away from it stick).
    auto_title: String,
    scan: Scan,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    focus: FocusHandle,
    _sub: gpui::Subscription,
}

struct LibraryModalsGlobal(Entity<LibraryModals>);

impl Global for LibraryModalsGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let title = text_state(cx);
        let sub = cx.subscribe(&title, |_: &mut LibraryModals, _, _: &TextChanged, cx| {
            cx.notify()
        });
        LibraryModals {
            kind: None,
            custom_path: String::new(),
            custom_title: title,
            custom_adding: false,
            auto_title: String::new(),
            scan: Scan {
                manual: !cfg!(windows),
                add_to_library: true,
                ..Default::default()
            },
            icons: HashMap::new(),
            focus: cx.focus_handle(),
            _sub: sub,
        }
    });
    cx.set_global(LibraryModalsGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<LibraryModals>> {
    cx.try_global::<LibraryModalsGlobal>().map(|g| g.0.clone())
}

/// The library's "Add game".
pub fn open_custom_game(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        m.custom_path.clear();
        m.auto_title.clear();
        m.custom_adding = false;
        let title = m.custom_title.clone();
        title.update(cx, |t, cx| t.emplace("", cx));
        m.kind = Some((Kind::CustomGame, ModalAnim::opening()));
        cx.notify();
    });
}

/// Opens the scan modal (the library toolbar, or `?openScanModal=true`).
pub fn open_scan(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        if m.kind
            .as_ref()
            .is_some_and(|(k, a)| *k == Kind::Scan && !a.closing)
        {
            return;
        }
        m.kind = Some((Kind::Scan, ModalAnim::opening()));
        cx.notify();
    });
}

/// A scan is running: the toolbar's sync icon spins meanwhile.
pub fn is_scanning(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).scan.scanning)
}

const LIST_PADDING: f32 = 16.;
const LIST_RADIUS: f32 = 4.;
const SCROLLBAR_GUTTER: f32 = 9.;
const SIZE_EPSILON: f32 = 0.5;

fn list_box(
    id: &'static str,
    limit: f32,
    gap: f32,
    rows: Vec<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (scroll, wheel, thumb) = window
        .use_keyed_state(SharedString::from(format!("{id}-scroll")), cx, |_, _| {
            (ScrollHandle::new(), SmoothWheel::new(), Thumb::default())
        })
        .read(cx)
        .clone();
    if let Some(to) = thumb.take_pending() {
        scroll.set_offset(gpui::point(px(0.), px(-to)));
    }
    let max = f32::from(scroll.max_offset().y).max(0.0);
    let track = f32::from(scroll.bounds().size.height);
    let offset = (-f32::from(scroll.offset().y)).clamp(0.0, max);
    let overflows = max > SIZE_EPSILON && track > 0.0;
    let measured = scroll.clone();
    div()
        .relative()
        .rounded(px(LIST_RADIUS))
        .bg(hex(theme::DARK_BACKGROUND))
        .overflow_hidden()
        .child(
            div()
                .id(id)
                .max_h(px(limit))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .p(px(LIST_PADDING))
                .when(overflows, |d| d.pr(px(LIST_PADDING + SCROLLBAR_GUTTER)))
                .flex()
                .flex_col()
                .gap(px(gap))
                .children(rows),
        )
        .child(wheel.layer(scroll))
        .child(
            canvas(
                move |_, window, _| {
                    let now_max = f32::from(measured.max_offset().y).max(0.0);
                    let now_track = f32::from(measured.bounds().size.height);
                    if (now_max - max).abs() > SIZE_EPSILON
                        || (now_track - track).abs() > SIZE_EPSILON
                    {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .when(overflows, |d| {
            d.child(div().absolute().top_0().right_0().child(scrollbar_track(
                track,
                track + max,
                offset,
                max,
                thumb,
                LIST_RADIUS,
            )))
        })
        .into_any_element()
}

/// The result's summary: the games added and linked.
fn summary(added: usize, linked: usize) -> SharedString {
    let count = |key: &str, n: usize| app::i18n().t_count(key, n as f64, &[]);
    let added_text = count("header.scan_games_result_added", added);
    let linked_text = count("header.scan_games_result_linked", linked);
    if added == 0 {
        return linked_text.into();
    }
    if linked == 0 {
        return added_text.into();
    }
    tr_with(
        "header.scan_games_result_summary",
        &[("added", added_text.into()), ("linked", linked_text.into())],
    )
}

impl LibraryModals {
    /// Closes whichever modal is up (a scan keeps running).
    fn close(&mut self, cx: &mut Context<Self>) {
        let Some((kind, anim)) = self.kind.as_mut() else {
            return;
        };
        if *kind == Kind::CustomGame && self.custom_adding {
            return;
        }
        match *kind {
            Kind::CustomGame => {
                self.custom_path.clear();
                self.auto_title.clear();
            }
            // no folders, and the default scan mode
            Kind::Scan => {
                self.scan.folders.clear();
                self.scan.manual = !cfg!(windows);
            }
        }
        anim.close();
        cx.notify();
    }

    // ---- Add game ------------------------------------------------------------------

    /// Picks the executable.
    fn browse_executable(&mut self, cx: &mut Context<Self>) {
        let label = tr("sidebar.custom_game_modal_executable").to_string();
        let all = tr("game_details.all_files").to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-executable",
            move || {
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return Some(PathBuf::from(path));
                }
                let dialog = if cfg!(target_os = "linux") {
                    crate::services::file_dialog::FileDialog::new()
                        .add_filter(
                            &label,
                            &[
                                "exe", "lnk", "bat", "cmd", "AppImage", "sh", "x86_64", "x86",
                                "run", "bin",
                            ],
                        )
                        .add_filter(&all, &["*"])
                } else {
                    crate::services::file_dialog::FileDialog::new().add_filter(
                        &label,
                        &["exe", "msi", "bat", "cmd", "app", "deb", "rpm", "dmg"],
                    )
                };
                dialog.pick_file()
            },
            move |picked, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |m, cx| {
                    let selected = picked.to_string_lossy().into_owned();
                    m.custom_path = selected.clone();
                    let name = m.custom_title.read(cx).as_str().to_string();
                    // the title follows the executable until edited
                    if name.trim().is_empty() || name == m.auto_title {
                        let title = scan::title_from_executable(&selected);
                        m.auto_title = title.clone();
                        let state = m.custom_title.clone();
                        state.update(cx, |t, cx| t.emplace(&title, cx));
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Adds the custom game.
    fn add_custom_game(&mut self, cx: &mut Context<Self>) {
        let title = self.custom_title.read(cx).as_str().trim().to_string();
        let path = self.custom_path.clone();
        if title.is_empty() || path.trim().is_empty() {
            toast::error(tr("sidebar.custom_game_modal_fill_required"), cx);
            return;
        }
        self.custom_adding = true;
        cx.notify();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "add-custom-game",
            move || {
                let added = scan::add_custom_game(&db, &title, &path).map_err(|e| e.to_string())?;
                crate::services::custom_icons::assign(&db, &format!("custom:{}", added.0));
                Ok::<_, String>(added)
            },
            move |result, cx| {
                let _ = weak.update(cx, |m, cx| {
                    m.custom_adding = false;
                    match result {
                        Ok((object_id, title)) => {
                            toast::success(tr("sidebar.custom_game_modal_success"), cx);
                            crate::shell::reload_library(cx);
                            crate::shell::navigate(
                                crate::nav::GameRoute {
                                    shop: "custom".into(),
                                    object_id,
                                    title,
                                }
                                .path(),
                                cx,
                            );
                            m.close(cx);
                        }
                        Err(error) => {
                            log::error!("Failed to add custom game: {error}");
                            toast::error(error, cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn render_custom(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let adding = self.custom_adding;
        let valid = !self.custom_title.read(cx).as_str().trim().is_empty()
            && !self.custom_path.trim().is_empty();
        let labeled = |label: SharedString, field: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    // the field's label
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(theme::BODY))
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::TEXT_FIELD_LABEL,
                            )
                        })
                        .child(label),
                )
                .child(field)
        };
        // the read-only path field
        let path_field = div()
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(theme::BODY_SIZE))
            .map(|d| {
                if self.custom_path.is_empty() {
                    d.text_color(hex(0x757575))
                        .child(tr("sidebar.custom_game_modal_select_executable"))
                } else {
                    d.text_color(hex(theme::MUTED))
                        .child(self.custom_path.clone())
                }
            });
        div()
            .min_w(px(500.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(labeled(
                        tr("sidebar.custom_game_modal_executable_path"),
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(path_field)
                            .child(
                                button("custom-browse", ButtonTheme::Outline)
                                    .glyph("file-directory", 16.)
                                    .label(tr("sidebar.custom_game_modal_browse"))
                                    .disabled(adding)
                                    .on_click(cx.listener(|m, _, _, cx| m.browse_executable(cx))),
                            )
                            .into_any_element(),
                    ))
                    .child(labeled(
                        tr("sidebar.custom_game_modal_title"),
                        div()
                            .when(adding, |d| d.opacity(theme::DISABLED_OPACITY))
                            .child(text_field(
                                "custom-title",
                                &self.custom_title,
                                tr("sidebar.custom_game_modal_enter_title"),
                                FieldTheme::Dark,
                            ))
                            .into_any_element(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(16.))
                    .child(
                        button("custom-cancel", ButtonTheme::Outline)
                            .label(tr("sidebar.custom_game_modal_cancel"))
                            .disabled(adding)
                            .on_click(cx.listener(|m, _, _, cx| m.close(cx))),
                    )
                    .child(
                        button("custom-add", ButtonTheme::Primary)
                            .label(if adding {
                                tr("sidebar.custom_game_modal_adding")
                            } else {
                                tr("sidebar.custom_game_modal_add")
                            })
                            .disabled(adding || !valid)
                            .on_click(cx.listener(|m, _, _, cx| m.add_custom_game(cx))),
                    ),
            )
            .into_any_element()
    }

    // ---- Scan games ----------------------------------------------------------------

    fn add_folders(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-scan-folders",
            // a picker for one or more folders
            || {
                // HYDRA_DEV_PICK_FOLDERS answers the dialog in scripted runs
                if let Some(paths) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                    return std::env::split_paths(&paths).collect();
                }
                crate::services::file_dialog::FileDialog::new()
                    .pick_folders()
                    .unwrap_or_default()
            },
            move |picked, cx| {
                let _ = weak.update(cx, |m, cx| {
                    for folder in picked {
                        let folder = folder.to_string_lossy().into_owned();
                        if !m.scan.folders.contains(&folder) {
                            m.scan.folders.push(folder);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Starts the scan.
    fn start_scan(&mut self, cx: &mut Context<Self>) {
        if self.scan.scanning {
            return;
        }
        let manual = !cfg!(windows) || self.scan.manual;
        let add_to_library = self.scan.add_to_library;
        let folders: Vec<PathBuf> = if manual {
            self.scan.folders.iter().map(PathBuf::from).collect()
        } else {
            Vec::new()
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan.scanning = true;
        self.scan.cancel = Some(cancel.clone());
        self.scan.result = None;
        self.scan.pending.clear();
        self.scan.picks.clear();
        self.scan.resolved.clear();
        cx.notify();
        // the library's toolbar icon starts turning
        cx.refresh_windows();
        // the downloads folder: the preference, else the system Downloads folder
        let downloads = (!manual)
            .then(|| {
                crate::services::prefs::get()
                    .get("downloadsPath")
                    .and_then(serde_json::Value::as_str)
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(crate::services::prefs::default_downloads_path)
            })
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "scan-games",
            move || {
                let result = scan::run(
                    &db,
                    &api,
                    &folders,
                    !manual,
                    add_to_library,
                    downloads,
                    &cancel,
                )
                .map_err(|e| e.to_string());
                if let Ok(result) = &result {
                    crate::services::achievements::after_scan(&result.linked, &result.added);
                }
                (result, cancel.load(Ordering::Relaxed))
            },
            move |(result, cancelled), cx| {
                let _ = weak.update(cx, |m, cx| m.finish_scan(result, cancelled, cx));
            },
        );
    }

    fn finish_scan(
        &mut self,
        result: Result<ScanResult, String>,
        cancelled: bool,
        cx: &mut Context<Self>,
    ) {
        // the scan changed the library
        crate::shell::reload_library(cx);
        match result {
            Ok(result) => {
                if !cancelled {
                    let (title, description) = scan::notification_keys(
                        result.added.len(),
                        result.linked.len(),
                        result.ambiguous.len(),
                    );
                    crate::services::notify::create_local(
                        "SCAN_GAMES_COMPLETE",
                        &tr(&format!("notifications.{title}")),
                        &tr_with(
                            &format!("notifications.{description}"),
                            &[
                                ("added", result.added.len().to_string().into()),
                                ("linked", result.linked.len().to_string().into()),
                                ("pending", result.ambiguous.len().to_string().into()),
                            ],
                        ),
                        None,
                        Some("/library?openScanModal=true"),
                    );
                }
                self.scan.pending = result.ambiguous.clone();
                self.scan.result = Some(result);
            }
            // a failed scan: the modal goes back to its options
            Err(error) => log::error!("[ScanInstalledGames] {error}"),
        }
        self.scan.scanning = false;
        self.scan.cancel = None;
        cx.notify();
        cx.refresh_windows();
    }

    /// Adds the picked games for the ambiguous executables.
    fn confirm_picks(&mut self, cx: &mut Context<Self>) {
        let picks: Vec<(String, String)> = self
            .scan
            .picks
            .iter()
            .map(|(path, id)| (id.clone(), path.clone()))
            .collect();
        self.scan.resolving = true;
        cx.notify();
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "scan-add-picks",
            move || {
                let added = scan::add_picks(&db, &api, &picks);
                crate::services::achievements::after_scan(&[], &added);
                added
            },
            move |added, cx| {
                if !added.is_empty() {
                    crate::shell::reload_library(cx);
                }
                let _ = weak.update(cx, |m, cx| {
                    m.scan.resolved = added;
                    m.scan.resolving = false;
                    m.scan.pending.clear();
                    cx.notify();
                });
            },
        );
    }

    /// A game's 32px icon (or a choice's 16px one), loaded once.
    fn icon(
        &mut self,
        url: Option<&str>,
        cx: &mut Context<Self>,
    ) -> (Option<Arc<RenderImage>>, bool) {
        let Some(url) = url.filter(|u| !u.is_empty()) else {
            return (None, false);
        };
        if let Some(image) = self.icons.get(url) {
            return (image.clone(), true);
        }
        self.icons.insert(url.to_string(), None);
        let key = url.to_string();
        let device = (32.0 * app::scale()).ceil() as u32;
        let weak = cx.entity().downgrade();
        app::loader().run(move |http| {
            let source: media::Source = key.clone().into();
            let Some(decoded) = media::fetch(http, &source).and_then(|b| media::open_bytes(&b))
            else {
                return;
            };
            let pixels = media::to_pixels(decoded, Op::MaxWidth(device));
            let image = Arc::new(RenderImage::new(vec![::image::Frame::new(
                pixels.into_bgra(),
            )]));
            ui_thread::invoke(move |cx| {
                let _ = weak.update(cx, |m, cx| {
                    m.icons.insert(key, Some(image));
                    cx.notify();
                });
            });
        });
        // nothing shows until it loads, on the 32px placeholder square
        (None, true)
    }

    fn game_row(&mut self, game: &FoundGame, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let (image, _) = self.icon(game.icon_url.as_deref(), cx);
        let has_icon = game.icon_url.as_deref().is_some_and(|u| !u.is_empty());
        div()
            .flex()
            .flex_col()
            .when(!last, |d| d.pb(px(9.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(hex(theme::BACKGROUND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| match (has_icon, image) {
                                (true, Some(i)) => {
                                    d.child(crate::components::cover::cover_rounded(i, 4.0))
                                }
                                (true, None) => d,
                                (false, _) => d.child(
                                    svg()
                                        .path(icon("device-desktop"))
                                        .size(px(16.))
                                        .text_color(hex(theme::BODY)),
                                ),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(game.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(game.executable_path.clone()),
                            ),
                    ),
            )
            .when(!last, |d| {
                d.child(div().mt(px(8.)).h(px(1.)).bg(theme::border()))
            })
            .into_any_element()
    }

    fn render_scan(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let windows = cfg!(windows);
        let manual = !windows || self.scan.manual;
        let has_result = self.scan.result.is_some();
        let scanning = self.scan.scanning;
        let picking = has_result && !self.scan.pending.is_empty();
        let mut body = div().min_w(px(400.)).flex().flex_col().gap(px(24.));
        // the options before a scan
        if !has_result && !scanning && windows {
            let option = |id: &'static str,
                          label: SharedString,
                          active: bool,
                          set_manual: bool,
                          cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .flex_1()
                    .h(px(35.))
                    .rounded(px(4.))
                    .bg(if active {
                        hex(theme::BACKGROUND)
                    } else {
                        white(0.0)
                    })
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(if active {
                        hex(theme::BODY)
                    } else {
                        hex(theme::MUTED)
                    })
                    .hover(|s| s.text_color(hex(theme::BODY)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.scan.manual = set_manual;
                        cx.notify();
                    }))
                    .child(label)
            };
            body = body.child(
                div()
                    .h(px(43.))
                    .rounded(px(4.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .p(px(4.))
                    .flex()
                    .gap(px(4.))
                    .child(option(
                        "scan-auto",
                        tr("header.scan_games_mode_automatic"),
                        !self.scan.manual,
                        false,
                        cx,
                    ))
                    .child(option(
                        "scan-manual",
                        tr("header.scan_games_mode_manual"),
                        self.scan.manual,
                        true,
                        cx,
                    )),
            );
        }
        if !has_result && !scanning && manual {
            let folders = self.scan.folders.clone();
            let folder_list = (!folders.is_empty()).then(|| {
                let rows: Vec<AnyElement> = folders
                    .into_iter()
                    .enumerate()
                    .map(|(i, folder)| {
                        let remove = folder.clone();
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(folder),
                            )
                            .child(
                                div()
                                    .id(("scan-folder-remove", i))
                                    .group(SharedString::from(format!("scan-folder-{i}")))
                                    .size(px(22.))
                                    .flex_none()
                                    .rounded(px(4.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(theme::border()))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |m, _, _, cx| {
                                        m.scan.folders.retain(|f| *f != remove);
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .path(icon("x-14"))
                                            .size(px(14.))
                                            .text_color(hex(theme::MUTED))
                                            .group_hover(
                                                SharedString::from(format!("scan-folder-{i}")),
                                                |s| s.text_color(hex(theme::BODY)),
                                            ),
                                    ),
                            )
                            .into_any_element()
                    })
                    .collect();
                list_box("scan-folders", 160., 8., rows, window, cx)
            });
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(tr("header.scan_games_folders_title")),
                            )
                            .child(
                                button("scan-add-folder", ButtonTheme::Outline)
                                    .glyph("file-directory-14", 14.)
                                    .label(tr("header.scan_games_add_folder"))
                                    .on_click(cx.listener(|m, _, _, cx| m.add_folders(cx))),
                            ),
                    )
                    .map(|d| match folder_list {
                        Some(list) => d.child(list),
                        None => d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(tr("header.scan_games_folders_hint_manual")),
                        ),
                    }),
            );
        }
        if !has_result && !scanning {
            body = body.child(
                checkbox(
                    "scan-add-to-library",
                    self.scan.add_to_library,
                    tr("header.scan_games_add_to_library"),
                    false,
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    m.scan.add_to_library = !m.scan.add_to_library;
                    cx.notify();
                })),
            );
        }
        // scanning: the sync icon turning (2s linear)
        if scanning && !has_result {
            window.request_animation_frame();
            let turn = (app::now_ms() % 2000) as f32 / 2000.0 * std::f32::consts::TAU;
            body = body.child(
                div()
                    .py(px(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        svg()
                            .path(icon("sync-24"))
                            .size(px(24.))
                            .text_color(hex(theme::MUTED))
                            .with_transformation(gpui::Transformation::rotate(gpui::radians(turn))),
                    )
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(tr("header.scan_games_in_progress")),
                    )
                    .child(
                        div()
                            .max_w(px(320.))
                            .text_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("header.scan_games_in_progress_hint")),
                    ),
            );
        }
        // ambiguous executables: pick the game each executable is
        if picking {
            let pending = self.scan.pending.clone();
            let count = pending.len();
            let mut rows: Vec<AnyElement> = Vec::new();
            for (i, m) in pending.iter().enumerate() {
                let mut choices: Vec<AnyElement> = Vec::new();
                for (j, c) in m.choices.iter().enumerate() {
                    let picked = self.scan.picks.get(&m.executable_path) == Some(&c.object_id);
                    let (image, has_icon) = self.icon(c.icon_url.as_deref(), cx);
                    let (path, object_id) = (m.executable_path.clone(), c.object_id.clone());
                    choices.push(
                        div()
                            .id(SharedString::from(format!("scan-choice-{i}-{j}")))
                            .group(SharedString::from(format!("scan-choice-{i}-{j}")))
                            .h(px(34.))
                            .px(px(17.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if picked {
                                hex(theme::BODY)
                            } else {
                                theme::border()
                            })
                            .bg(if picked {
                                hex(theme::BACKGROUND)
                            } else {
                                white(0.0)
                            })
                            .transitions(|t| {
                                t.bg(millis(200).with_easing(ease))
                                    .border_color(millis(200).with_easing(ease))
                            })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.scan.picks.insert(path.clone(), object_id.clone());
                                cx.notify();
                            }))
                            .when(has_icon, |d| {
                                d.child(
                                    div()
                                        .size(px(16.))
                                        .rounded(px(4.))
                                        .overflow_hidden()
                                        .children(image.map(|i| {
                                            crate::components::cover::cover_rounded(i, 4.0)
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(if picked {
                                        hex(theme::BODY)
                                    } else {
                                        hex(theme::MUTED)
                                    })
                                    .group_hover(
                                        SharedString::from(format!("scan-choice-{i}-{j}")),
                                        |s| s.text_color(hex(theme::BODY)),
                                    )
                                    .child(c.title.clone()),
                            )
                            .into_any_element(),
                    );
                }
                rows.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .when(i + 1 < count, |d| d.pb(px(9.)))
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(m.executable_path.clone()),
                        )
                        // wrapping, 8px apart
                        .child(div().flex().flex_wrap().gap(px(8.)).children(choices))
                        .when(i + 1 < count, |d| {
                            d.child(div().mt(px(8.)).h(px(1.)).bg(theme::border()))
                        })
                        .into_any_element(),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::BODY))
                            .child(app::i18n().t_count(
                                "header.scan_games_ambiguous_title",
                                count as f64,
                                &[],
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("header.scan_games_ambiguous_hint")),
                    )
                    .child(list_box("scan-pending", 260., 16., rows, window, cx)),
            );
        }
        // the results: the summary and the games, or "no results"
        if has_result && !picking {
            let mut added: Vec<FoundGame> = self
                .scan
                .result
                .as_ref()
                .map(|r| r.added.clone())
                .unwrap_or_default();
            added.extend(self.scan.resolved.iter().cloned());
            let linked: Vec<FoundGame> = self
                .scan
                .result
                .as_ref()
                .map(|r| r.linked.clone())
                .unwrap_or_default();
            let games: Vec<FoundGame> = added.iter().chain(linked.iter()).cloned().collect();
            if games.is_empty() {
                body = body.child(
                    div()
                        .py(px(16.))
                        .text_center()
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(theme::MUTED))
                        .child(tr("header.scan_games_no_results")),
                );
            } else {
                let count = games.len();
                let rows: Vec<AnyElement> = games
                    .iter()
                    .enumerate()
                    .map(|(i, g)| self.game_row(g, i + 1 == count, cx))
                    .collect();
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(summary(added.len(), linked.len())),
                        )
                        .child(list_box("scan-games", 340., 8., rows, window, cx)),
                );
            }
        }
        // the actions
        let mut actions = div().flex().justify_end().gap(px(16.));
        if picking {
            actions = actions
                .child(
                    button("scan-skip", ButtonTheme::Outline)
                        .label(tr("header.scan_games_ambiguous_skip"))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.scan.pending.clear();
                            m.scan.picks.clear();
                            cx.notify();
                        })),
                )
                .child(
                    button("scan-confirm", ButtonTheme::Primary)
                        .label(tr("header.scan_games_ambiguous_confirm"))
                        .disabled(self.scan.resolving || self.scan.picks.is_empty())
                        .on_click(cx.listener(|m, _, _, cx| m.confirm_picks(cx))),
                );
        } else {
            actions = actions.child(
                button("scan-close", ButtonTheme::Outline)
                    .label(if has_result {
                        tr("header.scan_games_close")
                    } else if scanning {
                        tr("header.scan_games_hide")
                    } else {
                        tr("header.scan_games_cancel")
                    })
                    .on_click(cx.listener(|m, _, _, cx| m.close(cx))),
            );
            if !has_result && scanning {
                actions = actions.child(
                    button("scan-cancel", ButtonTheme::Danger)
                        .label(tr("header.scan_games_cancel_scan"))
                        .on_click(cx.listener(|m, _, _, cx| {
                            if let Some(cancel) = m.scan.cancel.as_ref() {
                                cancel.store(true, Ordering::Relaxed);
                            }
                            cx.notify();
                        })),
                );
            }
            if !has_result && !scanning {
                actions = actions.child(
                    button("scan-start", ButtonTheme::Primary)
                        .label(tr("header.scan_games_start"))
                        .disabled(manual && self.scan.folders.is_empty())
                        .on_click(cx.listener(|m, _, _, cx| m.start_scan(cx))),
                );
            }
            if has_result {
                actions = actions.child(
                    button("scan-again", ButtonTheme::Primary)
                        .label(tr("header.scan_games_scan_again"))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.scan.result = None;
                            m.scan.pending.clear();
                            m.scan.picks.clear();
                            m.scan.resolved.clear();
                            cx.notify();
                        })),
                );
            }
        }
        body.child(actions).into_any_element()
    }
}

impl Render for LibraryModals {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.kind.as_ref().is_some_and(|(_, a)| a.done(now)) {
            self.kind = None;
        }
        let Some((kind, _)) = self.kind.as_ref().map(|(k, a)| (*k, a.closing)) else {
            return div().into_any_element();
        };
        if self.kind.as_ref().is_some_and(|(_, a)| a.running(now)) {
            window.request_animation_frame();
        }
        let field_focused = self
            .custom_title
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        if !self.focus.contains_focused(window, cx) && !field_focused {
            window.focus(&self.focus, cx);
        }
        let body = match kind {
            Kind::CustomGame => self.render_custom(cx),
            Kind::Scan => self.render_scan(window, cx),
        };
        let (title, description) = match kind {
            Kind::CustomGame => (
                tr("sidebar.custom_game_modal"),
                Some(tr("sidebar.custom_game_modal_description")),
            ),
            Kind::Scan => (tr("header.scan_games_title"), None),
        };
        let weak = cx.entity().downgrade();
        // a click outside closes it, but not while scanning
        let scanning = self.scan.scanning;
        let on_close = move |_: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |m, cx| {
                if !(kind == Kind::Scan && scanning) {
                    m.close(cx);
                }
            });
        };
        let anim = &self.kind.as_ref().map(|(_, a)| a).unwrap();
        let frame = modal_frame(
            "library-modal",
            ModalSpec {
                title,
                description,
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            body,
            on_close,
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|m, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    m.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}

use gpui::Focusable;
