//! The profile's souvenirs row (its own horizontal scroller, a horizontal
//! group that scrolls by item, 24px gaps, 16px padding, the right fade),
//! each card with its 16:9 frame (rare / platinum edge and glow, the
//! content-warning blur), the private eye and the like chip, the
//! achievement icon, the name with "+N", the game line.
//!
//! Data: the main app's `hydra_core::profile::fetch_souvenirs` answer and
//! its helpers (`pages::profile::souvenirs::{primary, warn}`);
//! `HYDRA_DEV_SOUVENIRS_MOCK=1` in a test run answers [`mock`] instead (the
//! account has no souvenirs). A opens the souvenir lightbox; the card's
//! like chip is display only. Near its right edge the row loads the next
//! page.

use std::rc::Rc;

use gpui::{
    AnyElement, ElementTransform, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement,
    SharedString, Styled, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::{Value, json};

use super::super::library::art::{self, Made};
use crate::big_picture::components::{icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

/// The souvenirs row's focus region.
pub const REGION_ID: &str = "profile-souvenirs";

thread_local! {
    /// The profile's user, the souvenirs' owner.
    static OWNER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

thread_local! {
    /// More souvenirs than loaded, and a page loading.
    static PAGING: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// The row's paging state, from the profile's souvenirs.
pub fn set_paging(has_more: bool, loading_more: bool) {
    PAGING.with(|p| p.set((has_more, loading_more)));
}

/// The profile shown is this user's.
pub fn set_owner(user_id: &str) {
    OWNER.with(|o| {
        if *o.borrow() != user_id {
            *o.borrow_mut() = user_id.to_string();
        }
    });
}
const SCROLL_ID: &str = "profile-souvenirs-row";

/// A souvenir card's focus id.
pub fn item_id(souvenir: &Value) -> String {
    format!("profile-souvenir-{}", text(souvenir, "id"))
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A card's width: 32% of the window, from 360px to 440px.
fn card_width(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) * 0.32).clamp(360., 440.)
}

/// The test run's made-up souvenirs (`HYDRA_DEV_SOUVENIRS_MOCK`): a plain
/// one with two achievements, a rare private one, a platinum one with the
/// adult-content descriptor (blurred), on Steam store art.
pub fn mock() -> Value {
    let art = |app: &str| {
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app}/header.jpg"
        )
    };
    let achievement = |name: &str, display: &str, rare: bool, platinum: bool| {
        json!({ "name": name, "displayName": display, "description": "",
                "achievementIcon": null, "unlockTime": 1_763_000_000_000i64,
                "points": null, "isRare": rare, "isPlatinum": platinum })
    };
    json!({
        "total": 3,
        "items": [
            { "id": "mock-souvenir-1", "imageUrl": art("1091500"), "gameTitle": "Cyberpunk 2077",
              "gameIconUrl": null, "primaryAchievementName": "A1", "visibility": "PUBLIC",
              "likeCount": 4, "likedByMe": false, "capturedAt": "2026-11-10T20:00:00.000Z",
              "achievements": [achievement("A1", "The Fool", false, false),
                               achievement("A2", "The Lovers", false, false)] },
            { "id": "mock-souvenir-2", "imageUrl": art("292030"), "gameTitle": "The Witcher 3: Wild Hunt",
              "gameIconUrl": null, "primaryAchievementName": "B1", "visibility": "PRIVATE",
              "likeCount": 0, "likedByMe": false, "capturedAt": "2026-11-09T20:00:00.000Z",
              "achievements": [achievement("B1", "Lilac and Gooseberries", true, false)] },
            { "id": "mock-souvenir-3", "imageUrl": art("1245620"), "gameTitle": "ELDEN RING",
              "gameIconUrl": null, "primaryAchievementName": "C1", "visibility": "PUBLIC",
              "likeCount": 12, "likedByMe": true, "capturedAt": "2026-11-08T20:00:00.000Z",
              "gameContentDescriptorIds": [3],
              "achievements": [achievement("C1", "Elden Ring", false, true)] }
        ]
    })
}

/// Whether the test run answers the souvenirs with [`mock`].
pub fn mocked() -> bool {
    std::env::var_os("HYDRA_DEV_SOUVENIRS_MOCK").is_some()
        && hydra_core::test_mode::account_writes_blocked()
}

const CARDS_BUILT_AROUND: f32 = 2.;

fn near_view(index: usize, card_w: f32, offset: f32, view: f32) -> bool {
    let step = card_w + theme::spacing(3.);
    let left = theme::spacing(2.) + index as f32 * step + offset;
    let margin = CARDS_BUILT_AROUND * step;
    left + card_w > -margin && left < view + margin
}

/// The souvenirs row: `up` / `down` for every card, the first card's left
/// is the sidebar's profile item.
pub fn row(
    items: &Rc<Vec<Value>>,
    up: Option<&str>,
    down: Option<&str>,
    scroll: &gpui::ScrollHandle,
    window: &mut Window,
) -> AnyElement {
    let ids: Vec<String> = items.iter().map(item_id).collect();
    let target = |id: Option<&str>| match id {
        Some(id) => FocusOverrideTarget::item(id.to_string()),
        None => FocusOverrideTarget::Block,
    };
    let w = card_width(window);
    let offset = f32::from(scroll.offset().x);
    let view = f32::from(window.viewport_size().width);
    let cards: Vec<AnyElement> = Group::horizontal(REGION_ID)
        .auto_scroll_mode(hydra_bp_nav::FocusAutoScrollMode::Item)
        .scope(|| {
            nav::elements::in_scroll(SCROLL_ID, || {
                items
                    .iter()
                    .enumerate()
                    .map(|(index, souvenir)| {
                        let left = match index.checked_sub(1) {
                            Some(previous) => FocusOverrideTarget::item(ids[previous].clone()),
                            None => FocusOverrideTarget::item(
                                nav::layout::BIG_PICTURE_SIDEBAR_PROFILE_ID.to_string(),
                            ),
                            // (the sidebar's profile item)
                        };
                        let right = target(ids.get(index + 1).map(String::as_str));
                        let overrides = FocusOverrides::new()
                            .with(FocusDirection::Up, target(up))
                            .with(FocusDirection::Down, target(down))
                            .with(FocusDirection::Left, left)
                            .with(FocusDirection::Right, right);
                        let id = &ids[index];
                        if !near_view(index, w, offset, view) && !nav::is_focused(id) {
                            return FocusItem::new(id.clone())
                                .navigation_overrides(overrides)
                                .wrap(
                                    div()
                                        .id(SharedString::from(id.clone()))
                                        .flex_none()
                                        .w(px(w))
                                        .h(px(w * 9. / 16.)),
                                )
                                .into_any_element();
                        }
                        card(souvenir, id, w, overrides, (items, index), window)
                    })
                    .collect()
            })
        });
    // the load-more sentinel: within 640px of the row's right edge, the
    // next page
    let (has_more, loading_more) = PAGING.with(|p| p.get());
    if has_more && !loading_more {
        let remaining = f32::from(scroll.max_offset().x) + f32::from(scroll.offset().x);
        if remaining <= 640. {
            window.on_next_frame(|_, cx| super::load_more_souvenirs(cx));
        }
    }
    let fade_w = (f32::from(window.viewport_size().width) * 0.18).clamp(120., 240.);
    let device_w = (fade_w * window.scale_factor()).round() as u32;
    let fade = art::art(&format!("bp-souvenir-row-fade:{device_w}"), move |_| {
        Some(Made::from(art::linear_gradient_image(
            device_w,
            1,
            90.,
            &[
                (art::Premul::rgba(8, 8, 8, 0.), 0.),
                (art::Premul::rgba(8, 8, 8, 1.), 1.),
            ],
            &[None],
        )))
    });
    div()
        .relative()
        .min_w_0()
        .child(nav::elements::scroll_probe(SCROLL_ID, scroll))
        .child(nav::elements::region_probe(REGION_ID))
        .child(
            div()
                .id(SCROLL_ID)
                .relative()
                .flex()
                .gap(px(theme::spacing(3.)))
                .p(px(theme::spacing(2.)))
                // a GPUI scroller is a layer: the page's background keeps
                // its text LCD, as the screenshot row does
                .bg(theme::background())
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .on_scroll_wheel(
                    crate::big_picture::components::scroll_area::wheel_to_horizontal(
                        scroll.clone(),
                    ),
                )
                .track_scroll(scroll)
                .children(cards),
        )
        .children(fade.image().map(|image| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(fade_w))
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
        }))
        .into_any_element()
}

