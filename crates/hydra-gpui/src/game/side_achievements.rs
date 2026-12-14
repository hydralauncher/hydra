//! The sidebar's achievements section:
//!
//! - signed out (and no RetroAchievements banner to show): the section
//!   with three made-up Terraria achievements blurred (4px, their pictures
//!   blurred again) under the rgba(0,0,0,.7) cover with the 36px lock and
//!   "Sign in to see achievements";
//! - while a Steam game whose store data lists achievements (category 22),
//!   or a RetroAchievements classic, loads its list: four skeleton rows and
//!   the link's bar;
//! - the list: the RetroAchievements connect banner (ra_connect.rs), the
//!   "achievements not synced" link for accounts without Hydra Cloud (opens
//!   the Hydra Cloud modal), the first four achievements (concealed ones
//!   with the dashed eye-closed box and "Hidden achievement", the others
//!   with their description as the native `title`), and See all.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, img, millis, prelude::*,
    px, svg,
};
use hydra_core::achievements::Achievement;
use serde_json::Value;

use super::GamePage;
use super::widgets::skeleton;
use crate::assets::icon;
use crate::nav::NavEvent;
use crate::theme::{self, black, ease, hex, white};

/// button.subscription-required-button's theme slot.
const SUBSCRIPTION: &str = crate::custom_theme::slot::SUBSCRIPTION_REQUIRED_BUTTON;

/// The Steam store category of games with achievements.
const STEAM_ACHIEVEMENTS_CATEGORY: u64 = 22;

/// The signed-out section's made-up achievements: (name, icon, unlocked).
const PLACEHOLDER: [(&str, &str, bool); 3] = [
    (
        "Timber!!",
        "https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/105600/0fbb33098c9da39d1d4771d8209afface9c46e81.jpg",
        true,
    ),
    (
        "Supreme Helper Minion!",
        "https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/105600/0a6ff6a36670c96ceb4d30cf6fd69d2fdf55f38e.jpg",
        false,
    ),
    (
        "Feast of Midas",
        "https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/105600/2d10311274fe7c92ab25cc29afdca86b019ad472.jpg",
        false,
    ),
];

