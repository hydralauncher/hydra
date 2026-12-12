//! The Downloads settings tab: the Behavior checkboxes and the download
//! sources (Sync All, Delete All, the source cards, the Delete All
//! confirmation).
//!
//! Sync All posts `/download-sources/sync` (a public read) and merges the
//! answer into this data folder's sources; Remove and Delete All also send
//! `DELETE /profile/download-sources` for a subscribed account (never
//! pressed in tests: it writes the account).

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px, relative,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_db::keys;
use hydra_i18n::Arg;
use serde_json::{Value, json};

use super::section::{CheckItem, checkbox_list, header_return, settings_section, text};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::download_source_card::{DownloadSourceCard, StatusTone};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::{outline_around_border, toast};
use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

pub const SEED_AFTER_DOWNLOAD_COMPLETE: &str = "seed-after-download-complete";
const EXTRACT_FILES_BY_DEFAULT: &str = "extract-files-by-default";
const SHOW_SPEED_IN_MEGABYTES: &str = "show-download-speed-in-megabytes";
const DELETE_ARCHIVES: &str = "delete-archive-files-after-extraction-by-default";
const CREATE_START_MENU_SHORTCUT: &str = "create-start-menu-shortcut";
const BEHAVIOR_REGION_ID: &str = "downloads-behavior-section-region";
const SOURCES_REGION_ID: &str = "downloads-sources-section-region";
const ACTIONS_REGION_ID: &str = "downloads-sources-actions-region";
const SYNC_BUTTON_ID: &str = "downloads-sources-sync-button";
const DELETE_ALL_BUTTON_ID: &str = "downloads-sources-delete-all-button";
const EMPTY_STATE_ID: &str = "downloads-sources-empty-state";
const SETTINGS_SIDEBAR_ITEM_ID: &str = "big-picture-sidebar-settings";

/// A stored download source.
#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    pub status: String,
    pub download_count: f64,
}

/// The Downloads tab's state (kept while Settings is mounted).
#[derive(Default)]
pub struct DownloadsState {
    pub sources: Vec<Source>,
    pub loaded: bool,
    /// The first read is under way.
    pub requested: bool,
    pub syncing: bool,
    pub removing: bool,
    pub confirm: ModalMotion,
    /// The 5s poll while a source is matching.
    polling: bool,
}

fn is_syncing_status(status: &str) -> bool {
    matches!(status, "PENDING_MATCHING" | "MATCHING")
}

/// A source status's label.
fn status_label(status: &str) -> &'static str {
    match status {
        "MATCHED" => "Up to Date",
        "FAILED" => "Error",
        "DEAD" => "Offline",
        _ => "Syncing",
    }
}

/// A source status's tone.
fn status_tone(status: &str) -> StatusTone {
    match status {
        "FAILED" | "DEAD" => StatusTone::Error,
        "MATCHED" => StatusTone::Success,
        _ => StatusTone::Default,
    }
}

/// A source's Remove button focus id.
fn remove_focus_id(id: &str) -> String {
    format!("downloads-sources-remove-{id}")
}

fn format_count(value: f64) -> String {
    let language = crate::app::i18n().language().to_string();
    hydra_bp_data::format::format_number(&language, value)
}

fn options_count_label(count: f64) -> SharedString {
    crate::app::tr_count(
        "big_picture.download_options_count",
        count,
        &[("formattedCount", Arg::from(format_count(count)))],
    )
}

fn settings_toast(message: Option<String>) -> ToastOptions<Handler> {
    ToastOptions {
        message,
        fallback_visual: Some(FallbackVisual::Settings),
        ..Default::default()
    }
}

