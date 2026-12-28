//! The Content settings tab: the Preferences checkboxes and, for a
//! subscribed account, the souvenirs' screenshots folder (change, reset,
//! open, with a mouse only). Local preferences only.
//!
//! Turning souvenirs on in a Wayland session asks first (the Wayland
//! souvenirs warning).

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::section::{header_return, settings_section, text, update_preference};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::{css, ease_in_out_200};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

pub const AUTOPLAY_GAME_TRAILERS: &str = "autoplay-game-trailers";
const REGION_ID: &str = "content-section-region";
const CHANGE_DIRECTORY_ID: &str = "content-change-screenshots-directory";
const RESET_DIRECTORY_ID: &str = "content-reset-screenshots-directory";
const OPEN_DIRECTORY_ID: &str = "content-open-screenshots-directory";

struct Item {
    id: &'static str,
    label: SharedString,
    checked: bool,
    key: &'static str,
}

fn tr(key: &str) -> SharedString {
    crate::app::tr(&format!("settings.{key}"))
}

/// Change: the file explorer in the current folder, then the preference.
fn choose_directory(current: String, cx: &mut App) {
    super::section::pick_preference_folder(
        "achievementScreenshotsPath",
        tr("screenshots_directory"),
        current,
        cx,
    );
}

/// The Content settings section.
pub fn render(subscribed: bool, window: &mut Window) -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);

    // an active subscription
    let supports_souvenirs = subscribed;
    // souvenirs on: the preference, else on everywhere but Linux
    let souvenirs = prefs
        .get("enableAchievementSouvenirs")
        .and_then(Value::as_bool)
        .unwrap_or(!cfg!(target_os = "linux"));
    let can_manage = supports_souvenirs && souvenirs;
    let has_custom_path = prefs
        .get("achievementScreenshotsPath")
        .and_then(Value::as_str)
        .is_some_and(|p| !p.is_empty());
    let screenshots_path = crate::screenshots::achievement_screenshots_directory()
        .to_string_lossy()
        .into_owned();

    let item = |id, label: &str, key, default| Item {
        id,
        label: tr(label),
        checked: flag(key, default),
        key,
    };
    let mut items = vec![
        item(
            AUTOPLAY_GAME_TRAILERS,
            "autoplay_trailers_on_game_page",
            "autoplayGameTrailers",
            true,
        ),
        item(
            "disable-nsfw-alert",
            "disable_nsfw_alert",
            "disableNsfwAlert",
            false,
        ),
        // the Screenshots feature (always on: Hydra has no feature list yet)
        item(
            "show-sensitive-screenshots",
            "screenshots_show_sensitive",
            "showSensitiveScreenshots",
            false,
        ),
        item(
            "show-hidden-achievements-description",
            "show_hidden_achievement_description",
            "showHiddenAchievementsDescription",
            false,
        ),
        item(
            "persist-filters-and-sorting",
            "persist_filters_and_sorting",
            "persistFiltersAndSorting",
            false,
        ),
        item(
            "enable-steam-achievements",
            "enable_steam_achievements",
            "enableSteamAchievements",
            true,
        ),
        item(
            "enable-gog-achievements",
            "enable_gog_achievements",
            "enableGogAchievements",
            true,
        ),
    ];
    if supports_souvenirs {
        items.push(Item {
            id: "enable-achievement-souvenirs",
            label: tr("enable_achievement_souvenirs"),
            checked: souvenirs,
            key: "enableAchievementSouvenirs",
        });
    }
    let trailing = vec![item(
        "autoplay-animated-artwork",
        "autoplay_animated_artwork",
        "autoplayAnimatedArtwork",
        false,
    )];

    // the focus chain: the boxes, the folder (when it can be managed),
    // the trailing box
    let mut chain: Vec<&'static str> = items.iter().map(|i| i.id).collect();
    if can_manage {
        chain.push(CHANGE_DIRECTORY_ID);
    }
    chain.extend(trailing.iter().map(|i| i.id));
    let overrides_for = |id: &str| {
        let pos = chain.iter().position(|c| *c == id);
        let mut overrides = FocusOverrides::new();
        if let Some(pos) = pos {
            overrides.set(
                FocusDirection::Up,
                Some(match pos {
                    0 => header_return(),
                    _ => FocusOverrideTarget::item(chain[pos - 1]),
                }),
            );
            overrides.set(
                FocusDirection::Down,
                Some(match chain.get(pos + 1) {
                    Some(next) => FocusOverrideTarget::item(*next),
                    None => FocusOverrideTarget::Block,
                }),
            );
        }
        overrides
    };
    let checkbox = |item: Item| {
        let key = item.key;
        Checkbox::new(item.id, item.checked)
            .label(item.label)
            .block(true)
            .navigation_overrides(overrides_for(item.id))
            .on_change(move |checked, _, cx| {
                if key == "enableAchievementSouvenirs" {
                    souvenirs_changed(checked, cx);
                } else {
                    update_preference(key, Value::Bool(checked), cx);
                }
            })
            .render()
    };

    let content = Group::vertical(REGION_ID).scope(|| {
        let boxes: Vec<AnyElement> = items.into_iter().map(checkbox).collect();
        let directory = supports_souvenirs.then(|| {
            let change_overrides = overrides_for(CHANGE_DIRECTORY_ID);
            let shows_open =
                super::section::shows_open_folder(OPEN_DIRECTORY_ID, CHANGE_DIRECTORY_ID, window);
            let last_overrides = change_overrides
                .clone()
                .with(FocusDirection::Right, FocusOverrideTarget::Block);
            let focus_visible = nav::is_focus_visible(CHANGE_DIRECTORY_ID);
            let pointer = nav::pointer_events();
            let path = screenshots_path.clone();
            let choose = Handler::new(move |_, cx| {
                if can_manage {
                    choose_directory(path.clone(), cx);
                }
            });
            // the screenshots path
            let path_el = div()
                .id(CHANGE_DIRECTORY_ID)
                .relative()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .h(px(crate::big_picture::components::copy_size::field(44.)))
                .px(px(theme::spacing(4.)))
                .py(px(theme::spacing(2.)))
                .border_1()
                .border_color(if focus_visible && can_manage {
                    theme::white(0.6)
                } else {
                    theme::secondary_border()
                })
                .rounded(px(theme::spacing(2.)))
                .bg(theme::background())
                .text_color(if can_manage {
                    theme::text()
                } else {
                    theme::text_secondary()
                })
                .text_size(px(crate::big_picture::components::copy_size::label(14.)))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .when(!can_manage, |d| d.opacity(0.6))
                .when(pointer && can_manage, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.border_color(theme::white(0.6)))
                })
                .transitions(|t| t.border_color(css(0, crate::theme::ease)))
                .child(screenshots_path.clone());
            let path_el = FocusItem::new(CHANGE_DIRECTORY_ID)
                .focusable(can_manage)
                .primary(choose.clone())
                .on_click(choose)
                .navigation_overrides(if has_custom_path || shows_open {
                    change_overrides.clone()
                } else {
                    last_overrides.clone()
                })
                .wrap(path_el);
            let reset = has_custom_path.then(|| {
                Button::new(RESET_DIRECTORY_ID, "")
                    .variant(Variant::Secondary)
                    .size(Size::Icon)
                    .icon("arrow-counter-clockwise", 18.)
                    .disabled(!can_manage)
                    .navigation_overrides(
                        change_overrides
                            .clone()
                            .with(
                                FocusDirection::Left,
                                FocusOverrideTarget::item(CHANGE_DIRECTORY_ID),
                            )
                            .with(
                                FocusDirection::Right,
                                if shows_open {
                                    FocusOverrideTarget::item(OPEN_DIRECTORY_ID)
                                } else {
                                    FocusOverrideTarget::Block
                                },
                            ),
                    )
                    .on_click(Handler::new(move |_, cx| {
                        if can_manage {
                            update_preference("achievementScreenshotsPath", Value::Null, cx);
                        }
                    }))
                    .render(window)
            });
            let open_path = screenshots_path.clone();
            let open = shows_open.then(|| {
                Button::new(OPEN_DIRECTORY_ID, tr("open_screenshots_directory"))
                    .variant(Variant::Secondary)
                    .icon("folder-open", 18.)
                    .disabled(!can_manage)
                    .navigation_overrides(last_overrides.with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(if has_custom_path {
                            RESET_DIRECTORY_ID
                        } else {
                            CHANGE_DIRECTORY_ID
                        }),
                    ))
                    .on_click(Handler::new(move |_, _| {
                        if can_manage {
                            let path = std::path::PathBuf::from(&open_path);
                            let _ = std::fs::create_dir_all(&path);
                            crate::game::options::reveal(&path);
                        }
                    }))
                    .render(window)
            });
            // the screenshots folder
            div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(3.)))
                .py(px(theme::spacing(2.)))
                .child(
                    div()
                        .text_size(px(crate::big_picture::components::copy_size::label(16.)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("screenshots_directory")),
                )
                .child(
                    // the path group
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(2.)))
                        .w_full()
                        .child(path_el)
                        .children(reset)
                        .children(open),
                )
        });
        let trailing: Vec<AnyElement> = trailing.into_iter().map(checkbox).collect();
        div()
            .relative()
            .flex()
            .flex_col()
            .child(nav::elements::region_probe(REGION_ID))
            .children(boxes)
            .children(directory)
            .children(trailing)
            .into_any_element()
    });
    let _ = ease_in_out_200;
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(settings_section(
            "Preferences",
            text(
                "Choose how Hydra should handle trailers, content warnings, and achievement details.",
            ),
            Some(content),
        ))
        .children(wayland_warning(window))
        .into_any_element()
}

