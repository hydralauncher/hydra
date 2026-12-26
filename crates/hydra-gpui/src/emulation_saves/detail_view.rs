//! The emulator detail's Memory Card Backups tab: the memory cards section
//! and the cloud saves section.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    img, millis, prelude::*, px, svg,
};
use hydra_emulators::emulation_saves::CloudSave;
use hydra_emulators::memcard::records::SaveRecord;

use super::{Origin, format_bytes, format_date, record_key, t, tw, with};
use crate::assets::icon;
use crate::components::dropdown::{self, Align, Item};
use crate::components::text_field::{FieldTheme, text_field};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, ease, hex, white};

const PAGE_SIZE: usize = 12;

thread_local! {
    /// The sections' widths last frame (the auto-fill / auto-fit grids).
    static MEMCARD_WIDTH: Rc<Cell<f32>> = Rc::new(Cell::new(820.0));
    static CLOUD_WIDTH: Rc<Cell<f32>> = Rc::new(Cell::new(820.0));
    /// The menu triggers' bounds, for the dropdowns.
    static TRIGGERS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    static COVERS: RefCell<HashMap<String, Cover>> = RefCell::new(HashMap::new());
}

const KEEP_COVERS: usize = 128;
const COVER_IDLE: Duration = Duration::from_secs(60);

struct Cover {
    drawn: Instant,
    image: Option<std::sync::Arc<gpui::RenderImage>>,
}

fn drop_idle_covers(covers: &mut HashMap<String, Cover>) {
    let Some(excess) = covers.len().checked_sub(KEEP_COVERS).filter(|n| *n > 0) else {
        return;
    };
    let mut idle: Vec<(Instant, String)> = covers
        .iter()
        .filter(|(_, cover)| cover.image.is_some() && cover.drawn.elapsed() > COVER_IDLE)
        .map(|(url, cover)| (cover.drawn, url.clone()))
        .collect();
    idle.sort_unstable();
    for (_, url) in idle.into_iter().take(excess) {
        covers.remove(&url);
    }
}

fn glyph(name: &str, size: f32, color: gpui::Rgba) -> gpui::Svg {
    svg()
        .path(icon(name))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

fn measure(cell: &'static std::thread::LocalKey<Rc<Cell<f32>>>) -> impl IntoElement {
    let cell = cell.with(Rc::clone);
    canvas(
        move |b, _, _| cell.set(f32::from(b.size.width)),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn trigger_bounds(id: String) -> impl IntoElement {
    canvas(
        move |b, _, _| {
            TRIGGERS.with(|t| t.borrow_mut().insert(id, b));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn open_menu(
    id: &str,
    items: Vec<Item>,
    on_choose: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    if let Some(anchor) = TRIGGERS.with(|t| t.borrow().get(id).copied()) {
        dropdown::show(items, anchor, Align::End, on_choose, cx);
    }
}

/// The kebab (the horizontal one turned 90deg), subtle then muted on hover.
fn kebab(id: String, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    kebab_turned(id, true, on_click)
}

/// The local saves section's kebab is the plain horizontal one.
fn kebab_turned(
    id: String,
    turned: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let group = SharedString::from(format!("{id}-group"));
    div()
        .id(SharedString::from(id.clone()))
        .group(group.clone())
        .relative()
        .flex_none()
        .p(px(4.))
        .rounded(px(4.))
        .cursor_pointer()
        .child(trigger_bounds(id))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx)
        })
        .child(
            glyph("kebab-horizontal", 16., hex(theme::SUBTLE))
                .when(turned, |g| {
                    g.with_transformation(gpui::Transformation::rotate(gpui::radians(
                        std::f32::consts::FRAC_PI_2,
                    )))
                })
                .group_hover(group, |s| s.text_color(hex(theme::MUTED))),
        )
        .into_any_element()
}

/// emulator-detail__section-header: the title (and description), the actions.
fn section_header(
    title: impl IntoElement,
    description: Option<String>,
    actions: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .letter_spacing(px(-0.42))
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .children(description.map(|d| {
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::SUBTLE))
                        .child(d)
                })),
        )
        .when(!actions.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .flex_none()
                    .children(actions),
            )
        })
        .into_any_element()
}

