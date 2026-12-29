//! The Notifications settings tab: the Library notification checkboxes
//! (`notifications-library-section`) and the achievement ones
//! (`notifications-achievements-section`: the two checkboxes, the custom
//! notification's position and Test Notification). Local preferences only.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::section::{
    CheckItem, checkbox_list, header_return, settings_section, text, update_preference,
};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::exact;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::services::achievement_samples;

const DOWNLOAD_NOTIFICATIONS: &str = "download-notifications-enabled";
const REPACK_NOTIFICATIONS: &str = "repack-updates-notifications-enabled";
const FRIEND_REQUEST_NOTIFICATIONS: &str = "friend-request-notifications-enabled";
const FRIEND_START_GAME_NOTIFICATIONS: &str = "friend-start-game-notifications-enabled";
const ACHIEVEMENT_NOTIFICATIONS: &str = "achievement-notifications-enabled";
const LIBRARY_REGION_ID: &str = "notifications-library-section-region";
const ACHIEVEMENTS_REGION_ID: &str = "notifications-achievements-section-region";
const APPEARANCE_REGION_ID: &str = "notifications-appearance-section-region";
const SOUND_ROW_REGION_ID: &str = "notifications-appearance-sound-region";
const VOLUME_ROW_REGION_ID: &str = "notifications-appearance-volume-region";
pub const POSITION_SELECT_ID: &str = "notifications-appearance-position-select";
const SOUND_SELECT_ID: &str = "notifications-appearance-sound-select";
const PREVIEW_BUTTON_ID: &str = "notifications-appearance-sound-preview";
const VOLUME_SELECT_ID: &str = "notifications-appearance-volume";
const TEST_GAME_SELECT_ID: &str = "notifications-appearance-test-game";
const TEST_BUTTON_ID: &str = "notifications-appearance-test-button";
const SETTINGS_SIDEBAR_ITEM_ID: &str = "big-picture-sidebar-settings";

const TEST_ROW_REGION_ID: &str = "notifications-appearance-test-region";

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
            item(TEST_BUTTON_ID),
            item(ACHIEVEMENT_NOTIFICATIONS),
        )),
    )
}

fn overrides(
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    left: FocusOverrideTarget,
    right: FocusOverrideTarget,
) -> FocusOverrides {
    FocusOverrides::new()
        .with(FocusDirection::Up, up)
        .with(FocusDirection::Down, down)
        .with(FocusDirection::Left, left)
        .with(FocusDirection::Right, right)
}

fn row(region: &'static str, children: impl FnOnce() -> Vec<AnyElement>) -> AnyElement {
    Group::horizontal(region).scope(|| {
        div()
            .relative()
            .flex()
            .items_end()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .child(nav::elements::region_probe(region))
            .children(children())
            .into_any_element()
    })
}

fn cell(child: AnyElement) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_end()
        .child(child)
        .into_any_element()
}