/// One souvenir card.
fn card(
    souvenir: &Value,
    id: &str,
    w: f32,
    overrides: FocusOverrides,
    (items, index): (&Rc<Vec<Value>>, usize),
    window: &mut Window,
) -> AnyElement {
    let achievement = crate::pages::profile::souvenirs::primary(souvenir);
    let rare = achievement.get("isRare").and_then(Value::as_bool) == Some(true);
    let platinum = achievement.get("isPlatinum").and_then(Value::as_bool) == Some(true);
    // the visual variant: platinum, else rare
    let edge = if platinum {
        Some((12u8, 241u8, 202u8))
    } else if rare {
        Some((244, 165, 16))
    } else {
        None
    };
    let lit = nav::is_focus_visible(id)
        || (nav::pointer_events() && crate::big_picture::components::fx::hovered(id));
    let h = w * 9. / 16.;
    let warn = crate::pages::profile::souvenirs::warn(souvenir);
    let scale = window.scale_factor();
    let url = text(souvenir, "imageUrl");
    // the rare / platinum frame's 1px border: the picture is the box inside it
    let inset = if edge.is_some() { 1. } else { 0. };
    let (pw, ph) = (w - 2. * inset, h - 2. * inset);
    let picture = (!url.is_empty()).then(|| {
        let (dw, dh) = ((pw * scale).round() as u32, (ph * scale).round() as u32);
        let url = url.to_string();
        art::picture(
            &format!("bp-souvenir:{dw}x{dh}:{url}"),
            &url,
            move |image| {
                Made::from(art::cover_fill_box(
                    &image,
                    dw,
                    dh,
                    // the cover-fit picture, drawn into the snapped rows
                    art::Snap::img_dest(0., 0., pw, ph, scale),
                ))
            },
        )
    });
    let image = picture.as_ref().and_then(art::Art::image);
    let failed = picture.as_ref().is_none_or(art::Art::is_failed);
    let shadow = |glow: Option<(u8, u8, u8)>| {
        let mut shadows = vec![crate::big_picture::components::css_shadow(
            0.,
            4.,
            12.,
            theme::rgba8(0, 0, 0, 0.35),
        )];
        if let Some((r, g, b)) = glow {
            shadows.push(crate::big_picture::components::css_shadow(
                0.,
                0.,
                16.,
                theme::rgba8(r, g, b, 0.28),
            ));
        }
        shadows
    };
    let frame =
        div()
            .relative()
            .w_full()
            .h(px(h))
            .flex_none()
            .rounded(px(12.))
            .bg(theme::surface())
            .when_some(edge, |d, (r, g, b)| {
                d.border_1()
                    .border_color(theme::rgba8(r, g, b, 1.))
                    .shadow(shadow(edge))
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(12.))
                    .overflow_hidden()
                    .when(failed || image.is_none(), |d| {
                        // no picture: the image icon at 0.55 opacity
                        d.flex().items_center().justify_center().child(
                            div()
                                .opacity(0.55)
                                .child(icon("image", 40., theme::text_secondary())),
                        )
                    })
                    .children(image.map(|image| {
                        // content warning: an 18px blur, brightness 0.55, scale 1.12
                        div()
                            .absolute()
                            .inset_0()
                            .when(warn, |d| {
                                d.transform(ElementTransform::scale(1.12)).blur(px(18.))
                            })
                            .child(
                                img(ImageSource::Render(image))
                                    .size_full()
                                    .rounded(px(12.))
                                    .object_fit(ObjectFit::Fill),
                            )
                            .when(warn, |d| {
                                d.child(div().absolute().inset_0().bg(theme::rgba8(0, 0, 0, 0.45)))
                            })
                    })),
            )
            .child(actions(souvenir, id));
    let title = SharedString::from(text(&achievement, "displayName").to_string());
    let others = souvenir
        .get("achievements")
        .and_then(Value::as_array)
        .map_or(0, |a| a.len().saturating_sub(1));
    let achievement_icon = text(&achievement, "achievementIcon").to_string();
    let copy = div()
        .flex()
        .items_center()
        .gap(px(theme::spacing(2.)))
        .min_w_0()
        .px(px(theme::spacing(0.5)))
        .child(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(40.))
                .rounded(px(6.))
                .overflow_hidden()
                .bg(theme::surface())
                .map(|d| {
                    if achievement_icon.is_empty() {
                        d.child(icon("trophy", 22., theme::text_secondary()))
                    } else {
                        d.child(
                            img(achievement_icon.clone())
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(6.))
                                .object_fit(ObjectFit::Cover),
                        )
                    }
                }),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .flex_col()
                .gap(px(theme::spacing(0.25)))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(16.))
                        .line_height(theme::normal_line_height(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(title),
                        )
                        .when(others > 0, |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .ml(px(3.))
                                    .text_size(px(14.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(theme::text_secondary())
                                    .child(format!("+{others}")),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(1.5)))
                        .min_w_0()
                        .child(
                            div()
                                .flex_none()
                                .size(px(16.))
                                .rounded(px(4.))
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("game-controller", 12., theme::text_secondary())),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .text_color(theme::text_secondary())
                                .child(text(souvenir, "gameTitle").to_string()),
                        ),
                ),
        );
    // A: the lightbox with the profile's souvenirs, at this one
    let list = items.clone();
    let activate = Handler::new(move |_, cx| {
        let owner = OWNER.with(|o| o.borrow().clone());
        super::souvenir_lightbox::open(list.to_vec(), index, owner, cx);
    });
    let body = div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(theme::spacing(1.5)))
        .w(px(w))
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(frame)
        .child(copy)
        // hovered or focused: 2px white, 4px out, 12px corners
        .when(lit, |d| d.child(outline(2., 4., 12., theme::white(1.))));
    let body = crate::big_picture::components::fx::track_hover(body, id);
    FocusItem::new(id.to_string())
        .navigation_overrides(overrides)
        .primary(activate.clone())
        .on_click(activate)
        .wrap(body)
        .into_any_element()
}