fn empty(text: String) -> AnyElement {
    div()
        .text_size(px(theme::HINT_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(text)
        .into_any_element()
}

/// The grid's columns and their width: `auto-fill, minmax(min, 1fr)`.
fn auto_fill(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let columns = (((width + gap) / (min + gap)).floor() as usize).max(1);
    (
        columns,
        (width - (columns as f32 - 1.0) * gap) / columns as f32,
    )
}

fn grid(
    cells: Vec<AnyElement>,
    columns: usize,
    cell: f32,
    column_gap: f32,
    row_gap: f32,
) -> AnyElement {
    let mut rows = Vec::new();
    let mut iter = cells.into_iter().peekable();
    while iter.peek().is_some() {
        let row: Vec<AnyElement> = iter
            .by_ref()
            .take(columns)
            .map(|c| div().w(px(cell)).flex_none().child(c).into_any_element())
            .collect();
        rows.push(
            div()
                .flex()
                .gap(px(column_gap))
                .children(row)
                .into_any_element(),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(row_gap))
        .children(rows)
        .into_any_element()
}

/// The save count: PS1 saves span 8 KB blocks, PS2 saves hold files.
fn count_label(ps1: bool, count: u32) -> String {
    let key = match (ps1, count == 1) {
        (true, true) => "memcard_blocks_count_one",
        (true, false) => "memcard_blocks_count_other",
        (false, true) => "memcard_files_count_one",
        (false, false) => "memcard_files_count_other",
    };
    tw(key, &[("count", (count as i64).into())])
}

/// A save's 48px cover (object-fit: cover), kept by URL.
fn cover_image(url: String, cx: &mut App) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let cached = COVERS.with(|c| {
        c.borrow_mut().get_mut(&url).map(|cover| {
            cover.drawn = Instant::now();
            cover.image.clone()
        })
    });
    if let Some(image) = cached {
        return image;
    }
    COVERS.with(|c| {
        let mut covers = c.borrow_mut();
        drop_idle_covers(&mut covers);
        covers.insert(
            url.clone(),
            Cover {
                drawn: Instant::now(),
                image: None,
            },
        );
    });
    let key = url.clone();
    crate::images::load_square(url, 48, cx, move |image, cx| {
        COVERS.with(|c| {
            if let Some(cover) = c.borrow_mut().get_mut(&key) {
                cover.image = Some(image);
            }
        });
        cx.refresh_windows();
    });
    None
}

fn save_card(system: &str, record: &SaveRecord, subscribed: bool, cx: &mut App) -> AnyElement {
    let ps1 = system == "ps1";
    let key = record_key(record);
    let (exporting, backing_up) = with(|s| {
        (
            s.detail.exporting_key.as_deref() == Some(key.as_str()),
            s.detail.backing_up_key.as_deref() == Some(key.as_str()),
        )
    });
    let title = record.display_title().to_string();
    let cover = record
        .library_image_url
        .clone()
        .or_else(|| record.icon_url.clone());
    let region = record
        .sku
        .as_deref()
        .and_then(hydra_emulators::discs::sku_region);
    let cover_el = match cover.and_then(|url| cover_image(url, cx)) {
        Some(image) => img(image).size_full().rounded(px(6.)).into_any_element(),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph("question-16", 20., hex(theme::SUBTLE)))
            .into_any_element(),
    };
    let menu_id = format!("memcard-menu-{key}");
    let menu_record = record.clone();
    let platform = system.to_string();
    let menu_key = menu_id.clone();
    div()
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .p(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .size(px(48.))
                .flex_none()
                .rounded(px(6.))
                .overflow_hidden()
                .bg(hex(0x050505))
                .child(cover_el),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .children(region.map(|r| {
                            img(super::flag_path(r))
                                .w(px(18.))
                                .h(px(10.125))
                                .rounded(px(4.))
                                .flex_none()
                        }))
                        .child(
                            record
                                .sku
                                .clone()
                                .unwrap_or_else(|| record.folder_name.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(format!(
                            "{} · {}",
                            format_bytes(record.size_bytes),
                            count_label(ps1, record.file_count)
                        )),
                ),
        )
        .child(kebab(menu_id, move |_, cx| {
            let mut items = vec![
                Item::new(
                    "export",
                    t(if exporting {
                        "memcard_exporting"
                    } else if ps1 {
                        "memcard_export_mcs"
                    } else {
                        "memcard_export"
                    }),
                    "download-16",
                )
                .disabled(exporting),
            ];
            if subscribed {
                items.push(
                    Item::new(
                        "backup",
                        t(if backing_up {
                            "cloud_backing_up"
                        } else {
                            "cloud_backup"
                        }),
                        "upload",
                    )
                    .disabled(backing_up),
                );
            }
            let record = menu_record.clone();
            let platform = platform.clone();
            open_menu(
                &menu_key,
                items,
                move |id, _, cx| match id {
                    "export" => super::export(&record, cx),
                    "backup" => super::upload(Origin::Detail, platform.clone(), &record, cx),
                    _ => {}
                },
                cx,
            );
        }))
        .into_any_element()
}

fn page_button(
    id: String,
    glyph_name: &'static str,
    enabled: bool,
    card: String,
    to: usize,
) -> AnyElement {
    let group = SharedString::from(format!("{id}-group"));
    div()
        .id(SharedString::from(id))
        .group(group.clone())
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .when(!enabled, |d| d.opacity(0.4))
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.border_color(white(0.2)))
                .on_click(move |_, _, cx| {
                    with(|s| s.detail.pages.insert(card.clone(), to));
                    cx.refresh_windows();
                })
        })
        .child(glyph(glyph_name, 16., hex(theme::BODY)).when(enabled, |s| {
            s.group_hover(group, |s| s.text_color(hex(theme::MUTED)))
        }))
        .into_any_element()
}