fn appearance_section(prefs: &Value, width: f32, window: &mut Window) -> AnyElement {
    let position = prefs
        .get("achievementCustomNotificationPosition")
        .and_then(Value::as_str)
        .unwrap_or("top-left")
        .to_string();
    let sound = match prefs.get("notificationSoundSet").and_then(Value::as_str) {
        Some(set @ ("bronze" | "harp")) => set.to_string(),
        _ => "glass".to_string(),
    };
    let volume = (prefs
        .get("achievementSoundVolume")
        .and_then(Value::as_f64)
        .unwrap_or(0.15)
        * 100.0)
        .round()
        .clamp(0.0, 100.0) as u32;
    let half = ((width - theme::spacing(4.)) / 2.).max(0.);
    let content = Group::vertical(APPEARANCE_REGION_ID).scope(|| {
        let top = row(SOUND_ROW_REGION_ID, || {
            let positions: Vec<DropdownOption> = POSITIONS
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
            let position_select = DropdownSelect::new(
                POSITION_SELECT_ID,
                position.as_str(),
                positions,
                |value, _, cx| {
                    update_preference(
                        "achievementCustomNotificationPosition",
                        Value::String(value.to_string()),
                        cx,
                    );
                    crate::notices::dispose(cx);
                },
            )
            .label(exact("Notification position"))
            .width(half)
            .navigation_overrides(overrides(
                header_return(),
                item(VOLUME_SELECT_ID),
                item(SETTINGS_SIDEBAR_ITEM_ID),
                item(SOUND_SELECT_ID),
            ))
            .render(window);
            let sounds: Vec<DropdownOption> =
                [("glass", "Glass"), ("bronze", "Bronze"), ("harp", "Harp")]
                    .iter()
                    .map(|(value, label)| DropdownOption::new(*value, exact(label)))
                    .collect();
            let sound_select =
                DropdownSelect::new(SOUND_SELECT_ID, sound.as_str(), sounds, |value, _, cx| {
                    update_preference("notificationSoundSet", Value::String(value.into()), cx);
                    crate::notices::dispose(cx);
                    crate::notices::sound::preview(value);
                })
                .label(exact("Notification sound"))
                .navigation_overrides(overrides(
                    header_return(),
                    item(TEST_GAME_SELECT_ID),
                    item(POSITION_SELECT_ID),
                    item(PREVIEW_BUTTON_ID),
                ))
                .render(window);
            let set = sound.clone();
            let preview = Button::new(PREVIEW_BUTTON_ID, exact("Play sound"))
                .variant(Variant::Secondary)
                .size(Size::Medium)
                .navigation_overrides(overrides(
                    header_return(),
                    item(TEST_GAME_SELECT_ID),
                    item(SOUND_SELECT_ID),
                    FocusOverrideTarget::Block,
                ))
                .on_click(Handler::new(move |_, _| {
                    crate::notices::sound::preview(&set)
                }))
                .render(window);
            vec![
                position_select,
                div()
                    .flex_1()
                    .min_w_0()
                    .child(sound_select)
                    .into_any_element(),
                div().flex_none().child(preview).into_any_element(),
            ]
        });
        let bottom = row(VOLUME_ROW_REGION_ID, || {
            let mut levels: Vec<u32> = (0..=100).step_by(5).collect();
            if let Err(at) = levels.binary_search(&volume) {
                levels.insert(at, volume);
            }
            let options: Vec<DropdownOption> = levels
                .iter()
                .map(|level| DropdownOption::new(level.to_string(), format!("{level}%")))
                .collect();
            let volume_select = DropdownSelect::new(
                VOLUME_SELECT_ID,
                volume.to_string(),
                options,
                |value, _, cx| {
                    if let Ok(level) = value.parse::<u32>() {
                        update_preference(
                            "achievementSoundVolume",
                            Value::from(f64::from(level) / 100.0),
                            cx,
                        );
                    }
                },
            )
            .label(exact("Notification volume"))
            .width(half)
            .navigation_overrides(overrides(
                item(POSITION_SELECT_ID),
                item(TEST_BUTTON_ID),
                item(SETTINGS_SIDEBAR_ITEM_ID),
                item(TEST_GAME_SELECT_ID),
            ))
            .render(window);
            let games = achievement_samples::games();
            let chosen = achievement_samples::chosen(&games);
            let options: Vec<DropdownOption> = std::iter::once(DropdownOption::new(
                "",
                crate::app::tr("settings.test_notification_sample"),
            ))
            .chain(
                games
                    .into_iter()
                    .map(|(key, title)| DropdownOption::new(key, title)),
            )
            .collect();
            let game_select = DropdownSelect::new(
                TEST_GAME_SELECT_ID,
                chosen.as_str(),
                options,
                |value, _, cx| {
                    update_preference(
                        achievement_samples::GAME_PREFERENCE,
                        Value::String(value.to_string()),
                        cx,
                    );
                },
            )
            .label(crate::app::tr("settings.test_notification_game"))
            .width(half)
            .navigation_overrides(overrides(
                item(SOUND_SELECT_ID),
                item(TEST_BUTTON_ID),
                item(VOLUME_SELECT_ID),
                FocusOverrideTarget::Block,
            ))
            .render(window);
            vec![volume_select, game_select]
        });
        let test = row(TEST_ROW_REGION_ID, || {
            let test = Button::new(TEST_BUTTON_ID, exact("Test Notification"))
                .variant(Variant::Secondary)
                .size(Size::Medium)
                .full_width()
                .navigation_overrides(overrides(
                    item(TEST_GAME_SELECT_ID),
                    item(DOWNLOAD_NOTIFICATIONS),
                    item(SETTINGS_SIDEBAR_ITEM_ID),
                    FocusOverrideTarget::Block,
                ))
                .on_click(Handler::new(|_, cx| {
                    achievement_samples::show(
                        |cx| {
                            crate::big_picture::components::toast::show_error(
                                crate::app::tr("settings.test_notification_empty").to_string(),
                                Default::default(),
                                cx,
                            );
                        },
                        cx,
                    );
                }))
                .render(window);
            vec![cell(test)]
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .child(nav::elements::region_probe(APPEARANCE_REGION_ID))
            .child(top)
            .child(bottom)
            .child(test)
            .into_any_element()
    });
    settings_section(
        "Appearance and sound",
        text("Choose where notifications appear and how they sound."),
        Some(content),
    )
}

/// The Achievements section.
fn achievements_section(flag: &dyn Fn(&str, bool) -> bool) -> AnyElement {
    let items = vec![CheckItem {
        id: ACHIEVEMENT_NOTIFICATIONS,
        label: exact("Enable achievement notifications"),
        checked: flag("achievementNotificationsEnabled", true),
        disabled: false,
        key: "achievementNotificationsEnabled",
        after: Some(crate::notices::dispose),
    }];
    settings_section(
        "Achievements",
        text("Choose whether Hydra notifies you about achievements."),
        Some(checkbox_list(
            ACHIEVEMENTS_REGION_ID,
            items,
            item(FRIEND_START_GAME_NOTIFICATIONS),
            FocusOverrideTarget::Block,
        )),
    )
}

/// The Notifications tab.
pub fn render(width: f32, window: &mut Window) -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(appearance_section(&prefs, width, window))
        .child(library_section(&flag))
        .child(achievements_section(&flag))
        .into_any_element()
}