/// The stored download sources, newest `createdAt` first (blocking).
fn read_sources() -> Vec<Source> {
    let mut list: Vec<Value> = crate::app::db()
        .values(keys::DOWNLOAD_SOURCES)
        .unwrap_or_default();
    let created = |v: &Value| {
        v.get("createdAt")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    list.sort_by_key(|v| std::cmp::Reverse(created(v)));
    list.iter()
        .map(|v| {
            let id = v
                .get("id")
                .map(|id| {
                    id.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| id.to_string())
                })
                .unwrap_or_default();
            let text = |key: &str| {
                v.get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            Source {
                id,
                name: text("name"),
                url: text("url"),
                status: text("status"),
                download_count: v.get("downloadCount").and_then(Value::as_f64).unwrap_or(0.),
            }
        })
        .collect()
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut DownloadsState, &mut App)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.downloads, cx);
            cx.notify();
        });
    }
}

/// Reads the sources again, then polls while one is matching.
pub fn refresh(cx: &mut App) {
    crate::ui_thread::spawn("bp-settings-sources", read_sources, |sources, cx| {
        let pending = sources.iter().any(|s| is_syncing_status(&s.status));
        let mut start_poll = false;
        with_state(cx, |state, _| {
            state.sources = sources;
            state.loaded = true;
            start_poll = pending && !state.polling;
            state.polling = pending;
        });
        if start_poll {
            poll(cx);
        }
    });
}

/// Reads the sources every 5s while one is matching.
fn poll(_cx: &mut App) {
    crate::ui_thread::spawn(
        "bp-settings-sources-poll",
        || std::thread::sleep(Duration::from_secs(5)),
        |_, cx| {
            let still = crate::big_picture::root().is_some_and(|root| {
                let page = &root.read(cx).pages.settings;
                page.downloads.polling && page.tab() == "downloads"
            });
            if still {
                crate::ui_thread::spawn("bp-settings-sources", read_sources, |sources, cx| {
                    let pending = sources.iter().any(|s| is_syncing_status(&s.status));
                    with_state(cx, |state, _| {
                        state.sources = sources;
                        state.polling = pending;
                    });
                    if pending {
                        poll(cx);
                    }
                });
            } else {
                with_state(cx, |state, _| state.polling = false);
            }
        },
    );
}

/// Sync All.
fn sync(cx: &mut App) {
    with_state(cx, |state, _| state.syncing = true);
    let (db, api) = (crate::app::db(), crate::app::api());
    crate::ui_thread::spawn(
        "bp-settings-sources-sync",
        move || {
            let stored: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
            let ids: Vec<Value> = stored.iter().filter_map(|s| s.get("id").cloned()).collect();
            let result = api.post(
                "/download-sources/sync",
                &json!({ "ids": ids }),
                hydra_core::api::Options::public(),
            );
            let updated = match result {
                Ok(Value::Array(updated)) => updated,
                Ok(_) => {
                    log::error!("Failed to sync download sources: the answer isn't a list");
                    return false;
                }
                Err(error) => {
                    log::error!("Failed to sync download sources: {error}");
                    return false;
                }
            };
            for source in updated {
                let Some(id) = source.get("id") else { continue };
                let key = id
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| id.to_string());
                let mut merged = stored
                    .iter()
                    .find(|s| s.get("id") == Some(id))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if let (Some(merged), Some(source)) = (merged.as_object_mut(), source.as_object()) {
                    for (k, v) in source {
                        merged.insert(k.clone(), v.clone());
                    }
                }
                let _ = db.put_in(keys::DOWNLOAD_SOURCES, &key, &merged);
            }
            true
        },
        |ok, cx| {
            with_state(cx, |state, _| state.syncing = false);
            refresh(cx);
            if ok {
                let language = crate::app::i18n().language().to_string();
                let now = chrono::Utc::now().timestamp_millis();
                let when = hydra_bp_data::format::format_date_time(&language, now);
                toast::show_success(
                    "Download sources synced successfully",
                    settings_toast(Some(format!("Last synced on {when}."))),
                    cx,
                );
            } else {
                toast::show_error("Failed to sync download sources", settings_toast(None), cx);
            }
        },
    );
}