/// The memory cards section.
fn memory_cards_section(
    system: &str,
    search: Option<gpui::Entity<gpui_elements::editable_text::EditableTextState>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let ps1 = system == "ps1";
    let subscribed = super::subscribed(cx);
    let (records, query, collapsed, pages) = with(|s| {
        (
            s.detail.records.clone(),
            s.detail.query.trim().to_lowercase(),
            s.detail.collapsed.clone(),
            s.detail.pages.clone(),
        )
    });
    let searching = !query.is_empty();
    let actions = vec![
        button("memcard-pick", ButtonTheme::Outline)
            .glyph("file-directory-14", 14.)
            .label(t(if ps1 {
                "pick_memory_card_file_ps1"
            } else {
                "pick_memory_card_file"
            }))
            .on_click(|_, _, cx| super::pick_cards(cx))
            .into_any_element(),
        button("memcard-detect", ButtonTheme::Outline)
            .glyph("sync-13", 13.)
            .label(t(if records.is_empty() {
                "detect_memory_cards"
            } else {
                "redetect_memory_cards"
            }))
            .on_click(|_, _, cx| super::open_scan(None, cx))
            .into_any_element(),
    ];
    let mut section = div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(measure(&MEMCARD_WIDTH))
        .child(section_header(
            t("memory_cards_section_title"),
            None,
            actions,
        ));
    if records.is_empty() {
        return section
            .child(empty(t(if ps1 {
                "no_memory_cards_ps1"
            } else {
                "no_memory_cards"
            })))
            .into_any_element();
    }
    if let Some(search) = search {
        section = section.child(text_field(
            "memcard-search",
            &search,
            t("memcard_search_placeholder"),
            FieldTheme::Dark,
        ));
    }
    let filtered: Vec<&SaveRecord> = records
        .iter()
        .filter(|r| {
            !searching
                || r.display_title().to_lowercase().contains(&query)
                || r.sku
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&query)
                || r.folder_name.to_lowercase().contains(&query)
                || r.card_label.to_lowercase().contains(&query)
        })
        .collect();
    if filtered.is_empty() {
        return section
            .child(empty(t("memcard_no_results")))
            .into_any_element();
    }
    // grouped by card path; fewest saves first, then the path
    let mut by_card: BTreeMap<String, (String, Vec<&SaveRecord>)> = BTreeMap::new();
    for r in &filtered {
        by_card
            .entry(r.card_file_path.clone())
            .or_insert_with(|| (r.card_label.clone(), Vec::new()))
            .1
            .push(r);
    }
    let mut groups: Vec<(String, String, Vec<&SaveRecord>)> = by_card
        .into_iter()
        .map(|(path, (label, records))| (path, label, records))
        .collect();
    groups.sort_by(|a, b| a.2.len().cmp(&b.2.len()).then_with(|| a.0.cmp(&b.0)));

    let width = MEMCARD_WIDTH.with(|w| w.get());
    let (columns, cell) = auto_fill(width, 300., 8.);
    let mut cards_column = div().flex().flex_col().gap(px(20.));
    for (card_path, card_label, records) in groups {
        let expanded = searching || !collapsed.contains(&card_path);
        let page_count = records.len().div_ceil(PAGE_SIZE).max(1);
        let page = pages
            .get(&card_path)
            .copied()
            .unwrap_or(0)
            .min(page_count - 1);
        let (backing_up, total, done, label, percent) =
            super::card_backup_progress(system, &card_path, records.len());
        let toggle_path = card_path.clone();
        // __memcard-chevron: transform 0.15s ease
        let chevron_turn =
            std::f32::consts::FRAC_PI_2 * super::chevron_progress(&card_path, expanded, window);
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .id(SharedString::from(format!("memcard-collapse-{card_path}")))
                    .flex_1()
                    .min_w_0()
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        with(|s| {
                            if !s.detail.collapsed.remove(&toggle_path) {
                                s.detail.collapsed.insert(toggle_path.clone());
                            }
                            s.detail
                                .toggled
                                .insert(toggle_path.clone(), std::time::Instant::now());
                        });
                        cx.refresh_windows();
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("memcard-chevron-{card_path}")))
                            .flex_none()
                            .child(
                                glyph("chevron-right-16", 16., hex(theme::SUBTLE))
                                    .with_transformation(gpui::Transformation::rotate(
                                        gpui::radians(chevron_turn),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .letter_spacing(px(0.4))
                            .text_color(hex(theme::BODY))
                            .child(card_label.to_uppercase()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::SUBTLE))
                            .child(tw(
                                if records.len() == 1 {
                                    "memcard_group_count_one"
                                } else {
                                    "memcard_group_count_other"
                                },
                                &[("count", (records.len() as i64).into())],
                            )),
                    ),
            )
            .when(subscribed, |d| {
                let (platform, card, count) =
                    (system.to_string(), card_path.clone(), records.len());
                d.child(
                    button(
                        SharedString::from(format!("memcard-backup-all-{card_path}")),
                        ButtonTheme::Outline,
                    )
                    .small(true)
                    .glyph("upload", 13.)
                    .label(if backing_up {
                        format!(
                            "{} {}",
                            t("cloud_backing_up"),
                            tw(
                                "setup_scan_count",
                                &[
                                    ("processed", (done as i64).into()),
                                    ("total", (total as i64).into())
                                ]
                            )
                        )
                    } else {
                        t("cloud_backup_all")
                    })
                    .disabled(backing_up)
                    .on_click(move |_, _, cx| {
                        super::backup_card(platform.clone(), card.clone(), count, None, cx)
                    }),
                )
            })
            .child({
                let group = SharedString::from(format!("memcard-forget-{card_path}"));
                let (card, label) = (card_path.clone(), card_label.clone());
                div()
                    .id(group.clone())
                    .group(group.clone())
                    .flex_none()
                    .p(px(4.))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        super::confirm_forget_card(card.clone(), label.clone(), cx)
                    })
                    .child(
                        glyph("trash-16", 16., hex(theme::SUBTLE))
                            .group_hover(group, |s| s.text_color(hex(theme::ERROR))),
                    )
            });
        let mut group = div().flex().flex_col().gap(px(8.)).child(header);
        if backing_up {
            group = group.child(
                div()
                    .mt(px(2.))
                    .mb(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded(px(999.))
                            .bg(white(0.08))
                            .overflow_hidden()
                            .child(
                                div()
                                    .id(SharedString::from(format!("memcard-progress-{card_path}")))
                                    .h_full()
                                    .rounded(px(999.))
                                    .bg(hex(theme::MUTED))
                                    .w(gpui::relative(percent / 100.0))
                                    .transitions(|t| t.w(millis(200).with_easing(ease))),
                            ),
                    )
                    .children(label.map(|l| {
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(theme::TINY_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(l)
                    })),
            );
        }
        if expanded {
            let cells = records
                .iter()
                .skip(page * PAGE_SIZE)
                .take(PAGE_SIZE)
                .map(|r| save_card(system, r, subscribed, cx))
                .collect();
            group = group.child(grid(cells, columns, cell, 8., 8.));
            if page_count > 1 {
                group = group.child(
                    div()
                        .pt(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(16.))
                        .child(page_button(
                            format!("memcard-prev-{card_path}"),
                            "chevron-left-16",
                            page > 0,
                            card_path.clone(),
                            page.saturating_sub(1),
                        ))
                        .child(
                            div()
                                .min_w(px(64.))
                                .text_center()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(tw(
                                    "pagination_page_of",
                                    &[
                                        ("page", ((page + 1) as i64).into()),
                                        ("total", (page_count as i64).into()),
                                    ],
                                )),
                        )
                        .child(page_button(
                            format!("memcard-next-{card_path}"),
                            "chevron-right-16",
                            page + 1 < page_count,
                            card_path.clone(),
                            (page + 1).min(page_count - 1),
                        )),
                );
            }
        }
        cards_column = cards_column.child(group);
    }
    section.child(cards_column).into_any_element()
}