impl GamePage {
    /// The section, or `None` when none of its states applies.
    pub(super) fn render_achievements(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let session = crate::app::session(cx).read(cx);
        // until the session loads, a stored login counts as signed in
        let signed_in = session.signed_in || (!session.loaded && self.api.is_logged_in());
        let subscribed = session.has_subscription;
        let shop = self.route.shop.clone();
        let count = self.achievements.as_ref().map_or(0, Vec::len);
        let ra_banner = crate::components::ra_connect::wanted(&shop, self.ra_game_id);
        // whether the list shows
        let render = (signed_in && count > 0) || ra_banner;
        if !signed_in && !render {
            return Some(self.achievements_signed_out(now, cx));
        }
        // whether the list is still loading
        let pending = !render
            && signed_in
            && self.achievements.is_none()
            && ((shop == "steam"
                && self
                    .details
                    .as_ref()
                    .is_some_and(|d| d.category_ids.contains(&STEAM_ACHIEVEMENTS_CATEGORY)))
                || (shop == "launchbox" && self.ra_game_id.is_some()));
        if pending {
            let started = self.skeleton_started;
            let content = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .children((0..4).map(|_| {
                    div()
                        .p(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(skeleton(Some(54.0), 54.0, 4.0, started))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(skeleton(Some(120.0), 14.0, 4.0, started))
                                .child(skeleton(Some(80.0), 12.0, 4.0, started)),
                        )
                }))
                .child(skeleton(Some(140.0), 20.0, 4.0, started))
                .into_any_element();
            let title = self.tr("game_details.achievements");
            return Some(self.section("achievements", title, now, content, cx));
        }
        if !render {
            return None;
        }

        let list = self.achievements.clone().unwrap_or_default();
        let i18n = crate::app::i18n();
        let title: SharedString = if count > 0 {
            let unlocked = list.iter().filter(|a| a.unlocked).count();
            i18n.t_with(
                "game_details.achievements_count",
                &[
                    ("unlockedCount", unlocked.to_string().into()),
                    ("achievementsCount", count.to_string().into()),
                ],
            )
            .into()
        } else {
            self.tr("game_details.achievements")
        };
        let language = i18n.language().to_string();
        let show_hidden = crate::services::prefs::get()
            .get("showHiddenAchievementsDescription")
            .and_then(Value::as_bool)
            == Some(true);
        let mut shown: Vec<&Achievement> = list.iter().filter(|a| a.unlocked).collect();
        shown.sort_by_key(|a| std::cmp::Reverse(a.unlock_time.unwrap_or(0)));
        shown.extend(list.iter().filter(|a| !a.unlocked));
        // the game's achievements page
        let path = crate::nav::achievements_path(
            &self.achievement_target.0,
            &self.achievement_target.1,
            &self.title,
            None,
        );
        let mut items: Vec<AnyElement> = Vec::new();
        if ra_banner {
            items.push(
                crate::components::ra_connect::banner("sidebar-ra-connect", true)
                    .into_any_element(),
            );
        }
        if !subscribed && count > 0 {
            // .subscription-required-button (13.33px text)
            items.push(
                div()
                    .id("achievements-not-sync")
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_size(px(13.33))
                    .text_color(hex(theme::WARNING))
                    .text_center()
                    .cursor_pointer()
                    .map(|d| crate::custom_theme::apply::surface(d, SUBSCRIPTION, 0.))
                    .hover(|s| crate::custom_theme::apply::hover(s.underline(), SUBSCRIPTION))
                    .on_click(|_, _, _| crate::hydra_cloud::show("achievements"))
                    .child(
                        svg()
                            .path(icon("alert-14"))
                            .size(px(14.))
                            .flex_none()
                            .mt(px(1.))
                            .text_color(
                                crate::custom_theme::apply::icon_color(SUBSCRIPTION)
                                    .unwrap_or(hex(theme::WARNING)),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .child(self.tr("game_details.achievements_not_sync")),
                    )
                    .into_any_element(),
            );
        }
        for a in shown.into_iter().take(4) {
            let key = format!("ach:{}", a.name);
            let concealed = hydra_core::achievement_list::is_concealed(a, show_hidden);
            let locked = !a.unlocked;
            // list__item-image--locked: the color icon in grayscale (not
            // Steam's icongray)
            let picture = if concealed {
                div()
                    .size(px(54.))
                    .flex_none()
                    .rounded(px(4.))
                    .border_1()
                    .border_dashed()
                    .border_color(theme::border())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon("eye-closed-20"))
                            .size(px(20.))
                            .text_color(hex(theme::BODY)),
                    )
                    .into_any_element()
            } else {
                self.images
                    .request(&key, &a.icon, super::Recipe::Fill(54, 54));
                let icon_img = self.images.get(&key).map(|i| i.image.clone());
                div()
                    .size(px(54.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .flex_none()
                    // img.list__item-image {--locked}
                    .map(|d| {
                        let slot = if locked {
                            crate::custom_theme::slot::ACHIEVEMENT_LIST_IMAGE_LOCKED
                        } else {
                            crate::custom_theme::slot::ACHIEVEMENT_LIST_IMAGE
                        };
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::base(d, slot),
                            slot,
                            crate::custom_theme::apply::BoxProps::SIZE,
                        )
                    })
                    .children(
                        icon_img.map(|i| img(i).rounded(px(4.)).size(px(54.)).grayscale(locked)),
                    )
                    .into_any_element()
            };
            let name: SharedString = if concealed {
                crate::app::tr("achievement.hidden_achievement")
            } else {
                a.display_name.clone().into()
            };
            let date = a
                .unlock_time
                .map(|ms| hydra_i18n::date::format_date_time(&language, ms))
                .unwrap_or_default();
            let path = path.clone();
            let row = div()
                .id(SharedString::from(key))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Navigate(path.clone()))))
                .relative()
                .p(px(8.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .gap(px(16.))
                .bg(white(0.0))
                // ul.list > li > a.link.list__item
                .map(|d| {
                    crate::custom_theme::apply::surface(
                        d,
                        crate::custom_theme::slot::ACHIEVEMENT_LIST_ITEM,
                        4.,
                    )
                })
                .transitions(|t| {
                    crate::custom_theme::apply::eased(
                        t.bg(millis(100).with_easing(ease)),
                        crate::custom_theme::slot::ACHIEVEMENT_LIST_ITEM,
                    )
                })
                .hover(|s| {
                    crate::custom_theme::apply::hover(
                        s.bg(white(0.15)),
                        crate::custom_theme::slot::ACHIEVEMENT_LIST_ITEM,
                    )
                })
                .cursor_pointer()
                .child(picture)
                // a long name stays on one line, cut with an ellipsis
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(
                            div()
                                .text_size(px(theme::BODY_SIZE))
                                .line_height(px(20.))
                                .text_color(hex(theme::MUTED))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                // p
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::ACHIEVEMENT_LIST_NAME,
                                    )
                                })
                                .child(name),
                        )
                        .child(
                            div()
                                .text_size(px(11.6))
                                .text_color(hex(theme::MUTED))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                // small
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::ACHIEVEMENT_LIST_TIME,
                                    )
                                })
                                .child(date),
                        ),
                );
            items.push(row.into_any_element());
        }
        if count > 0 {
            items.push(
                div()
                    .id("see-all-achievements")
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::BODY))
                    .cursor_pointer()
                    // a Link (a.link)
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_LINK)
                    })
                    .hover(|s| {
                        crate::custom_theme::apply::hover(
                            s.underline(),
                            crate::custom_theme::slot::CONTENT_LINK,
                        )
                    })
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Navigate(path.clone()))),
                    )
                    .child(self.tr("game_details.see_all_achievements"))
                    .into_any_element(),
            );
        }
        let content = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(items)
            .into_any_element();
        Some(self.section("achievements", title, now, content, cx))
    }

    /// The signed-out section (.achievements-placeholder over the blurred list).
    fn achievements_signed_out(&mut self, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let language = crate::app::i18n().language().to_string();
        let today = hydra_i18n::date::format_date_time(&language, crate::app::now_ms());
        let rows: Vec<_> = PLACEHOLDER
            .iter()
            .enumerate()
            .map(|(i, (name, url, unlocked))| {
                let key = format!("ach-placeholder:{i}");
                self.images.request(&key, url, super::Recipe::Fill(54, 54));
                let picture = self.images.get(&key).map(|i| i.image.clone());
                div()
                    .p(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .size(px(54.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .blur(px(4.))
                            .children(picture.map(|p| {
                                img(p).rounded(px(4.)).size(px(54.)).grayscale(!unlocked)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .line_height(px(20.))
                                    .text_color(hex(theme::MUTED))
                                    .child(*name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.6))
                                    .text_color(hex(theme::MUTED))
                                    .when(*unlocked, |d| d.child(today.clone())),
                            ),
                    )
            })
            .collect();
        let content = div()
            .relative()
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .blur(px(4.))
                    .children(rows),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(black(0.7))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("lock-24"))
                            .size(px(36.))
                            .text_color(hex(theme::BODY)),
                    )
                    .child(
                        // a heading: 1.17em, bold
                        div()
                            .text_size(px(16.38))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(self.tr("game_details.sign_in_to_see_achievements")),
                    ),
            )
            .into_any_element();
        let title = self.tr("game_details.achievements");
        self.section("achievements", title, now, content, cx)
    }
}