/// Removes a source (or all): the account's copy for a subscribed user
/// (fire and forget), then this data folder's.
fn remove_blocking(subscribed: bool, all: bool, id: Option<&str>) -> bool {
    if subscribed {
        let api = crate::app::api();
        let mut query = format!("all={all}");
        if let Some(id) = id {
            query.push_str(&format!("&downloadSourceId={id}"));
        }
        let path = format!("/profile/download-sources?{query}");
        std::thread::spawn(move || {
            let _ = api.delete(&path, hydra_core::api::Options::default());
        });
    }
    let db = crate::app::db();
    if all {
        let keys: Vec<String> = db
            .entries::<Value>(keys::DOWNLOAD_SOURCES)
            .unwrap_or_default()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        keys.iter().all(|key| {
            db.delete_in(keys::DOWNLOAD_SOURCES, key)
                .map_err(|error| log::error!("Failed to remove download sources: {error}"))
                .is_ok()
        })
    } else if let Some(id) = id {
        db.delete_in(keys::DOWNLOAD_SOURCES, id)
            .map_err(|error| log::error!("Failed to remove the download source: {error}"))
            .is_ok()
    } else {
        true
    }
}

/// Signed in with an active subscription.
fn subscribed(cx: &App) -> bool {
    let session = crate::app::session(cx).read(cx);
    session.signed_in && session.has_subscription
}

/// Removes one source.
fn remove_source(id: String, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let sources = root.read(cx).pages.settings.downloads.sources.clone();
    let index = sources.iter().position(|s| s.id == id);
    let removed = index.map(|i| sources[i].clone());
    let next_focus = index.and_then(|i| {
        sources
            .get(i + 1)
            .or_else(|| i.checked_sub(1).and_then(|p| sources.get(p)))
            .map(|s| remove_focus_id(&s.id))
    });
    with_state(cx, |state, _| state.removing = true);
    let worker_id = id.clone();
    let subscribed = subscribed(cx);
    crate::ui_thread::spawn(
        "bp-settings-source-remove",
        move || remove_blocking(subscribed, false, Some(&worker_id)),
        move |ok, cx| {
            with_state(cx, |state, _| state.removing = false);
            refresh(cx);
            if !ok {
                toast::show_error("Failed to remove download source", settings_toast(None), cx);
                return;
            }
            match &removed {
                Some(source) => toast::show_success(
                    format!("{} was removed", source.name),
                    settings_toast(Some(
                        crate::app::tr_count(
                            "big_picture.download_options_unavailable",
                            source.download_count,
                            &[(
                                "formattedCount",
                                Arg::from(format_count(source.download_count)),
                            )],
                        )
                        .to_string(),
                    )),
                    cx,
                ),
                None => toast::show_success("Download source removed", settings_toast(None), cx),
            }
            // the focus, on the next frame
            let next_focus = next_focus.clone();
            if let Some(handle) = crate::big_picture::window() {
                let _ = handle.update(cx, move |_, window, _| {
                    window.on_next_frame(move |window, _| match &next_focus {
                        Some(id) => {
                            nav::set_focus(id, window);
                        }
                        None => {
                            if nav::set_focus_region(
                                ACTIONS_REGION_ID,
                                FocusDirection::Up,
                                Some(true),
                                window,
                            )
                            .is_none()
                            {
                                nav::set_focus(last_behavior_id(), window);
                            }
                        }
                    });
                });
            }
        },
    );
}

/// Delete All.
fn delete_all(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let sources = root.read(cx).pages.settings.downloads.sources.clone();
    let count = sources.len() as f64;
    let options: f64 = sources.iter().map(|s| s.download_count).sum();
    with_state(cx, |state, _| state.removing = true);
    let subscribed = subscribed(cx);
    crate::ui_thread::spawn(
        "bp-settings-sources-delete-all",
        move || remove_blocking(subscribed, true, None),
        move |ok, cx| {
            with_state(cx, |state, _| {
                state.removing = false;
                if ok {
                    state.confirm.set_visible(false, Instant::now());
                }
            });
            refresh(cx);
            if ok {
                toast::show_success(
                    crate::app::tr_count("big_picture.download_sources_removed", count, &[])
                        .to_string(),
                    settings_toast(Some(
                        crate::app::tr_count(
                            "big_picture.download_options_unavailable",
                            options,
                            &[("formattedCount", Arg::from(format_count(options)))],
                        )
                        .to_string(),
                    )),
                    cx,
                );
            } else {
                toast::show_error(
                    "Failed to remove download sources",
                    settings_toast(None),
                    cx,
                );
            }
        },
    );
}