/// The 4 placeholder cards behind the locked overlay, and the real cards.
fn cloud_card(save: Option<(&CloudSave, Option<&'static str>)>, system: &str) -> AnyElement {
    let with_platform = save.is_some_and(|(_, p)| p.is_some());
    let art = img("images/emulation/hydra-save-card.png")
        .w(px(60.))
        .h(px(71.))
        .flex_none()
        .relative()
        .top(px(10.))
        .object_fit(gpui::ObjectFit::Contain);
    let info = |glyph_name: &str, text: String| {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_w_0()
            .letter_spacing(px(0.14))
            .text_color(hex(theme::SUBTLE))
            .child(glyph(glyph_name, 16., hex(theme::SUBTLE)))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(text),
            )
    };
    let mut top = div()
        .flex_none()
        .flex()
        .items_end()
        .justify_between()
        .gap(px(8.))
        .child(art);
    let mut title_row = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0();
    let mut infos = div().flex_none().flex().flex_col().gap(px(8.)).min_w_0();
    let title = |text: String| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .letter_spacing(px(0.16))
            .text_color(hex(theme::BODY))
            .child(text)
    };
    match save {
        Some((save, platform_label)) => {
            let menu_id = format!("cloud-menu-{}", save.id);
            let (menu_save, key) = (save.clone(), menu_id.clone());
            let platform = save.platform.clone();
            let fallback = super::cloud_platforms(system)[0].to_string();
            top = top.child(kebab(menu_id, move |_, cx| {
                let save = menu_save.clone();
                let platform = if platform.is_empty() {
                    fallback.clone()
                } else {
                    platform.clone()
                };
                open_menu(
                    &key,
                    vec![
                        Item::new("restore", t("cloud_restore"), "history"),
                        Item::new("rename", t("cloud_rename_title"), "pencil"),
                        Item::new("delete", t("cloud_delete"), "trash-16"),
                    ],
                    move |id, _, cx| match id {
                        "restore" => super::open_restore(Origin::Detail, &platform, &save, cx),
                        "rename" => super::open_rename(Origin::Detail, &save, cx),
                        "delete" => super::confirm_delete(Origin::Detail, &save, cx),
                        _ => {}
                    },
                    cx,
                );
            }));
            title_row = title_row
                .children(super::cloud_save_region(save).map(|r| {
                    img(super::flag_path(r))
                        .w(px(20.))
                        .h(px(11.25))
                        .rounded(px(4.))
                        .flex_none()
                }))
                .child(title(save.name().to_string()));
            infos = infos
                .child(info(
                    "device-desktop",
                    save.hostname.clone().unwrap_or_else(|| "—".into()),
                ))
                .children(platform_label.map(|p| info("cpu-16", p.to_string())))
                .child(info(
                    "clock-16",
                    format_date(save.local_last_modified_at.as_deref()),
                ));
        }
        None => {
            title_row = title_row.child(title("—".into()));
            infos = infos
                .child(info("device-desktop", "—".into()))
                .child(info("clock-16", "—".into()));
        }
    }
    div()
        .w_full()
        .h(px(if with_platform { 178. } else { 153. }))
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .p(px(16.))
        .flex()
        .flex_col()
        .justify_end()
        .gap(px(16.))
        .child(top)
        .child(title_row)
        .child(infos)
        .into_any_element()
}

