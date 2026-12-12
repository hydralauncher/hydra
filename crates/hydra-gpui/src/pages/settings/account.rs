//! The Account tab: privacy selects, the account's username and email, the
//! Hydra Cloud subscription, cloud gifts and blocked users.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*,
    px, svg,
};
use hydra_core::api::Options;
use serde_json::{Map, Value, json};

use super::{SettingsPage, group_title, labeled};
use crate::app::{self, tr, tr_count, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::select::SelectOption;
use crate::components::{ButtonTheme, button, toast};
use crate::services::auth_window::Page;
use crate::theme::{self, hex};
use crate::ui_thread;

pub struct Blocked {
    id: String,
    name: SharedString,
    avatar: Option<Arc<RenderImage>>,
}

fn text(user: &Value, key: &str) -> String {
    user.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The Hydra Cloud section: the small lines and the button label.
pub(crate) fn cloud_section(user: &Value) -> (Vec<SharedString>, SharedString) {
    let subscription = user.get("subscription");
    let expires = subscription
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(expires_ms) = hydra_core::library::parse_iso_millis(expires) else {
        return (
            vec![tr("settings.no_subscription")],
            tr("settings.become_subscriber"),
        );
    };
    let language = app::i18n().language().to_string();
    let date = hydra_i18n::date::format_date(&language, expires_ms);
    if expires_ms > app::now_ms() {
        let renewing = subscription
            .and_then(|s| s.get("status"))
            .and_then(Value::as_str)
            == Some("active");
        let lines = if renewing {
            vec![
                tr_with(
                    "settings.subscription_renews_on",
                    &[("date", date.as_str().into())],
                ),
                tr("settings.bill_sent_until"),
            ]
        } else {
            vec![
                tr("settings.subscription_renew_cancelled"),
                tr_with(
                    "settings.subscription_active_until",
                    &[("date", date.as_str().into())],
                ),
            ]
        };
        return (lines, tr("settings.manage_subscription"));
    }
    (
        vec![tr_with(
            "settings.subscription_expired_at",
            &[("date", date.as_str().into())],
        )],
        tr("settings.renew_subscription"),
    )
}

/// The two-factor group's line, its button label and the auth page the
/// button opens. None when `/profile/me` has no `twoFactor` (an API from
/// before two-factor): the group stays hidden rather than read "Off".
fn two_factor_section(user: &Value) -> Option<(SharedString, SharedString, Page)> {
    let two_factor = user.get("twoFactor")?;
    if two_factor.is_null() {
        return Some((
            tr("settings.two_factor_off"),
            tr("settings.two_factor_set_up"),
            Page::TwoFactorSetup,
        ));
    }
    let language = app::i18n().language().to_string();
    let date = two_factor
        .get("enabledAt")
        .and_then(Value::as_str)
        .and_then(hydra_core::library::parse_iso_millis)
        .map(|ms| hydra_i18n::date::format_date(&language, ms))
        .unwrap_or_default();
    let left = two_factor
        .get("recoveryCodesLeft")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    Some((
        tr_count(
            "settings.two_factor_on_since",
            left,
            &[("date", date.as_str().into())],
        ),
        tr("settings.two_factor_manage"),
        Page::TwoFactor,
    ))
}

/// Saves the form's values for the visibility selects and cloud gifts;
/// the screenshot privacy selects patch only their field. `done` gets
/// whether `PATCH /profile` succeeded (the user details patched first).
pub(crate) fn save_account(
    key: &str,
    value: &str,
    done: impl FnOnce(bool, &mut App) + Send + 'static,
) {
    let user = app::user_details().unwrap_or(Value::Null);
    let mut body = Map::new();
    if key == "screenshotsVisibility" || key == "screenshotCommentsPolicy" {
        body.insert(key.into(), json!(value));
    } else {
        let mut profile = Some(text(&user, "profileVisibility"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PUBLIC".into());
        let mut souvenirs = Some(text(&user, "souvenirsVisibility"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PRIVATE".into());
        let mut gifts = user
            .get("allowCloudGifts")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        match key {
            "profileVisibility" => profile = value.to_string(),
            "souvenirsVisibility" => souvenirs = value.to_string(),
            "allowCloudGifts" => gifts = value == "true",
            _ => {}
        }
        body.insert("profileVisibility".into(), json!(profile));
        body.insert("allowCloudGifts".into(), json!(gifts));
        body.insert("souvenirsVisibility".into(), json!(souvenirs));
    }
    let api = app::api();
    ui_thread::spawn(
        "account-save",
        {
            let body = body.clone();
            move || api.patch("/profile", &Value::Object(body), Options::default())
        },
        move |result, cx| match result {
            Ok(_) => {
                app::patch_user_details(&body, cx);
                done(true, cx);
            }
            Err(error) => {
                log::error!("Failed to update the profile: {error}");
                done(false, cx);
            }
        },
    );
}

/// Unblocks the user; `done` gets whether it worked.
pub(crate) fn unblock(id: String, done: impl FnOnce(bool, &mut App) + Send + 'static) {
    let api = app::api();
    ui_thread::spawn(
        "unblock",
        move || {
            api.post(
                &format!("/users/{id}/unblock"),
                &Value::Null,
                Options::default(),
            )
        },
        move |result, cx| done(result.is_ok(), cx),
    );
}

impl SettingsPage {
    /// The tab opened: the blocked users (take 12), avatars in grayscale.
    pub(super) fn fetch_blocked(&mut self, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "blocked-users",
            move || {
                api.get(
                    "/profile/blocks",
                    &[("take", "12".into()), ("skip", "0".into())],
                    Options::default(),
                )
                .ok()
                .and_then(|v| v.get("blocks").and_then(Value::as_array).cloned())
                .unwrap_or_default()
            },
            move |blocks, cx| {
                let urls: Vec<(usize, String)> = blocks
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, text(b, "profileImageUrl")))
                    .filter(|(_, u)| !u.is_empty())
                    .collect();
                let _ = weak.update(cx, |page, cx| {
                    page.blocked = blocks
                        .iter()
                        .map(|b| Blocked {
                            id: text(b, "id"),
                            name: crate::app::collapse_spaces(&text(b, "displayName")).into(),
                            avatar: None,
                        })
                        .collect();
                    cx.notify();
                });
                for (index, url) in urls {
                    let weak = weak.clone();
                    crate::images::load_square_grayscale(url, 32, move |image, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(b) = page.blocked.get_mut(index) {
                                b.avatar = Some(image);
                                cx.notify();
                            }
                        });
                    });
                }
            },
        );
    }

    fn save_account(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        self.account_busy = true;
        let screenshot_field = key == "screenshotsVisibility" || key == "screenshotCommentsPolicy";
        let weak = cx.entity().downgrade();
        save_account(key, value, move |saved, cx| {
            if saved {
                toast::success(tr("settings.changes_saved"), cx);
            } else if screenshot_field {
                toast::error(tr("screenshots.update_failed"), cx);
            }
            let _ = weak.update(cx, |page, cx| {
                page.account_busy = false;
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Unblocks the user, then loads the blocked users again.
    fn unblock(&mut self, id: String, cx: &mut Context<Self>) {
        self.unblocking = true;
        let weak = cx.entity().downgrade();
        unblock(id, move |unblocked, cx| {
            if unblocked {
                toast::success(tr("settings.user_unblocked"), cx);
            }
            let _ = weak.update(cx, |page, cx| {
                page.unblocking = false;
                page.fetch_blocked(cx);
            });
        });
        cx.notify();
    }

    pub(super) fn account_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(user) = app::user_details() else {
            return div().into_any_element();
        };
        let visibility = vec![
            SelectOption::new("PUBLIC", tr("settings.public")),
            SelectOption::new("FRIENDS", tr("settings.friends_only")),
            SelectOption::new("PRIVATE", tr("settings.private")),
        ];
        let comments = vec![
            SelectOption::new("EVERYONE", tr("screenshots.comments_policy_everyone")),
            SelectOption::new("FRIENDS", tr("screenshots.comments_policy_friends")),
            SelectOption::new("NOBODY", tr("screenshots.comments_policy_nobody")),
        ];
        let profile = Some(text(&user, "profileVisibility"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PUBLIC".into());
        let souvenirs = Some(text(&user, "souvenirsVisibility"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PRIVATE".into());
        let screenshots = text(&user, "screenshotsVisibility");
        let policy = text(&user, "screenshotCommentsPolicy");
        let screenshots_feature = crate::services::features::enabled("SCREENSHOTS");
        let show_screenshots = screenshots_feature && !screenshots.is_empty();
        let show_policy = screenshots_feature
            && crate::services::features::enabled("SCREENSHOT_COMMENTS")
            && !policy.is_empty();
        let (lines, action) = cloud_section(&user);
        let two_factor = two_factor_section(&user);
        let gifts = user
            .get("allowCloudGifts")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let email = text(&user, "email");

        let profile_select = self.profile_visibility.render_with(
            "settings-profile-visibility",
            &visibility,
            &profile,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |p: &mut SettingsPage| &mut p.profile_visibility,
            |p: &mut SettingsPage, v, _, cx| p.save_account("profileVisibility", &v, cx),
        );
        let souvenirs_select = self.souvenirs_visibility.render_with(
            "settings-souvenirs-visibility",
            &visibility,
            &souvenirs,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |p: &mut SettingsPage| &mut p.souvenirs_visibility,
            |p: &mut SettingsPage, v, _, cx| p.save_account("souvenirsVisibility", &v, cx),
        );
        let screenshots_select = show_screenshots.then(|| {
            self.screenshots_visibility.render_with(
                "settings-screenshots-visibility",
                &visibility,
                &screenshots,
                false,
                crate::components::select::SelectLook {
                    fit_content: true,
                    ..Default::default()
                },
                window,
                cx,
                |p: &mut SettingsPage| &mut p.screenshots_visibility,
                |p: &mut SettingsPage, v, _, cx| p.save_account("screenshotsVisibility", &v, cx),
            )
        });
        let policy_select = show_policy.then(|| {
            self.comments_policy.render_with(
                "settings-comments-policy",
                &comments,
                &policy,
                false,
                crate::components::select::SelectLook {
                    fit_content: true,
                    ..Default::default()
                },
                window,
                cx,
                |p: &mut SettingsPage| &mut p.comments_policy,
                |p: &mut SettingsPage, v, _, cx| p.save_account("screenshotCommentsPolicy", &v, cx),
            )
        });
        let select_row =
            |label: SharedString, select: AnyElement| labeled(label, div().flex().child(select));
        let bold = |t: SharedString| {
            div()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::BODY))
                .child(t)
        };
        let value_line = |t: SharedString| {
            div()
                .h(px(20.))
                .flex()
                .items_center()
                .text_color(hex(theme::BODY))
                .child(t)
        };
        let blocked: Vec<AnyElement> = self
            .blocked
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let id = b.id.clone();
                let unblocking = self.unblocking;
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(theme::border())
                            .bg(hex(theme::BACKGROUND))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| match &b.avatar {
                                Some(image) => {
                                    d.child(img(image.clone()).rounded(px(3.)).size_full())
                                }
                                None => d.child(
                                    svg()
                                        .path(icon("person"))
                                        .size(px(19.))
                                        .text_color(hex(theme::MUTED)),
                                ),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(hex(theme::BODY))
                            .child(b.name.clone()),
                    )
                    .child(
                        div()
                            .id(("unblock", i))
                            .when(unblocking, |d| d.opacity(theme::DISABLED_OPACITY))
                            .when(!unblocking, |d| {
                                d.cursor_pointer().on_click(cx.listener(
                                    move |page: &mut SettingsPage, _, _, cx| {
                                        page.unblock(id.clone(), cx)
                                    },
                                ))
                            })
                            .child(
                                svg()
                                    .path(icon("x-circle-fill"))
                                    .size(px(16.))
                                    .text_color(hex(theme::DANGER)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let busy = self.account_busy;
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(select_row(
                tr("settings.profile_visibility"),
                profile_select,
            ))
            .child(select_row(
                tr("settings.souvenirs_visibility"),
                souvenirs_select,
            ))
            .children(
                screenshots_select
                    .map(|s| select_row(tr("screenshots.privacy_screenshots_visibility"), s)),
            )
            .children(
                policy_select
                    .map(|s| select_row(tr("screenshots.privacy_screenshot_comments_policy"), s)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(bold(tr("settings.current_username")))
                    .child(value_line(text(&user, "username").into()))
                    .child(bold(tr("settings.current_email")))
                    .child(value_line(if email.is_empty() {
                        tr("settings.no_email_account")
                    } else {
                        email.into()
                    }))
                    .child(
                        div()
                            .pt(px(8.))
                            .flex()
                            .gap(px(8.))
                            .child(
                                button("account-update-email", ButtonTheme::Outline)
                                    .glyph("mail", 16.)
                                    .label(tr("settings.update_email"))
                                    .on_click(|_, _, cx| {
                                        crate::services::auth_window::open(
                                            crate::services::auth_window::Page::UpdateEmail,
                                            cx,
                                        )
                                    }),
                            )
                            .child(
                                button("account-update-password", ButtonTheme::Outline)
                                    .glyph("key", 16.)
                                    .label(tr("settings.update_password"))
                                    .on_click(|_, _, cx| {
                                        crate::services::auth_window::open(
                                            crate::services::auth_window::Page::UpdatePassword,
                                            cx,
                                        )
                                    }),
                            ),
                    ),
            )
            .children(two_factor.map(|(line, label, page)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(group_title(tr("settings.two_factor_title")))
                    .child(
                        div().flex().flex_col().gap(px(16.)).child(
                            div()
                                .text_size(px(11.67))
                                .text_color(hex(theme::BODY))
                                .child(line),
                        ),
                    )
                    .child(
                        div().flex().child(
                            button("account-two-factor", ButtonTheme::Outline)
                                .glyph("shield-check", 16.)
                                .label(label)
                                .on_click(move |_, _, cx| {
                                    crate::services::auth_window::open(page, cx)
                                }),
                        ),
                    )
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(group_title(tr("settings.hydra_cloud")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .children(lines.into_iter().map(|l| {
                                div()
                                    .text_size(px(11.67))
                                    .text_color(hex(theme::BODY))
                                    .child(l)
                            })),
                    )
                    .child(
                        div().flex().child(
                            button("account-checkout", ButtonTheme::Outline)
                                .glyph("cloud", 16.)
                                .label(action)
                                .on_click(|_, _, _| {
                                    crate::services::checkout::open_checkout(Default::default())
                                }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(group_title(tr("settings.cloud_gifts")))
                    .child(
                        checkbox(
                            "account-gifts",
                            gifts,
                            tr("settings.allow_cloud_gifts"),
                            busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                page.save_account(
                                    "allowCloudGifts",
                                    if gifts { "false" } else { "true" },
                                    cx,
                                )
                            }))
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(group_title(tr("settings.blocked_users")))
                    .when(blocked.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(11.67))
                                .text_color(hex(theme::BODY))
                                .child(tr("settings.no_users_blocked")),
                        )
                    })
                    .children(blocked),
            )
            .into_any_element()
    }
}
