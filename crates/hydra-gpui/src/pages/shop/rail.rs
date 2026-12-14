use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::icon::{Slot, collection_glyph, glyph_name};
use super::{CHROME, INK, ShopPage, line, line_strong, ts, ts_with};
use crate::components::dropdown::{self, Align, Item};
use crate::components::filter_trigger::{HOVER_MS, Lead, filter_trigger_bordered};
use crate::components::title_tip::title;
use crate::custom_theme::{apply, slot};
use crate::theme::{self, hex, white};

const CHIP_GAP: f32 = 8.0;
const MORE_WIDTH: f32 = 120.0;
const MORE_VALUE_CHROME: f32 = 32.0;
const MORE_LABEL_MAX: f32 = 220.0;
const CHIP_CHROME: f32 = 50.0;
const COMPACT_CHIP: f32 = 36.0;

const MENU_IDS: [&str; 64] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32",
    "33", "34", "35", "36", "37", "38", "39", "40", "41", "42", "43", "44", "45", "46", "47", "48",
    "49", "50", "51", "52", "53", "54", "55", "56", "57", "58", "59", "60", "61", "62", "63",
];

fn text_width(text: &str, window: &mut Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(theme::HINT_SIZE),
        &[run],
    );
    f32::from(shaped.width)
}

struct Chip {
    slug: Option<String>,
    title: SharedString,
    glyph: &'static str,
    slot: Option<Slot>,
}

impl ShopPage {
    fn chips(&self) -> Vec<Chip> {
        let mut chips = vec![Chip {
            slug: None,
            title: ts("all_collections"),
            glyph: "octicons/apps",
            slot: None,
        }];
        chips.extend(self.order.iter().map(|&i| {
            let collection = &self.collections[i];
            Chip {
                slug: Some(collection.slug.clone()),
                title: collection.title.clone().into(),
                glyph: glyph_name(collection.icon_name.as_deref()),
                slot: self.icons.get(&collection.slug).cloned(),
            }
        }));
        chips
    }

    fn visible_chips(
        &mut self,
        chips: &[Chip],
        compact: bool,
        width: f32,
        window: &mut Window,
    ) -> usize {
        let count = chips.len() - 1;
        if width <= 0.0 {
            return count;
        }
        let widths: Vec<f32> = chips
            .iter()
            .enumerate()
            .map(|(i, chip)| {
                if i > 0 && compact {
                    return COMPACT_CHIP;
                }
                *self
                    .chip_widths
                    .entry(chip.title.to_string())
                    .or_insert_with(|| text_width(&chip.title, window) + CHIP_CHROME)
            })
            .collect();
        let total: f32 = widths.iter().map(|w| w + CHIP_GAP).sum();
        if total <= width {
            return count;
        }
        let fit = |reserved: f32| {
            let mut used = widths[0] + CHIP_GAP + reserved;
            let mut visible = 0;
            for chip in &widths[1..] {
                if used + chip + CHIP_GAP > width {
                    break;
                }
                used += chip + CHIP_GAP;
                visible += 1;
            }
            visible
        };
        let visible = fit(MORE_WIDTH);
        let selected = self
            .selected
            .as_ref()
            .and_then(|slug| chips.iter().position(|c| c.slug.as_ref() == Some(slug)));
        match selected {
            Some(index) if index > visible => {
                let label = text_width(&chips[index].title, window).min(MORE_LABEL_MAX);
                fit(MORE_WIDTH + MORE_VALUE_CHROME + label)
            }
            _ => visible,
        }
    }