/// The cloud grid: `auto-fit, minmax(max(200px, (100% - 48px) / 4), 1fr)`,
/// so a few saves share the whole row.
pub(crate) fn cloud_columns(width: f32, count: usize) -> (usize, f32) {
    let min = 200f32.max((width - 3.0 * 16.0) / 4.0);
    let fit = (((width + 16.0) / (min + 16.0)).floor() as usize).max(1);
    let columns = fit.min(count.max(1));
    (
        columns,
        (width - (columns as f32 - 1.0) * 16.0) / columns as f32,
    )
}

/// The connector: from the console's slot down to a bus 40px over the
/// first row, a drop to each first-row card, then down each column.
fn connector(width: f32, columns: usize, cell: f32, card_h: f32, count: usize) -> AnyElement {
    cloud_connector(width, 0.0, 56.0, columns, cell, card_h, count)
}

/// [`connector`] for a 320px console whose top is `console_top` in the
/// stage, the grid `gap` under it (Big Picture's stage: -12 and 40).
pub(crate) fn cloud_connector(
    width: f32,
    console_top: f32,
    gap: f32,
    columns: usize,
    cell: f32,
    card_h: f32,
    count: usize,
) -> AnyElement {
    const CONSOLE_W: f32 = 320.0;
    let console_h = CONSOLE_W * 221.0 / 411.0;
    let console_left = ((width - CONSOLE_W) / 2.0).max(0.0);
    let slot = (
        console_left + 59.5 / 411.0 * CONSOLE_W,
        console_top + 129.0 / 221.0 * console_h,
    );
    let grid_top = console_top + console_h + gap;
    let x_of = |col: usize| col as f32 * (cell + 16.0) + cell / 2.0;
    let top_of = |row: usize| grid_top + row as f32 * (card_h + 40.0);
    let first_row = count.min(columns);
    let mut segments: Vec<((f32, f32), (f32, f32))> = Vec::new();
    if count > 0 {
        let bus = grid_top - 40.0;
        let xs: Vec<f32> = (0..first_row).map(x_of).collect();
        let left = xs.iter().copied().fold(slot.0, f32::min);
        let right = xs.iter().copied().fold(slot.0, f32::max);
        segments.push((slot, (slot.0, bus)));
        segments.push(((left, bus), (right, bus)));
        for &x in &xs {
            segments.push(((x, bus), (x, grid_top)));
        }
        for i in columns..count {
            let (row, col) = (i / columns, i % columns);
            segments.push((
                (x_of(col), top_of(row - 1) + card_h),
                (x_of(col), top_of(row)),
            ));
        }
    }
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            use gpui::{PathBuilder, PathStyle, StrokeOptions, point};
            use lyon::tessellation::{LineCap, LineJoin};
            let o = bounds.origin;
            let mut path = PathBuilder::stroke(px(1.5)).with_style(PathStyle::Stroke(
                StrokeOptions::default()
                    .with_line_width(1.5)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            ));
            for ((x0, y0), (x1, y1)) in &segments {
                path.move_to(point(o.x + px(*x0), o.y + px(*y0)));
                path.line_to(point(o.x + px(*x1), o.y + px(*y1)));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, hex(0x3a3a3c));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The platform label of a Dolphin save.
fn dolphin_platform_label(platform: &str) -> Option<&'static str> {
    match platform {
        "gamecube" => Some("GameCube"),
        "wii" => Some("Wii"),
        _ => None,
    }
}

