use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, PathStyle, RenderImage, SharedString, StatefulInteractiveElement,
    StrokeOptions, Styled, Window, canvas, div, img, point, prelude::*, px,
};
use hydra_core::frames::{AssetType, ShopCollection, ShopFrame};
use lyon::tessellation::{LineCap, LineJoin};

use super::data::{self, FrameState};
use super::{CHROME, INK, SUBTLE, ShopPage, line, line_strong, ts, ts_with};
use crate::components::filter_trigger::HOVER_MS;
use crate::components::gamification::frame::{framed_avatar_asset, framed_avatar_asset_still};
use crate::components::gamification::{coin_icon, number};
use crate::custom_theme::{apply, slot};
use crate::theme::{self, Tween, hex, mix};

pub const WIDTH: f32 = 220.0;
pub const ART_HEIGHT: f32 = 140.0;
pub const APPEAR_MS: f32 = 220.0;
const FRAME_SIZE: f32 = 64.0;
const LIFT_PX: f32 = 2.0;
const APPEAR_SCALE_FROM: f32 = 0.96;
const CHECK_BOX: f32 = 16.0;
const CHECK_SIZE: f32 = 12.0;
const BUTTON_TEXT: f32 = theme::BUTTON_SIZE;

struct Hover {
    lift: Tween,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Live {
    Animated,
    Still,
}

pub struct Labels {
    equip: SharedString,
    equipped_on_profile: SharedString,
    tag_equipped: SharedString,
    tag_new: SharedString,
    in_collection: SharedString,
    kind_animated: SharedString,
    kind_simple: SharedString,
}

impl Labels {
    pub fn new() -> Labels {
        Labels {
            equip: ts("equip"),
            equipped_on_profile: ts("equipped_on_profile"),
            tag_equipped: ts("tag_equipped"),
            tag_new: ts("tag_new"),
            in_collection: ts("in_collection"),
            kind_animated: ts("kind_animated"),
            kind_simple: ts("kind_simple"),
        }
    }

    pub fn byline(&self, collection: &ShopCollection) -> [SharedString; 2] {
        [&self.kind_animated, &self.kind_simple].map(|kind| {
            ts_with(
                "kind_by_author",
                &[
                    ("kind", kind.to_string().into()),
                    ("author", collection.author.name.clone().into()),
                ],
            )
        })
    }
}

pub struct Shown<'a> {
    pub frame: &'a ShopFrame,
    pub labels: &'a Labels,
    pub byline: &'a [SharedString; 2],
    pub coins: i64,
    pub now_ms: i64,
    pub live: Live,
    pub tall: bool,
    pub appear: f32,
    pub dots: Arc<RenderImage>,
}

fn price(muted: bool) -> gpui::Div {
    div()
        .mt(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(theme::HINT_SIZE))
        .map(|d| {
            if muted {
                d.text_color(hex(SUBTLE))
            } else {
                d.font_weight(FontWeight::BOLD).text_color(hex(INK))
            }
        })
}

fn render_price(shown: &Shown) -> AnyElement {
    let (frame, coins) = (shown.frame, shown.coins);
    let row = |muted: bool| {
        let d = price(muted).map(|d| apply::base(d, slot::SHOP_PRICE));
        if shown.tall { d.min_h(px(28.)) } else { d }
    };
    match data::frame_state(frame, coins) {
        FrameState::Owned if frame.is_equipped => row(true)
            .child(shown.labels.equipped_on_profile.clone())
            .into_any_element(),
        FrameState::Owned => price(false)
            .self_start()
            .h(px(28.))
            .px(px(12.))
            .border_1()
            .border_color(hex(INK))
            .rounded(px(6.))
            .text_size(px(theme::SMALL_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|d| apply::base(d, slot::SHOP_PRICE))
            .child(shown.labels.equip.clone())
            .into_any_element(),
        FrameState::Short => row(true)
            .child(coin_icon(16.))
            .child(ts_with(
                "price_short",
                &[
                    ("price", number(frame.price).into()),
                    ("missing", number(frame.price - coins).into()),
                ],
            ))
            .into_any_element(),
        FrameState::Buy => row(false)
            .child(coin_icon(16.))
            .child(number(frame.price))
            .into_any_element(),
    }
}

fn owned_check() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds: Bounds<gpui::Pixels>, _, window, _| {
            let k = CHECK_SIZE / CHECK_BOX;
            let at =
                |x: f32, y: f32| point(bounds.origin.x + px(x * k), bounds.origin.y + px(y * k));
            let mut path = PathBuilder::stroke(px(2.0 * k)).with_style(PathStyle::Stroke(
                StrokeOptions::default()
                    .with_line_width(2.0 * k)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            ));
            path.move_to(at(4.0, 8.4));
            path.line_to(at(6.8, 11.0));
            path.line_to(at(12.0, 5.2));
            if let Ok(path) = path.build() {
                window.paint_path(path, hex(CHROME));
            }
        },
    )
    .size(px(12.))
    .into_any_element()
}

