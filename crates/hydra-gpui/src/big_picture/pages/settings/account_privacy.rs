//! The Account and Privacy settings tab: Privacy (profile, souvenirs and
//! screenshots visibility, who can comment on screenshots, cloud gifts),
//! Hydra Cloud (the subscription lines and its button), Blocked Users
//! (`GET /profile/blocks?take=12&skip=0`).
//!
//! The selects and the checkbox save through the Account tab's
//! `PATCH /profile`, Unblock through its unblock, and the Hydra Cloud button
//! opens the checkout page. The screenshot rows show when the user has
//! those values (Hydra has no feature list).

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, App, ImageSource, IntoElement, ObjectFit, ParentElement, SharedString, Styled,
    StyledImage, Window, div, img, px, relative,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::integrations::settings_toast;
use super::section::{header_return, settings_section, text};
use crate::app::tr;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::toast;
use crate::big_picture::nav::Handler;
use crate::big_picture::pages::library::art;
use crate::big_picture::theme;

pub const PRIVACY_SELECT_ID: &str = "account-privacy-profile-visibility";
const SOUVENIRS_SELECT_ID: &str = "account-privacy-souvenirs-visibility";
const SCREENSHOTS_SELECT_ID: &str = "account-privacy-screenshots-visibility";
const COMMENTS_SELECT_ID: &str = "account-privacy-screenshot-comments-policy";
const CLOUD_GIFTS_ID: &str = "account-privacy-cloud-gifts";
const HYDRA_CLOUD_ID: &str = "account-privacy-hydra-cloud";

/// One blocked user.
#[derive(Clone)]
pub struct Blocked {
    id: String,
    name: String,
    avatar: Option<String>,
}

#[derive(Default)]
pub struct AccountPrivacyState {
    pub requested: bool,
    pub blocked: Vec<Blocked>,
}

/// Loads the blocked users (a read).
pub fn load(_cx: &mut App) {
    if crate::app::user_details().is_none() {
        return;
    }
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-settings-blocks",
        move || {
            api.get(
                "/profile/blocks",
                &[("take", "12".into()), ("skip", "0".into())],
                Default::default(),
            )
            .ok()
            .and_then(|v| v.get("blocks").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|b| {
                Some(Blocked {
                    id: b.get("id")?.as_str()?.to_string(),
                    name: b
                        .get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    avatar: b
                        .get("profileImageUrl")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                })
            })
            .collect::<Vec<_>>()
        },
        |blocked, cx| {
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, cx| {
                    root.pages.settings.account_privacy.blocked = blocked;
                    cx.notify();
                });
            }
        },
    );
}

static SAVING: AtomicBool = AtomicBool::new(false);
static UNBLOCKING: AtomicBool = AtomicBool::new(false);