/// The Behavior section's last item: the Start menu shortcut on Windows
/// and Linux, else Delete archives.
fn last_behavior_id() -> &'static str {
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        CREATE_START_MENU_SHORTCUT
    } else {
        DELETE_ARCHIVES
    }
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

/// The Behavior section.
fn behavior_section() -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);
    let check = |id, label: &str, key, default| CheckItem {
        id,
        label: crate::big_picture::components::exact(label),
        checked: flag(key, default),
        disabled: false,
        key,
        after: None,
    };
    let mut items = vec![
        check(
            SEED_AFTER_DOWNLOAD_COMPLETE,
            "Seed after download complete",
            "seedAfterDownloadComplete",
            false,
        ),
        check(
            EXTRACT_FILES_BY_DEFAULT,
            "Extract files by default",
            "extractFilesByDefault",
            true,
        ),
        check(
            SHOW_SPEED_IN_MEGABYTES,
            "Show download speed in megabytes",
            "showDownloadSpeedInMegabytes",
            false,
        ),
        check(
            DELETE_ARCHIVES,
            "Delete archive files after extraction",
            "deleteArchiveFilesAfterExtractionByDefault",
            true,
        ),
    ];
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        items.push(check(
            CREATE_START_MENU_SHORTCUT,
            "Create shortcuts on download",
            "createStartMenuShortcut",
            true,
        ));
    }
    let down = FocusOverrideTarget::Region {
        region_id: ACTIONS_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: None,
        prefer_remembered_focus: Some(false),
    };
    settings_section(
        "Behavior",
        text("Control how downloads behave by default."),
        Some(checkbox_list(
            BEHAVIOR_REGION_ID,
            items,
            header_return(),
            down,
        )),
    )
}