    fn render_chip(
        &self,
        chip: &Chip,
        selected: bool,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let motion = gpui::millis(HOVER_MS).with_easing(theme::ease);
        let color = if selected {
            hex(CHROME)
        } else {
            hex(theme::BODY)
        };
        let slug = chip.slug.clone();
        let id: SharedString = format!("shop-chip-{}", slug.as_deref().unwrap_or("all")).into();
        let el = div()
            .id(id)
            .map(crate::components::focus::keyboard_button)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .border_1()
            .rounded(px(8.))
            .text_size(px(theme::HINT_SIZE))
            .whitespace_nowrap()
            .cursor_pointer()
            .when(compact, |d| d.w(px(COMPACT_CHIP)).justify_center())
            .when(!compact, |d| d.pl(px(8.)).pr(px(12.)))
            .map(|d| {
                if selected {
                    d.border_color(hex(INK))
                        .bg(hex(INK))
                        .text_color(color)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    d.border_color(line())
                        .bg(white(0.04))
                        .text_color(color)
                        .hover(|s| s.border_color(line_strong()).text_color(hex(INK)))
                }
            })
            .map(|d| {
                apply::base(
                    d,
                    if selected {
                        slot::SHOP_CHIP_ACTIVE
                    } else {
                        slot::SHOP_CHIP
                    },
                )
            })
            .transitions(move |t| {
                t.bg(motion.clone())
                    .border_color(motion.clone())
                    .text_color(motion.clone())
            })
            .on_click(cx.listener(move |page, _, _, cx| {
                let next = match (&slug, &page.selected) {
                    (Some(slug), Some(current)) if slug == current => None,
                    (slug, _) => slug.clone(),
                };
                page.select(next, cx);
            }))
            .child(collection_glyph(
                chip.slot.as_ref(),
                chip.glyph,
                20.0,
                16.0,
                4.0,
                color,
            ))
            .when(!compact, |d| d.child(chip.title.clone()));
        if compact {
            title(el, chip.title.clone()).into_any_element()
        } else {
            el.into_any_element()
        }
    }

    pub(super) fn render_rail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let compact = self.compact();
        let width = self.content_width();
        let chips = self.chips();
        let visible = self.visible_chips(&chips, compact, width, window);
        self.rail_visible = visible;
        let hidden = &chips[1 + visible..];
        let selected_hidden = hidden
            .iter()
            .find(|c| c.slug.is_some() && c.slug == self.selected);
        let more = (!hidden.is_empty()).then(|| {
            let value = selected_hidden.map(|chip| {
                let lead = match &chip.slot {
                    Some(Slot::Ready(image)) => Lead::Image(image.clone()),
                    _ => Lead::Icon(chip.glyph),
                };
                (lead, chip.title.clone())
            });
            let anchor = self.more_anchor.clone();
            filter_trigger_bordered(
                "shop-rail-more",
                ts_with(
                    "more_collections",
                    &[("count", (hidden.len() as i64).into())],
                ),
                value,
                anchor,
                selected_hidden.map(|_| hex(INK)),
                window,
                cx,
            )
            .on_click(cx.listener(|page, _, _, cx| page.open_more(cx)))
            .flex_none()
        });
        div()
            .relative()
            .mb(px(super::RAIL_MARGIN))
            .map(|d| apply::base(d, slot::SHOP_RAIL))
            .child(
                div()
                    .flex()
                    .gap(px(CHIP_GAP))
                    .min_w_0()
                    .children(chips[..1 + visible].iter().enumerate().map(|(i, chip)| {
                        let selected = match &chip.slug {
                            None => self.selected.is_none(),
                            Some(slug) => self.selected.as_ref() == Some(slug),
                        };
                        self.render_chip(chip, selected, i > 0 && compact, cx)
                    }))
                    .children(more),
            )
            .into_any_element()
    }

    pub(super) fn open_more(&mut self, cx: &mut Context<Self>) {
        let Some(anchor) = self.more_anchor.get() else {
            return;
        };
        if self.dirty {
            self.rebuild();
        }
        let chips = self.chips();
        let start = (1 + self.rail_visible).min(chips.len());
        let hidden: Vec<(&str, &Chip)> = chips[start..]
            .iter()
            .filter_map(|chip| Some((chip.slug.as_deref()?, chip)))
            .take(MENU_IDS.len())
            .collect();
        let slugs: Vec<String> = hidden.iter().map(|(slug, _)| slug.to_string()).collect();
        let items: Vec<Item> = hidden
            .iter()
            .enumerate()
            .map(|(i, (slug, chip))| {
                let image = match &chip.slot {
                    Some(Slot::Ready(image)) => Some(image.clone()),
                    _ => None,
                };
                Item::new(MENU_IDS[i], chip.title.clone(), chip.glyph)
                    .checked(self.selected.as_deref() == Some(*slug))
                    .image(image)
            })
            .collect();
        let weak = cx.entity().downgrade();
        dropdown::show_filter_aligned(
            items,
            anchor,
            Align::End,
            move |id, _, cx| {
                let Some(slug) = id.parse::<usize>().ok().and_then(|i| slugs.get(i)).cloned()
                else {
                    return;
                };
                let _ = weak.update(cx, |page, cx| page.select(Some(slug), cx));
            },
            cx,
        );
    }
}