/// The cloud saves section (nothing while a subscriber has no saves).
fn cloud_saves_section(system: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let width = CLOUD_WIDTH.with(|w| w.get());
    if !super::subscribed(cx) {
        let (columns, cell) = cloud_columns(width, 4);
        let preview = grid(
            (0..4).map(|_| cloud_card(None, system)).collect(),
            columns,
            cell,
            16.,
            40.,
        );
        return Some(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(40.))
                .child(measure(&CLOUD_WIDTH))
                .child(section_header(
                    t("cloud_saves_section_title"),
                    Some(t("cloud_saves_section_description")),
                    Vec::new(),
                ))
                .child(
                    div()
                        .relative()
                        .w_full()
                        // __cloud-locked-preview: blur(6px) isn't available; the 0.5 stays
                        .child(div().opacity(0.5).child(preview))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .p(px(24.))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(16.))
                                .child(glyph("lock-24", 24., hex(theme::BODY)))
                                .child(
                                    div()
                                        .max_w(px(360.))
                                        .text_center()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hex(theme::MUTED))
                                        .child(crate::app::tr(
                                            "hydra_cloud.hydra_cloud_feature_found",
                                        )),
                                )
                                .child(
                                    button("cloud-locked-learn-more", ButtonTheme::Outline)
                                        .glyph("hydra-logo", 16.)
                                        .label(crate::app::tr("hydra_cloud.learn_more"))
                                        .on_click(|_, _, _| crate::hydra_cloud::show("backup")),
                                ),
                        ),
                )
                .into_any_element(),
        );
    }
    let (saves, refreshing) = with(|s| (s.detail.cloud.clone(), s.detail.cloud_refreshing));
    if saves.is_empty() {
        return None;
    }
    let refresh = button("cloud-refresh", ButtonTheme::Outline).disabled(refreshing);
    let refresh = if refreshing {
        refresh.child(super::spinner(
            "sync-13",
            13.,
            hex(theme::BODY),
            900.,
            window,
        ))
    } else {
        refresh.glyph("sync-13", 13.)
    };
    let dolphin = system == "dolphin";
    let with_platform = dolphin;
    let card_h = if with_platform { 178. } else { 153. };
    let (columns, cell) = cloud_columns(width, saves.len());
    let cards: Vec<AnyElement> = saves
        .iter()
        .map(|save| {
            let label = dolphin
                .then(|| dolphin_platform_label(&save.platform))
                .flatten();
            cloud_card(Some((save, label)), system)
        })
        .collect();
    let count = cards.len();
    Some(
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(40.))
            .child(measure(&CLOUD_WIDTH))
            .child(section_header(
                t("cloud_saves_section_title"),
                Some(t("cloud_saves_section_description")),
                vec![
                    refresh
                        .label(t("cloud_refresh"))
                        .on_click(|_, _, cx| super::detail_load_cloud(cx))
                        .into_any_element(),
                ],
            ))
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(56.))
                    .child(
                        img("images/emulation/console-backside.svg")
                            .w(px(320.))
                            .h(px(320. * 221. / 411.))
                            .flex_none(),
                    )
                    .child(connector(width, columns, cell, card_h, count))
                    .child(div().w_full().child(grid(cards, columns, cell, 16., 40.))),
            )
            .into_any_element(),
    )
}