fn save(key: &'static str, value: &str) {
    if SAVING.swap(true, Ordering::Relaxed) {
        log::debug!("big picture: account and privacy: {key} ignored, a save is in progress");
        return;
    }
    let screenshot_field = key == "screenshotsVisibility" || key == "screenshotCommentsPolicy";
    crate::pages::settings::account::save_account(key, value, move |saved, cx| {
        SAVING.store(false, Ordering::Relaxed);
        if saved {
            toast::show_success(
                tr("settings.changes_saved").to_string(),
                settings_toast(),
                cx,
            );
        } else if screenshot_field {
            toast::show_error(
                tr("screenshots.update_failed").to_string(),
                settings_toast(),
                cx,
            );
        } else {
            toast::show_error(
                tr("settings.changes_save_failed").to_string(),
                settings_toast(),
                cx,
            );
        }
        cx.refresh_windows();
    });
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

/// The focus chain down the page (the page's and the buttons' own
/// overrides): each item's up / down neighbour.
fn chain(ids: &[String], index: usize) -> FocusOverrides {
    let up = match index {
        0 => header_return(),
        _ => item(&ids[index - 1]),
    };
    let down = match ids.get(index + 1) {
        Some(next) => item(next),
        None => FocusOverrideTarget::Block,
    };
    FocusOverrides::new()
        .with(FocusDirection::Up, up)
        .with(FocusDirection::Down, down)
}

/// The Account and Privacy tab.
pub fn render(state: &AccountPrivacyState, width: f32, window: &mut Window) -> AnyElement {
    let Some(user) = crate::app::user_details() else {
        return div().into_any_element();
    };
    let field = |key: &str| user.get(key).and_then(Value::as_str).map(str::to_string);
    let profile = field("profileVisibility").unwrap_or_else(|| "PUBLIC".into());
    let souvenirs = field("souvenirsVisibility").unwrap_or_else(|| "PRIVATE".into());
    let screenshots = field("screenshotsVisibility");
    let comments = field("screenshotCommentsPolicy");
    let gifts = user
        .get("allowCloudGifts")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let (cloud_lines, cloud_action) = crate::pages::settings::account::cloud_section(&user);

    // the order of the focus items down the page
    let mut ids: Vec<String> = vec![PRIVACY_SELECT_ID.into(), SOUVENIRS_SELECT_ID.into()];
    if screenshots.is_some() {
        ids.push(SCREENSHOTS_SELECT_ID.into());
    }
    if comments.is_some() {
        ids.push(COMMENTS_SELECT_ID.into());
    }
    ids.push(CLOUD_GIFTS_ID.into());
    ids.push(HYDRA_CLOUD_ID.into());
    for blocked in &state.blocked {
        ids.push(format!("account-privacy-blocked-user-{}", blocked.id));
    }
    let at = |id: &str| ids.iter().position(|i| i == id).unwrap_or(0);

    let visibility = || {
        vec![
            DropdownOption::new("PUBLIC", tr("settings.public")),
            DropdownOption::new("FRIENDS", tr("settings.friends_only")),
            DropdownOption::new("PRIVATE", tr("settings.private")),
        ]
    };
    let select = |id: &'static str,
                  key: &'static str,
                  label: SharedString,
                  value: String,
                  options,
                  window: &mut Window| {
        DropdownSelect::new(id, value, options, move |value, _, _| save(key, value))
            .label(label)
            .width(width)
            .navigation_overrides(chain(&ids, at(id)))
            .render(window)
    };

    let mut privacy: Vec<AnyElement> = vec![
        select(
            PRIVACY_SELECT_ID,
            "profileVisibility",
            tr("settings.profile_visibility"),
            profile,
            visibility(),
            window,
        ),
        select(
            SOUVENIRS_SELECT_ID,
            "souvenirsVisibility",
            tr("settings.souvenirs_visibility"),
            souvenirs,
            visibility(),
            window,
        ),
    ];
    if let Some(value) = screenshots {
        privacy.push(select(
            SCREENSHOTS_SELECT_ID,
            "screenshotsVisibility",
            tr("big_picture.screenshots_visibility_setting"),
            value,
            visibility(),
            window,
        ));
    }
    if let Some(value) = comments {
        privacy.push(select(
            COMMENTS_SELECT_ID,
            "screenshotCommentsPolicy",
            tr("big_picture.screenshots_comments_policy_setting"),
            value,
            vec![
                DropdownOption::new(
                    "EVERYONE",
                    tr("big_picture.screenshots_comments_policy_everyone"),
                ),
                DropdownOption::new(
                    "FRIENDS",
                    tr("big_picture.screenshots_comments_policy_friends"),
                ),
                DropdownOption::new(
                    "NOBODY",
                    tr("big_picture.screenshots_comments_policy_nobody"),
                ),
            ],
            window,
        ));
    }
    privacy.push(
        Checkbox::new(CLOUD_GIFTS_ID, gifts)
            .label(tr("settings.allow_cloud_gifts"))
            .secondary_text(tr("settings.allow_cloud_gifts_description"))
            .block(true)
            .navigation_overrides(chain(&ids, at(CLOUD_GIFTS_ID)))
            .on_change(|checked, _, _| {
                save("allowCloudGifts", if checked { "true" } else { "false" })
            })
            .render(),
    );

    let section_content = |children: Vec<AnyElement>| {
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .children(children)
            .into_any_element()
    };
    let line = |copy: SharedString| {
        div()
            .text_size(px(crate::big_picture::components::copy_size::note(14.)))
            .line_height(relative(1.4))
            .text_color(theme::text())
            .opacity(0.5)
            .child(copy)
            .into_any_element()
    };

    let cloud = vec![
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(cloud_lines.into_iter().map(line))
            .into_any_element(),
        Button::new(HYDRA_CLOUD_ID, cloud_action)
            .full_width()
            .navigation_overrides(chain(&ids, at(HYDRA_CLOUD_ID)))
            .on_click(Handler::new(|_, _| {
                crate::services::checkout::open_checkout(Default::default())
            }))
            .render(window),
    ];

    let blocked: Vec<AnyElement> = if state.blocked.is_empty() {
        vec![line("You have no blocked users.".into())]
    } else {
        state
            .blocked
            .iter()
            .map(|user| {
                let focus_id = format!("account-privacy-blocked-user-{}", user.id);
                let avatar = user.avatar.as_ref().and_then(|url| {
                    art::picture(&format!("bp-blocked-avatar:{url}"), url, |image| {
                        art::cover_fill(&image, 40, 40).into()
                    })
                    .image()
                });
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(theme::spacing(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::spacing(3.)))
                            .child(match avatar {
                                Some(image) => img(ImageSource::Render(image))
                                    .size(px(40.))
                                    .rounded_full()
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element(),
                                None => div()
                                    .size(px(40.))
                                    .rounded_full()
                                    .bg(theme::secondary())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        user.name
                                            .chars()
                                            .next()
                                            .map(|c| c.to_uppercase().to_string())
                                            .unwrap_or_else(|| "?".into()),
                                    )
                                    .into_any_element(),
                            })
                            .child(
                                div()
                                    .text_size(px(
                                        crate::big_picture::components::copy_size::label(14.),
                                    ))
                                    .child(user.name.clone()),
                            ),
                    )
                    .child(
                        Button::new(focus_id.clone(), "Unblock")
                            .variant(Variant::Secondary)
                            .navigation_overrides(chain(&ids, at(&focus_id)))
                            .on_click({
                                let id = user.id.clone();
                                Handler::new(move |_, _| {
                                    if UNBLOCKING.swap(true, Ordering::Relaxed) {
                                        return;
                                    }
                                    crate::pages::settings::account::unblock(
                                        id.clone(),
                                        |unblocked, cx| {
                                            UNBLOCKING.store(false, Ordering::Relaxed);
                                            if unblocked {
                                                toast::show_success(
                                                    tr("settings.user_unblocked").to_string(),
                                                    settings_toast(),
                                                    cx,
                                                );
                                            }
                                            load(cx);
                                        },
                                    )
                                })
                            })
                            .render(window),
                    )
                    .into_any_element()
            })
            .collect()
    };

    // the settings page's region holds these (no group of their own)
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(settings_section(
            &tr("settings.privacy"),
            text(&tr("settings.profile_visibility_description")),
            Some(section_content(privacy)),
        ))
        .child(settings_section(
            "Hydra Cloud",
            text("Check your subscription status and manage your Hydra Cloud plan."),
            Some(section_content(cloud)),
        ))
        .child(settings_section(
            "Blocked Users",
            text("Review the users you have blocked and unblock them anytime."),
            Some(section_content(blocked)),
        ))
        .into_any_element()
}