/// The private eye and the like chip.
fn actions(souvenir: &Value, id: &str) -> AnyElement {
    let chip = || {
        div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .border_1()
            .border_color(theme::white(0.15))
            .rounded(px(6.))
            .bg(theme::rgba8(0, 0, 0, 0.4))
            .backdrop_blur(px(8.))
            .shadow(vec![crate::big_picture::components::css_shadow(
                0.,
                2.,
                4.,
                theme::rgba8(0, 0, 0, 0.2),
            )])
            .text_color(theme::white(0.9))
    };
    let liked = souvenir.get("likedByMe").and_then(Value::as_bool) == Some(true);
    let count = souvenir
        .get("likeCount")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let private = text(souvenir, "visibility") == "PRIVATE";
    let _ = id;
    div()
        .absolute()
        .top(px(theme::spacing(1.5)))
        .right(px(theme::spacing(1.5)))
        .flex()
        .items_center()
        .gap(px(theme::spacing(0.5)))
        .when(private, |d| {
            d.child(
                chip()
                    .w(px(32.))
                    .child(icon("eye-closed-bold", 18., theme::white(0.9))),
            )
        })
        .child(
            chip()
                .min_w(px(32.))
                .px(px(theme::spacing(1.)))
                .gap(px(theme::spacing(0.5)))
                .child(icon(
                    if liked { "heart-fill" } else { "heart" },
                    18.,
                    theme::white(0.9),
                ))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .child(count.to_string()),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::near_view;

    #[test]
    fn only_the_cards_around_the_view_are_near() {
        let near = |offset| -> Vec<usize> {
            (0..50)
                .filter(|index| near_view(*index, 400., offset, 1200.))
                .collect()
        };
        assert_eq!(near(0.).first(), Some(&0));
        assert!(near(0.).len() <= 6);
        assert!(near(-8000.).len() <= 8);
        assert!(!near(-8000.).contains(&0));
    }
}