/// A local saves section card: the memory card save card's look, the save's
/// location and size, and Back up (for a save matched with a game).
fn local_save_card(
    platform: &str,
    record: &SaveRecord,
    subscribed: bool,
    cx: &mut App,
) -> AnyElement {
    let key = format!("{platform}::{}", record_key(record));
    let backing_up =
        with(|s| s.detail.backing_up_key.as_deref() == Some(record_key(record).as_str()));
    let title = record.display_title().to_string();
    let mapped = record.object_id.is_some();
    let cover = record
        .library_image_url
        .clone()
        .or_else(|| record.icon_url.clone());
    let region = record
        .sku
        .as_deref()
        .and_then(hydra_emulators::discs::sku_region);
    let cover_el = match cover.and_then(|url| cover_image(url, cx)) {
        Some(image) => img(image).size_full().rounded(px(6.)).into_any_element(),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph("question-16", 20., hex(theme::SUBTLE)))
            .into_any_element(),
    };
    let mut sub = record
        .sku
        .clone()
        .unwrap_or_else(|| record.folder_name.clone());
    if !mapped {
        sub = format!("{sub} · {}", t("setup_match_unmatched"));
    }
    let count = tw(
        if record.file_count == 1 {
            "memcard_files_count_one"
        } else {
            "memcard_files_count_other"
        },
        &[("count", (record.file_count as i64).into())],
    );
    let meta = [
        (platform != "psp").then(|| record.card_label.clone()),
        Some(format_bytes(record.size_bytes)),
        Some(count),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let menu_id = format!("local-save-menu-{key}");
    let menu_key = menu_id.clone();
    let menu_record = record.clone();
    let platform = platform.to_string();
    div()
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .p(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .size(px(48.))
                .flex_none()
                .rounded(px(6.))
                .overflow_hidden()
                .bg(hex(0x050505))
                .child(cover_el),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .children(region.map(|r| {
                            img(super::flag_path(r))
                                .w(px(18.))
                                .h(px(10.125))
                                .rounded(px(4.))
                                .flex_none()
                        }))
                        .child(sub),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(meta),
                ),
        )
        .when(subscribed, |d| {
            d.child(kebab_turned(menu_id, false, move |_, cx| {
                let items = vec![
                    Item::new(
                        "backup",
                        t(if backing_up {
                            "cloud_backing_up"
                        } else {
                            "cloud_backup"
                        }),
                        "upload",
                    )
                    .disabled(backing_up || !mapped),
                ];
                let record = menu_record.clone();
                let platform = platform.clone();
                open_menu(
                    &menu_key,
                    items,
                    move |id, _, cx| {
                        if id == "backup" {
                            super::upload(Origin::Detail, platform.clone(), &record, cx);
                        }
                    },
                    cx,
                );
            }))
        })
        .into_any_element()
}

