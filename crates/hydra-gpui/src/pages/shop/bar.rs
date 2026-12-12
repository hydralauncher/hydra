use gpui::{
    AnyElement, Context, Focusable, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    prelude::*, px, svg,
};
use gpui_elements::editable_text::text_input;

use super::data::{Sort, Tab};
use super::{CHROME, INK, SUBTLE, ShopPage, line, line_strong, overlay, ts};
use crate::app;
use crate::assets::icon;
use crate::components::dropdown::{self, Item};
use crate::components::filter_trigger::{HOVER_MS, Lead, filter_trigger};
use crate::components::gamification::{coin_icon, number};
use crate::components::scroll_area::GUTTER;
use crate::components::title_tip::title;
use crate::custom_theme::{apply, slot};
use crate::theme::{self, hex, white};

pub const COMPACT_WIDTH: f32 = 900.0;
const WIDE_WIDTH: f32 = 1300.0;

impl ShopPage {
    pub(super) fn compact(&self) -> bool {
        let width = self.content_width();
        width > 0.0 && width < COMPACT_WIDTH
    }

    fn render_tabs(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let motion = gpui::millis(HOVER_MS).with_easing(theme::ease);
        div()
            .flex()
            .flex_none()
            .p(px(3.))
            .border_1()
            .border_color(line())
            .rounded(px(8.))
            .bg(hex(CHROME))
            .map(|d| apply::base(d, slot::SHOP_TABS))
            .children(Tab::ALL.into_iter().map(|tab| {
                let active = self.tab == tab;
                let label = ts(&format!("tab_{}", tab.key()));
                let group: SharedString = format!("shop-tab-{}", tab.key()).into();
                let color = if active { hex(INK) } else { hex(SUBTLE) };
                let motion = motion.clone();
                let el = div()
                    .id(group.clone())
                    .map(crate::components::focus::keyboard_button)
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .when(compact, |d| d.w(px(36.)))
                    .when(!compact, |d| d.px(px(14.)))
                    .rounded(px(6.))
                    .bg(if active { overlay() } else { white(0.0) })
                    .text_color(color)
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .map(|d| {
                        apply::base(
                            d,
                            if active {
                                slot::SHOP_TAB_ACTIVE
                            } else {
                                slot::SHOP_TAB
                            },
                        )
                    })
                    .cursor_pointer()
                    .transitions(move |t| t.bg(motion.clone()).text_color(motion.clone()))
                    .when(!active, |d| d.hover(|s| s.text_color(hex(INK))))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if page.tab != tab {
                            page.tab = tab;
                            page.dirty = true;
                            cx.notify();
                        }
                    }))
                    .child({
                        let glyph = svg()
                            .path(icon(tab.glyph()))
                            .size(px(14.))
                            .flex_none()
                            .text_color(color);
                        if active {
                            glyph
                        } else {
                            glyph.group_hover(group, |s| s.text_color(hex(INK)))
                        }
                    })
                    .when(!compact, |d| d.child(label.clone()));
                title(el, label)
            }))
            .into_any_element()
    }

    fn render_sort(
        &self,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sort = self.sort;
        let placeholder = if compact { "".into() } else { ts("sort_label") };
        let anchor = self.sort_anchor.clone();
        let opener = anchor.clone();
        filter_trigger(
            "shop-sort",
            placeholder,
            Some((
                Lead::Icon(sort.glyph()),
                ts(&format!("sort_{}", sort.key())),
            )),
            anchor,
            window,
            cx,
        )
        .on_click(cx.listener(move |page, _, _, cx| {
            if let Some(anchor) = opener.get() {
                page.open_sort(anchor, cx);
            }
        }))
        .into_any_element()
    }

    fn render_search(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let search = self.search.clone();
        let focus = search.read(cx).focus_handle(cx);
        let has_text = !search.read(cx).as_str().is_empty();
        div()
            .id("shop-search")
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_grow(1.)
            .flex_shrink(1.)
            .flex_basis(px(160.))
            .min_w_0()
            .max_w(px(if width >= WIDE_WIDTH { 420.0 } else { 260.0 }))
            .ml_auto()
            .h(px(36.))
            .px(px(12.))
            .border_1()
            .border_color(line())
            .rounded(px(8.))
            .bg(hex(CHROME))
            .text_color(hex(SUBTLE))
            .map(|d| apply::base(d, slot::SHOP_SEARCH))
            .transitions(|t| t.border_color(gpui::millis(HOVER_MS).with_easing(theme::ease)))
            .focus(|s| s.border_color(line_strong()))
            .cursor_text()
            .on_click({
                let focus = focus.clone();
                move |_, window, cx| focus.focus(window, cx)
            })
            .track_focus(&focus.tab_stop(true))
            .child(
                svg()
                    .path(icon("octicons/search"))
                    .size(px(14.))
                    .flex_none()
                    .text_color(hex(SUBTLE)),
            )
            .child(
                text_input("shop-search-input")
                    .state(search.downgrade())
                    .placeholder(ts("search_placeholder"))
                    .placeholder_color(hex(0x757575))
                    .caret_color(theme::hsla(hex(INK)))
                    .caret_w(px(1.))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(hex(INK))
                    .map(|input| crate::components::input_viewport::input_viewport(input, &search)),
            )
            .when(has_text, |d| {
                d.child(
                    div()
                        .id("shop-search-clear")
                        .map(crate::components::focus::keyboard_button)
                        .map(crate::components::focus::keep_focus)
                        .cursor_pointer()
                        .group("shop-search-clear")
                        .flex_none()
                        .child(
                            svg()
                                .path(icon("x-small"))
                                .size(px(12.))
                                .text_color(hex(SUBTLE))
                                .group_hover("shop-search-clear", |s| s.text_color(hex(INK))),
                        )
                        .on_click(cx.listener(|page, _, window, cx| {
                            page.search.update(cx, |s, cx| s.emplace("", cx));
                            window.focus(&page.search.read(cx).focus_handle(cx), cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn render_balance(&self, coins: i64) -> AnyElement {
        let label = app::tr_count(
            "shop.coins_balance",
            coins as f64,
            &[("amount", number(coins).into())],
        );
        title(
            div()
                .id("shop-balance")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .h(px(36.))
                .px(px(14.))
                .border_1()
                .border_color(line())
                .rounded(px(8.))
                .bg(white(0.04))
                .text_size(px(theme::HINT_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(INK))
                .map(|d| apply::base(d, slot::SHOP_BALANCE))
                .child(coin_icon(16.))
                .child(number(coins)),
            label,
        )
        .into_any_element()
    }

    pub(super) fn render_bar(
        &mut self,
        coins: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let compact = self.compact();
        let width = self.content_width();
        let measured = self.bar_height.clone();
        div()
            .absolute()
            .top_0()
            .left_0()
            .right(px(GUTTER))
            .px(px(super::PAD))
            .pt(px(24.))
            .pb(px(12.))
            .bg(hex(theme::BACKGROUND))
            .map(|d| apply::base(d, slot::SHOP_BAR))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                canvas(
                    move |b, window, _| {
                        let height = f32::from(b.size.height);
                        if (measured.replace(height) - height).abs() > super::HEIGHT_EPSILON {
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(self.render_tabs(compact, cx))
            .child(self.render_sort(compact, window, cx))
            .child(self.render_search(width, cx))
            .child(self.render_balance(coins))
            .into_any_element()
    }

    fn open_sort(&mut self, anchor: gpui::Bounds<gpui::Pixels>, cx: &mut Context<Self>) {
        let current = self.sort;
        let items: Vec<Item> = Sort::ALL
            .into_iter()
            .map(|sort| {
                Item::new(
                    sort.key(),
                    ts(&format!("sort_{}", sort.key())),
                    sort.glyph(),
                )
                .checked(sort == current)
            })
            .collect();
        let weak = cx.entity().downgrade();
        dropdown::show_filter(
            items,
            anchor,
            move |id, _, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(sort) = Sort::parse(id) {
                        page.sort = sort;
                        page.dirty = true;
                        cx.notify();
                    }
                });
            },
            cx,
        );
    }
}