thread_local! {
    /// The Wayland souvenirs warning, shown or hidden.
    static WAYLAND_WARNING: std::cell::RefCell<crate::big_picture::components::modal::ModalMotion> =
        std::cell::RefCell::new(crate::big_picture::components::modal::ModalMotion::new());
}

fn set_wayland_warning(visible: bool, cx: &mut gpui::App) {
    WAYLAND_WARNING.with(|m| {
        m.borrow_mut()
            .set_visible(visible, std::time::Instant::now())
    });
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// The souvenirs checkbox: turning souvenirs on in a Wayland session asks
/// first (the window picker every launch).
fn souvenirs_changed(checked: bool, cx: &mut gpui::App) {
    if checked && hydra_capture::foreground::is_wayland_session() {
        set_wayland_warning(true, cx);
        return;
    }
    update_preference("enableAchievementSouvenirs", Value::Bool(checked), cx);
}

/// The Wayland souvenirs warning (a `ConfirmationModal`), into the modal
/// layer.
fn wayland_warning(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let modal = WAYLAND_WARNING.with(|motion| {
        ConfirmationModal {
            layer_id: "wayland-souvenirs-warning".into(),
            title: tr("wayland_souvenirs_warning_title"),
            description: tr("wayland_souvenirs_warning_description"),
            confirm_label: tr("wayland_souvenirs_warning_confirm"),
            cancel_label: tr("wayland_souvenirs_warning_cancel"),
            on_close: Handler::new(|_, cx| set_wayland_warning(false, cx)),
            // confirmed: souvenirs on
            on_confirm: Handler::new(|_, cx| {
                set_wayland_warning(false, cx);
                update_preference("enableAchievementSouvenirs", Value::Bool(true), cx);
            }),
            loading: false,
            danger: false,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&motion.borrow(), window)
    });
    if let Some(modal) = modal {
        crate::big_picture::components::modal::layer_portal(modal);
    }
    None
}
