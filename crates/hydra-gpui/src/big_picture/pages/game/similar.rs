//! "More like this": the shell's focus carousel of vertical store game
//! cards, as the game page uses them (the right fade, 260px slides and 32px
//! of bottom padding). Every game gets the store card (TODO(core): the
//! library card for games in the library).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::focus_carousel::{
    CardVariant, CarouselItem, CarouselItems, FocusCarousel, FocusCarouselState,
};
use crate::big_picture::nav::{self, Handler, layout as nav_ids};
use crate::big_picture::theme;
use crate::game::data::Similar;

pub const REGION_ID: &str = "game-similar-games";
/// A slide's card width (the slide adds the focus ring on both sides).
const CARD_W: f32 = 260.;

pub fn item_id(source_shop: &str, source_id: &str, shop: &str, id: &str) -> String {
    format!("game-similar-{source_shop}-{source_id}-{shop}-{id}")
}

pub type SimilarState = FocusCarouselState;

fn access(root: &mut BigPicture) -> &mut FocusCarouselState {
    &mut root.pages.game.similar_state
}

pub struct SimilarProps<'a> {
    pub games: &'a [Similar],
    pub source_shop: &'a str,
    pub source_id: &'a str,
    pub width: f32,
    /// Where up leads.
    pub up: FocusOverrideTarget,
    /// Where down leads: the comments' entry, else a block.
    pub down: FocusOverrideTarget,
}

/// The ready state: the carousel.
pub fn render(state: &mut SimilarState, props: SimilarProps, window: &mut Window) -> AnyElement {
    let count = props.games.len();
    let items = props
        .games
        .iter()
        .enumerate()
        .map(|(index, game)| {
            // the cards' navigation: up and down leave the row, the first
            // card's left goes to the sidebar, the last card's right is
            // blocked
            let mut overrides = FocusOverrides::new()
                .with(FocusDirection::Up, props.up.clone())
                .with(FocusDirection::Down, props.down.clone());
            if index == 0 {
                overrides = overrides.with(
                    FocusDirection::Left,
                    nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME),
                );
            }
            if index + 1 == count {
                overrides = overrides.with(FocusDirection::Right, FocusOverrideTarget::Block);
            }
            let path =
                hydra_bp_data::helpers::game::game_details_path(&game.shop, &game.object_id, None);
            CarouselItem {
                item_id: item_id(
                    props.source_shop,
                    props.source_id,
                    &game.shop,
                    &game.object_id,
                ),
                title: game.title.clone().into(),
                image_url: game.covers.first().cloned(),
                download_source_count: game.download_sources,
                overrides,
                on_activate: Handler::new(move |_, cx| {
                    if let Some(root) = crate::big_picture::root() {
                        let path = path.clone();
                        root.update(cx, |root, cx| root.navigate(&path, false, cx));
                    }
                }),
                on_context_menu: None,
            }
        })
        .collect();
    let carousel = FocusCarousel {
        title: Some(crate::app::tr("game_details.similar_games")),
        region_id: REGION_ID.to_string(),
        variant: CardVariant::Vertical,
        card_width: CARD_W,
        width: props.width,
        show_right_fade: true,
        items: CarouselItems::Few(items),
        access,
    }
    .render(state, window);
    // 32px under the carousel
    div().pb(px(32.)).child(carousel).into_any_element()
}
/// The loading skeleton: the carousel's title with two 44px skeleton
/// buttons, then a card skeleton per slot: the 268:400 cover, 40px, the
/// 72% / 48% lines (17px, 8px apart, 16px under), clipped to the column.
pub fn skeleton(width: f32, window: &mut gpui::Window) -> AnyElement {
    use crate::big_picture::components::skeleton::skeleton as bone;
    // the similar games' limit
    const SLOTS: usize = 9;
    let card_w = 260.;
    let card = |window: &mut gpui::Window| {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(5.)))
            .w(px(card_w))
            .child(
                bone(2800., window)
                    .w_full()
                    .h(px(card_w * 400. / 268.))
                    .rounded(px(theme::SPACING_UNIT)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACING_UNIT))
                    .pb(px(theme::spacing(2.)))
                    .child(
                        bone(2800., window)
                            .w(px(card_w * 0.72))
                            .h(px(17.))
                            .rounded(px(theme::SPACING_UNIT)),
                    )
                    .child(
                        bone(2800., window)
                            .w(px(card_w * 0.48))
                            .h(px(17.))
                            .rounded(px(theme::SPACING_UNIT)),
                    ),
            )
    };
    let cards: Vec<_> = (0..SLOTS).map(|_| card(window)).collect();
    let button = |window: &mut gpui::Window| {
        bone(2800., window)
            .size(px(44.))
            .rounded(px(theme::SPACING_UNIT))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(3.)))
        .pb(px(32.))
        .min_h(px(553.))
        .w(px(width))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(24.))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(26.4))
                        .text_color(theme::text())
                        .child(crate::app::tr("game_details.similar_games")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(theme::spacing(3.)))
                        .child(button(window))
                        .child(button(window)),
                ),
        )
        .child(div().flex().gap(px(theme::spacing(3.))).children(cards))
        .into_any_element()
}

/// The empty state: the title and the message, 450px tall.
pub fn empty() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .pb(px(32.))
        .min_h(px(450.))
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::BOLD)
                .line_height(px(26.4))
                .text_color(theme::text())
                .child(crate::app::tr("game_details.similar_games")),
        )
        .child(
            div()
                .text_color(theme::text_secondary())
                .child(crate::app::tr("game_details.no_similar_games")),
        )
        .into_any_element()
}