fn render_tag(shown: &Shown) -> Option<AnyElement> {
    let frame = shown.frame;
    let tag = |text: SharedString| {
        div()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .px(px(4.))
            .py(px(2.))
            .rounded(px(6.))
            .bg(hex(INK))
            .text_color(hex(CHROME))
            .text_size(px(theme::TINY_SIZE))
            .line_height(px(14.))
            .font_weight(FontWeight::BOLD)
            .map(|d| apply::base(d, slot::SHOP_TAG))
            .child(text)
            .into_any_element()
    };
    if frame.is_equipped {
        return Some(tag(shown.labels.tag_equipped.clone()));
    }
    if frame.is_owned {
        let check = div()
            .id(SharedString::from(format!("shop-owned-{}", frame.key)))
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .size(px(20.))
            .rounded_full()
            .bg(hex(INK))
            .flex()
            .items_center()
            .justify_center()
            .child(owned_check());
        return Some(
            crate::components::title_tip::title(check, shown.labels.in_collection.clone())
                .into_any_element(),
        );
    }
    data::is_new(frame, shown.now_ms).then(|| tag(shown.labels.tag_new.clone()))
}

pub fn render(
    shown: Shown,
    animating: &mut bool,
    window: &mut Window,
    cx: &mut Context<ShopPage>,
) -> AnyElement {
    let frame = shown.frame;
    let key = frame.key.clone();
    let now = Instant::now();
    let state = window.use_keyed_state(
        SharedString::from(format!("shop-card-hover-{key}")),
        cx,
        |_, _| Hover {
            lift: Tween::new(0.0, HOVER_MS as f32, theme::ease),
        },
    );
    let (lift, lifting) = state.update(cx, |h, _| (h.lift.value(now), h.lift.running(now)));
    *animating |= lifting;
    let asset = match shown.live {
        Live::Animated => framed_avatar_asset(FRAME_SIZE, None, &frame.asset(), window),
        Live::Still => framed_avatar_asset_still(FRAME_SIZE, None, &frame.asset(), window),
    };
    let art = div()
        .relative()
        .h(px(ART_HEIGHT))
        .rounded_t(px(3.))
        .overflow_hidden()
        .bg(hex(CHROME))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| apply::base(d, slot::SHOP_ITEM_ART))
        .child(
            img(shown.dots.clone())
                .absolute()
                .left_0()
                .top_0()
                .w(px(WIDTH))
                .h(px(ART_HEIGHT)),
        )
        .child(asset)
        .children(render_tag(&shown));
    let byline = if frame.asset_type == AssetType::Video {
        &shown.byline[0]
    } else {
        &shown.byline[1]
    };
    let meta = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .pt(px(12.))
        .px(px(16.))
        .pb(px(16.))
        .map(|d| apply::base(d, slot::SHOP_ITEM_META))
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(SUBTLE))
                .child(byline.clone()),
        )
        .child(
            div()
                .text_size(px(BUTTON_TEXT))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(INK))
                .child(frame.name.clone()),
        )
        .child(render_price(&shown));
    let hover_state = state.clone();
    let open_key = key.clone();
    let transform = (shown.appear < 1.0 || lift > 0.0).then(|| {
        ElementTransform::translate(px(0.), px(-LIFT_PX * lift))
            .then_scale(APPEAR_SCALE_FROM + (1.0 - APPEAR_SCALE_FROM) * shown.appear)
    });
    div()
        .id(SharedString::from(format!("shop-card-{key}")))
        .map(crate::components::focus::keyboard_button)
        .w(px(WIDTH))
        .flex_none()
        .flex()
        .flex_col()
        .border_1()
        .border_color(mix(line(), line_strong(), lift))
        .rounded(px(4.))
        .overflow_hidden()
        .bg(hex(theme::BACKGROUND))
        .map(|d| apply::surface(d, slot::SHOP_ITEM, 4.))
        .cursor_pointer()
        .when(shown.appear < 1.0, |d| d.opacity(shown.appear))
        .when_some(transform, |d, t| d.transform(t))
        .on_hover(move |hovered, _, cx| {
            hover_state.update(cx, |h, cx| {
                h.lift.set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                cx.notify();
            });
        })
        .on_click(cx.listener(move |page, _, _, cx| page.open_modal(open_key.clone(), cx)))
        .child(art)
        .child(meta)
        .into_any_element()
}