/// The local saves section: the saves PPSSPP or Dolphin keep on this
/// device (Refresh reads the folders again).
fn local_saves_section(system: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    let subscribed = super::subscribed(cx);
    let (saves, loading) = with(|s| (s.detail.local.clone(), s.detail.local_loading));
    let refresh = button("local-saves-refresh", ButtonTheme::Outline).disabled(loading);
    let refresh = if loading {
        refresh.child(super::spinner(
            "sync-13",
            13.,
            hex(theme::BODY),
            900.,
            window,
        ))
    } else {
        refresh.glyph("sync-13", 13.)
    };
    // Dolphin's title is a guide link to the Wii saves article
    let title = if system == "dolphin" {
        crate::components::guide_link::guide_link(
            "local-saves-wii-guide",
            t("local_emulator_saves_section_title"),
            "wii-saves",
            16.,
            Some(t("wii_saves_guide").into()),
        )
    } else {
        t("local_emulator_saves_section_title").into_any_element()
    };
    let section = div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(measure(&MEMCARD_WIDTH))
        .child(section_header(
            title,
            Some(t("local_emulator_saves_section_description")),
            vec![
                refresh
                    .label(t("cloud_refresh"))
                    .on_click(|_, _, _| super::detail_load_local())
                    .into_any_element(),
            ],
        ));
    if saves.is_empty() {
        return section
            .child(empty(t("no_local_emulator_saves")))
            .into_any_element();
    }
    let (columns, cell) = auto_fill(MEMCARD_WIDTH.with(|w| w.get()), 300., 8.);
    let cells = saves
        .iter()
        .map(|(platform, save)| local_save_card(platform, save, subscribed, cx))
        .collect();
    section
        .child(grid(cells, columns, cell, 8., 8.))
        .into_any_element()
}

/// The Saves tab (PPSSPP, Dolphin): the local saves, then the cloud saves.
pub fn saves_tab(system: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(28.))
        .child(local_saves_section(system, window, cx))
        .children(cloud_saves_section(system, window, cx))
        .into_any_element()
}

/// The Memory Card Backups tab (PS1 / PS2).
pub fn memory_cards_tab(system: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    let search = super::entity(cx).map(|e| e.read(cx).search.clone());
    div()
        .flex()
        .flex_col()
        .gap(px(28.))
        .child(memory_cards_section(system, search, window, cx))
        .children(cloud_saves_section(system, window, cx))
        .into_any_element()
}
