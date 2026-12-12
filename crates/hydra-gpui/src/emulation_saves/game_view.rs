//! The Hydra Cloud category of a classics game's options modal: its local
//! saves (the memory card records matched to it) and its cloud saves.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px,
    svg,
};
use hydra_emulators::emulation_saves::CloudSave;
use hydra_emulators::memcard::records::SaveRecord;

use super::{Origin, format_bytes, format_date, record_key, t, with};
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, ease, hex, rgba8};

fn glyph(name: &str, size: f32) -> gpui::Svg {
    svg()
        .path(icon(name))
        .size(px(size))
        .flex_none()
        .text_color(hex(theme::SUBTLE))
}

/// The 64x82 save card art, lifted 36px over the card's top.
fn card_icon() -> AnyElement {
    img("images/emulation/hydra-save-card.png")
        .w(px(64.))
        .h(px(82.))
        .mt(px(-36.))
        .flex_none()
        .object_fit(gpui::ObjectFit::Contain)
        .into_any_element()
}

fn flag(region: Option<&'static str>) -> Option<AnyElement> {
    region.map(|r| {
        img(super::flag_path(r))
            .w(px(20.))
            .h(px(11.25))
            .rounded(px(4.))
            .flex_none()
            .into_any_element()
    })
}

/// A meta line: the icon and the text, ellipsized.
fn meta(glyph_name: &str, text: String) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w_0()
        .text_size(px(theme::HINT_SIZE))
        .text_color(hex(theme::BODY))
        .child(glyph(glyph_name, 14.))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text),
        )
        .into_any_element()
}

fn card(
    id: String,
    head: Vec<AnyElement>,
    meta_lines: Vec<AnyElement>,
    actions: AnyElement,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .flex()
        .flex_col()
        .gap(px(12.))
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .py(px(12.))
        .px(px(16.))
        .child(div().flex().items_center().gap(px(12.)).children(head))
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .children(meta_lines),
                )
                .child(actions),
        )
        .into_any_element()
}

fn card_title(text: String) -> AnyElement {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
        .into_any_element()
}

/// `<small>`: the size at `font-size: smaller`.
fn card_size(text: String) -> AnyElement {
    div()
        .ml_auto()
        .flex_none()
        .text_size(px(11.67))
        .text_color(hex(theme::SUBTLE))
        .child(text)
        .into_any_element()
}

fn local_card(
    platform: &str,
    record: &SaveRecord,
    uploading: bool,
    window: &mut Window,
) -> AnyElement {
    let key = record_key(record);
    let title = record.display_title().to_string();
    let region = record
        .sku
        .as_deref()
        .and_then(hydra_emulators::discs::sku_region);
    // the device label: this device's name, else the card's
    let device = record
        .hostname
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .unwrap_or(&record.card_label)
        .to_string();
    let modified = (record.modified_at != 0.0)
        .then(|| hydra_emulators::emulation_saves::iso(record.modified_at));
    let mut head = vec![card_icon()];
    head.extend(flag(region));
    head.push(card_title(title));
    head.push(card_size(format_bytes(record.size_bytes)));
    let upload_button = button(
        SharedString::from(format!("game-emu-upload-{key}")),
        ButtonTheme::Outline,
    )
    .disabled(uploading);
    let upload_button = if uploading {
        upload_button.child(super::spinner(
            "sync-14",
            14.,
            hex(theme::BODY),
            1000.,
            window,
        ))
    } else {
        upload_button.glyph("upload", 14.)
    };
    let platform = platform.to_string();
    let record_clone = record.clone();
    card(
        format!("game-emu-local-{key}"),
        head,
        vec![
            meta("device-desktop", device),
            meta("clock-14", format_date(modified.as_deref())),
        ],
        upload_button
            .label(t(if uploading {
                "cloud_backing_up"
            } else {
                "cloud_backup"
            }))
            .on_click(move |_, _, cx| {
                super::upload(Origin::Game, platform.clone(), &record_clone, cx)
            })
            .into_any_element(),
    )
}