/// The download sources section.
fn sources_section(state: &DownloadsState, window: &mut Window) -> AnyElement {
    let busy = state.syncing || state.removing;
    let has_sources = !state.sources.is_empty();
    let first_remove = state.sources.first().map(|s| remove_focus_id(&s.id));
    let actions_overrides = || {
        FocusOverrides::new()
            .with(FocusDirection::Up, item(last_behavior_id()))
            .with(
                FocusDirection::Down,
                match &first_remove {
                    Some(id) => item(id),
                    None => FocusOverrideTarget::Block,
                },
            )
    };
    let sync_button = Button::new(SYNC_BUTTON_ID, "Sync All")
        .variant(Variant::Secondary)
        .size(Size::Small)
        .icon("arrows-clockwise", 18.)
        .loading(state.syncing)
        .disabled(!has_sources || state.removing)
        .navigation_overrides(
            actions_overrides()
                .with(FocusDirection::Left, item(SETTINGS_SIDEBAR_ITEM_ID))
                .with(FocusDirection::Right, item(DELETE_ALL_BUTTON_ID)),
        )
        .on_click(Handler::new(|_, cx| sync(cx)))
        .render(window);
    let delete_all_button = Button::new(DELETE_ALL_BUTTON_ID, "Delete All")
        .variant(Variant::Danger)
        .size(Size::Small)
        .icon("trash", 18.)
        .disabled(!has_sources || busy)
        .navigation_overrides(
            actions_overrides()
                .with(FocusDirection::Left, item(SYNC_BUTTON_ID))
                .with(FocusDirection::Right, FocusOverrideTarget::Block),
        )
        .on_click(Handler::new(|_, cx| {
            with_state(cx, |state, _| {
                state.confirm.set_visible(true, Instant::now())
            })
        }))
        .render(window);
    let actions = Group::horizontal(ACTIONS_REGION_ID)
        .navigation_overrides(actions_overrides())
        .scope(|| {
            // the actions: spread apart, 8px; the right group pushed right
            div()
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(theme::spacing(2.)))
                .child(nav::elements::region_probe(ACTIONS_REGION_ID))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(2.)))
                        .child(sync_button),
                )
                .child(
                    div()
                        .ml_auto()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(2.)))
                        .child(delete_all_button),
                )
                .into_any_element()
        });

    let list = if has_sources {
        let cards: Vec<AnyElement> = state
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let up = match index.checked_sub(1).and_then(|p| state.sources.get(p)) {
                    Some(previous) => item(&remove_focus_id(&previous.id)),
                    None => FocusOverrideTarget::Region {
                        region_id: ACTIONS_REGION_ID.into(),
                        entry_direction: Some(FocusDirection::Up),
                        initial_focus_id: None,
                        prefer_remembered_focus: Some(true),
                    },
                };
                let down = match state.sources.get(index + 1) {
                    Some(next) => item(&remove_focus_id(&next.id)),
                    None => FocusOverrideTarget::Block,
                };
                let id = source.id.clone();
                DownloadSourceCard {
                    name: source.name.clone().into(),
                    count_label: options_count_label(source.download_count),
                    status_label: status_label(&source.status).into(),
                    status_tone: status_tone(&source.status),
                    url: source.url.clone().into(),
                    remove_focus_id: remove_focus_id(&source.id),
                    remove_overrides: Some(
                        FocusOverrides::new()
                            .with(FocusDirection::Up, up)
                            .with(FocusDirection::Down, down),
                    ),
                    remove_disabled: busy,
                    on_remove: Handler::new(move |_, cx| remove_source(id.clone(), cx)),
                }
                .render(window)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(3.)))
            .children(cards)
            .into_any_element()
    } else {
        // the empty state: a focus item with the 1px outline while focused
        let focus_visible = nav::is_focus_visible(EMPTY_STATE_ID);
        let el = div()
            .id(EMPTY_STATE_ID)
            .relative()
            .p(px(theme::spacing(3.)))
            .rounded(px(theme::spacing(2.)))
            // the secondary color mixed 80% with black
            .bg(theme::rgba8(16, 16, 16, 1.))
            .child(
                div()
                    .text_color(theme::text_secondary())
                    .text_size(px(14.))
                    .line_height(relative(1.4))
                    .child("No sources available."),
            )
            .when(focus_visible, |d| {
                d.child(outline_around_border(
                    0.,
                    1.,
                    theme::spacing(2.),
                    0.,
                    theme::primary(),
                ))
            });
        FocusItem::new(EMPTY_STATE_ID)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(last_behavior_id()))
                    .with(FocusDirection::Down, FocusOverrideTarget::Block),
            )
            .wrap(el)
            .into_any_element()
    };

    let content = Group::vertical(SOURCES_REGION_ID).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .child(nav::elements::region_probe(SOURCES_REGION_ID))
            .child(actions)
            .child(list)
            .into_any_element()
    });

    // the Delete All confirmation
    let modal = ConfirmationModal {
        layer_id: "downloads-sources-delete-all-confirmation".into(),
        title: "Delete All Sources".into(),
        description: "This will remove every configured download source from Hydra.".into(),
        confirm_label: "Delete All".into(),
        cancel_label: "Cancel".into(),
        on_close: Handler::new(|_, cx| {
            with_state(cx, |state, _| {
                if !(state.syncing || state.removing) {
                    state.confirm.set_visible(false, Instant::now());
                }
            })
        }),
        on_confirm: Handler::new(|_, cx| delete_all(cx)),
        loading: state.removing,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&state.confirm, window);
    if let Some(modal) = modal {
        crate::big_picture::components::modal::layer_portal(modal);
    }

    settings_section(
        "Sources",
        text(
            "Hydra will fetch the download links from these sources. The source URL must be a direct link to a .json file containing the download the links.",
        ),
        Some(content),
    )
}

/// The Downloads settings section.
pub fn render(state: &DownloadsState, window: &mut Window) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(behavior_section())
        .child(sources_section(state, window))
        .into_any_element()
}
