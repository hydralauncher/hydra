//! The Notifications settings tab: the Library notification checkboxes
//! (`notifications-library-section`) and the achievement ones
//! (`notifications-achievements-section`: the two checkboxes, the custom
//! notification's position and Test Notification). Local preferences only.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_data::toast::ToastOptions;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::section::{
    CheckItem, checkbox_list, checkbox_list_with, header_return, settings_section, text,
    update_preference,
};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::{exact, toast};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

pub const DOWNLOAD_NOTIFICATIONS: &str = "download-notifications-enabled";
const REPACK_NOTIFICATIONS: &str = "repack-updates-notifications-enabled";
const FRIEND_REQUEST_NOTIFICATIONS: &str = "friend-request-notifications-enabled";
const FRIEND_START_GAME_NOTIFICATIONS: &str = "friend-start-game-notifications-enabled";
const ACHIEVEMENT_NOTIFICATIONS: &str = "achievement-notifications-enabled";
const CUSTOM_ACHIEVEMENT_NOTIFICATIONS: &str = "achievement-custom-notifications-enabled";
const LIBRARY_REGION_ID: &str = "notifications-library-section-region";
const ACHIEVEMENTS_REGION_ID: &str = "notifications-achievements-section-region";
const ACTIONS_REGION_ID: &str = "notifications-achievements-actions-region";
const POSITION_SELECT_ID: &str = "notifications-achievements-position-select";
const TEST_BUTTON_ID: &str = "notifications-achievements-test-button";
const SETTINGS_SIDEBAR_ITEM_ID: &str = "big-picture-sidebar-settings";

const POSITIONS: [&str; 6] = [
    "top-left",
    "top-center",
    "top-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

/// The custom achievement notification's settings changed: the overlay
/// reads the preferences when it next shows, so there is nothing to
/// rebuild here.
fn update_custom_window(_: &mut gpui::App) {}

/// The Library section.
fn library_section(flag: &dyn Fn(&str, bool) -> bool) -> AnyElement {
    let check = |id, label: &str, key, default| CheckItem {
        id,
        label: exact(label),
        checked: flag(key, default),
        disabled: false,
        key,
        after: None,
    };
    let items = vec![
        check(
            DOWNLOAD_NOTIFICATIONS,
            "Enable download notifications",
            "downloadNotificationsEnabled",
            false,
        ),
        check(
            REPACK_NOTIFICATIONS,
            "Enable download option notifications",
            "repackUpdatesNotificationsEnabled",
            false,
        ),
        check(
            FRIEND_REQUEST_NOTIFICATIONS,
            "Enable friend request notifications",
            "friendRequestNotificationsEnabled",
            false,
        ),
        check(
            FRIEND_START_GAME_NOTIFICATIONS,
            "Enable friend start game notifications",
            "friendStartGameNotificationsEnabled",
            true,
        ),
    ];
    settings_section(
        "Library",
        text("Choose which library activity notifications Hydra should show."),
        Some(checkbox_list(
            LIBRARY_REGION_ID,
            items,
            header_return(),
            item(ACHIEVEMENT_NOTIFICATIONS),
        )),
    )
}

/// The Achievements section.
fn achievements_section(
    flag: &dyn Fn(&str, bool) -> bool,
    position: &str,
    width: f32,
    window: &mut Window,
) -> AnyElement {
    let enabled = flag("achievementNotificationsEnabled", true);
    let custom = flag("achievementCustomNotificationsEnabled", true);
    let show_actions = enabled && custom;
    let last_focusable = if enabled {
        CUSTOM_ACHIEVEMENT_NOTIFICATIONS
    } else {
        ACHIEVEMENT_NOTIFICATIONS
    };
    let items = vec![
        CheckItem {
            id: ACHIEVEMENT_NOTIFICATIONS,
            label: exact("Enable achievement notifications"),
            checked: enabled,
            disabled: false,
            key: "achievementNotificationsEnabled",
            after: Some(update_custom_window),
        },
        CheckItem {
            id: CUSTOM_ACHIEVEMENT_NOTIFICATIONS,
            label: exact("Enable custom achievement notifications"),
            checked: custom,
            disabled: !enabled,
            key: "achievementCustomNotificationsEnabled",
            after: Some(update_custom_window),
        },
    ];
    let actions = |_| {
        if !show_actions {
            return None;
        }
        let overrides = || {
            FocusOverrides::new()
                .with(FocusDirection::Up, item(last_focusable))
                .with(FocusDirection::Down, FocusOverrideTarget::Block)
        };
        // two `flex: 1 1 0` items 16px apart
        let half = ((width - theme::spacing(4.)) / 2.).max(0.);
        let options: Vec<DropdownOption> = POSITIONS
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
        let select = DropdownSelect::new(POSITION_SELECT_ID, position, options, |value, _, cx| {
            update_preference(
                "achievementCustomNotificationPosition",
                Value::String(value.to_string()),
                cx,
            );
            update_custom_window(cx);
        })
        .label(exact("Achievement notification position"))
        .width(half)
        .navigation_overrides(
            overrides()
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(SETTINGS_SIDEBAR_ITEM_ID),
                )
                .with(FocusDirection::Right, item(TEST_BUTTON_ID)),
        )
        .render(window);
        let test = Button::new(TEST_BUTTON_ID, "Test Notification")
            .variant(Variant::Secondary)
            .size(Size::Medium)
            .full_width()
            .navigation_overrides(
                overrides()
                    .with(FocusDirection::Left, item(POSITION_SELECT_ID))
                    .with(FocusDirection::Right, FocusOverrideTarget::Block),
            )
            .on_click(Handler::new(|_, cx| {
                crate::achievement_notification::show_test(cx);
                toast::show_success("Achievement unlocked", ToastOptions::default(), cx);
            }))
            .render(window);
        Some(
            Group::horizontal(ACTIONS_REGION_ID)
                .navigation_overrides(overrides())
                .scope(|| {
                    // __actions: align-items flex-end, 16px; each item flex 1 1 0
                    div()
                        .relative()
                        .flex()
                        .items_end()
                        .gap(px(theme::spacing(4.)))
                        .w_full()
                        .child(nav::elements::region_probe(ACTIONS_REGION_ID))
                        .child(div().flex_1().min_w_0().flex().items_end().child(select))
                        .child(div().flex_1().min_w_0().flex().items_end().child(test))
                        .into_any_element()
                }),
        )
    };
    // the region holds the checkboxes and the actions row (8px apart)
    let content = checkbox_list_with(
        ACHIEVEMENTS_REGION_ID,
        items,
        item(FRIEND_START_GAME_NOTIFICATIONS),
        if show_actions {
            item(POSITION_SELECT_ID)
        } else {
            FocusOverrideTarget::Block
        },
        actions,
    );
    settings_section(
        "Achievements",
        text("Control achievement popups and custom notification behavior."),
        Some(content),
    )
}

/// The Notifications tab.
pub fn render(width: f32, window: &mut Window) -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);
    let position = prefs
        .get("achievementCustomNotificationPosition")
        .and_then(Value::as_str)
        .unwrap_or("top-left")
        .to_string();
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(library_section(&flag))
        .child(achievements_section(&flag, &position, width, window))
        .into_any_element()
}