fn cloud_card(platform: &str, save: &CloudSave) -> AnyElement {
    let name = save.name().to_string();
    let mut head = vec![card_icon()];
    head.extend(flag(super::cloud_save_region(save)));
    head.push(card_title(name));
    let rename_save = save.clone();
    let group_id = SharedString::from(format!("game-emu-rename-{}", save.id));
    head.push(
        div()
            .id(group_id.clone())
            .group(group_id.clone())
            .flex_none()
            .p(px(4.))
            .cursor_pointer()
            .on_click(move |_, _, cx| super::open_rename(Origin::Game, &rename_save, cx))
            .child(
                svg()
                    .path(icon("pencil"))
                    .size(px(14.))
                    .text_color(hex(theme::SUBTLE))
                    .group_hover(group_id, |s| s.text_color(hex(theme::MUTED))),
            )
            .into_any_element(),
    );
    head.push(card_size(format_bytes(save.artifact_length_in_bytes)));
    let (restore_save, delete_save) = (save.clone(), save.clone());
    let platform = platform.to_string();
    let actions = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .flex_none()
        .child(
            button(
                SharedString::from(format!("game-emu-restore-{}", save.id)),
                ButtonTheme::Outline,
            )
            .glyph("history-14", 14.)
            .label(t("cloud_restore"))
            .on_click(move |_, _, cx| {
                super::open_restore(Origin::Game, &platform, &restore_save, cx)
            }),
        )
        .child(
            // __delete: 40px, the error color at .3 / .1, .2 / full on hover
            div()
                .id(SharedString::from(format!("game-emu-delete-{}", save.id)))
                .h(px(40.))
                .px(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .border_1()
                .border_color(rgba8(0xe1, 0x1d, 0x48, 0.3))
                .bg(rgba8(0xe1, 0x1d, 0x48, 0.1))
                .text_color(hex(theme::ERROR))
                .cursor_pointer()
                .transitions(|t| {
                    t.bg(millis(200).with_easing(ease))
                        .border_color(millis(200).with_easing(ease))
                })
                .hover(|s| {
                    s.bg(rgba8(0xe1, 0x1d, 0x48, 0.2))
                        .border_color(hex(theme::ERROR))
                })
                .on_click(move |_, _, cx| super::confirm_delete(Origin::Game, &delete_save, cx))
                .child(
                    svg()
                        .path(icon("trash-16"))
                        .size(px(16.))
                        .text_color(hex(theme::ERROR)),
                ),
        )
        .into_any_element();
    card(
        format!("game-emu-cloud-{}", save.id),
        head,
        vec![
            meta("code-16", save.file_name.clone()),
            meta(
                "device-desktop",
                save.hostname.clone().unwrap_or_else(|| "—".into()),
            ),
            meta(
                "clock-14",
                format_date(save.local_last_modified_at.as_deref()),
            ),
        ],
        actions,
    )
}

fn group(title: String, cards: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(theme::HINT_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .letter_spacing(px(theme::HINT_SIZE * 0.04))
                .text_color(hex(theme::SUBTLE))
                .child(title.to_uppercase()),
        )
        .child(
            div()
                .pt(px(28.))
                .flex()
                .flex_col()
                .gap(px(44.))
                .children(cards),
        )
        .into_any_element()
}

fn prompt(art: AnyElement, title: String, text: String, action: Option<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .py(px(40.))
        .px(px(24.))
        .child(div().mb(px(4.)).child(art))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(theme::MUTED))
                .child(title),
        )
        .child(
            div()
                .max_w(px(360.))
                .text_center()
                .text_size(px(theme::HINT_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(text),
        )
        .children(action)
        .into_any_element()
}

/// The emulation saves of the game in the options modal (`platform` is
/// ps1 / ps2 / psp / gamecube / wii).
pub fn render(window: &mut Window, cx: &mut App) -> AnyElement {
    let subscribed = super::subscribed(cx);
    if !subscribed {
        // __upgrade
        return div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(crate::app::tr("hydra_cloud.hydra_cloud_feature_found")),
            )
            .child(
                button("game-emu-learn-more", ButtonTheme::Primary)
                    .label(crate::app::tr("hydra_cloud.learn_more"))
                    .on_click(|_, _, _| {
                        crate::services::checkout::open_checkout(Default::default())
                    }),
            )
            .into_any_element();
    }
    let (platform, object_id, cloud, records, loading, uploading_key) = with(|s| {
        let g = &s.game;
        (
            g.platform.clone(),
            g.object_id.clone(),
            g.cloud.clone(),
            g.records.clone(),
            g.loading,
            g.uploading_key.clone(),
        )
    });
    let memory_card = matches!(platform.as_str(), "ps1" | "ps2");
    let has_any_local_storage = !records.is_empty();
    let local: Vec<&SaveRecord> = records
        .iter()
        .filter(|r| r.object_id.as_deref() == Some(object_id.as_str()))
        .collect();

    let refresh = (has_any_local_storage || !memory_card).then(|| {
        let b = button("game-emu-refresh", ButtonTheme::Outline).disabled(loading);
        let b = if loading {
            b.child(super::spinner(
                "sync-13",
                13.,
                hex(theme::BODY),
                1000.,
                window,
            ))
        } else {
            b.glyph("sync-13", 13.)
        };
        b.label(t("cloud_refresh"))
            .on_click(|_, _, cx| super::game_load(cx))
    });
    // "Browse files": a data.bin Dolphin exported
    let browse = (platform == "wii").then(|| {
        let busy = uploading_key.as_deref() == Some(super::WII_DATA_BIN_KEY);
        let b = button("game-emu-wii-browse", ButtonTheme::Outline).disabled(busy);
        let b = if busy {
            b.child(super::spinner(
                "sync-14",
                14.,
                hex(theme::BODY),
                1000.,
                window,
            ))
        } else {
            b.glyph("upload", 14.)
        };
        b.label(t("browse_files"))
            .on_click(|_, _, cx| super::upload_wii(cx))
    });
    let header = div()
        .mb(px(24.))
        .flex()
        .items_start()
        .justify_between()
        .gap(px(16.))
        .child(
            // a flex item that shrinks: its text wraps
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(theme::MUTED))
                        // Wii's title is a guide link to the Wii saves guide
                        .child(if platform == "wii" {
                            crate::components::guide_link::guide_link(
                                "game-emu-wii-guide",
                                t("cloud_saves_section_title"),
                                "wii-saves",
                                16.,
                                Some(t("wii_saves_guide").into()),
                            )
                        } else {
                            t("cloud_saves_section_title").into_any_element()
                        }),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(t("cloud_saves_section_description")),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .flex_none()
                .children(browse)
                .children(refresh),
        );

    let body = if memory_card && !has_any_local_storage && cloud.is_empty() {
        let system = platform.clone();
        prompt(
            img("images/emulation/hydra-save-card.png")
                .w(px(56.))
                .h(px(72.))
                .opacity(0.55)
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element(),
            t("game_no_memcards_title"),
            t("game_no_memcards_description"),
            Some(
                button("game-emu-add-card", ButtonTheme::Outline)
                    .glyph("plus-14", 14.)
                    .label(t("game_add_memory_card"))
                    .on_click(move |_, _, cx| {
                        crate::shell::navigate(
                            format!("/settings?tab=emulation&system={system}"),
                            cx,
                        )
                    })
                    .into_any_element(),
            ),
        )
    } else if local.is_empty() && cloud.is_empty() {
        prompt(
            div()
                .w(px(56.))
                .h(px(72.))
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.55)
                .child(glyph("search-24", 40.))
                .into_any_element(),
            t("game_no_saves_title"),
            t(if memory_card {
                "game_no_saves_found"
            } else {
                "game_no_emulator_saves_found"
            }),
            None,
        )
    } else {
        let mut groups = Vec::new();
        if !local.is_empty() {
            let cards = local
                .iter()
                .map(|r| {
                    let uploading = uploading_key.as_deref() == Some(record_key(r).as_str());
                    local_card(&platform, r, uploading, window)
                })
                .collect();
            groups.push(group(t("game_local_saves_title"), cards));
        }
        if !cloud.is_empty() {
            let cards = cloud.iter().map(|s| cloud_card(&platform, s)).collect();
            groups.push(group(t("game_cloud_group_title"), cards));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .children(groups)
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(header)
        .child(body)
        .into_any_element()
}
