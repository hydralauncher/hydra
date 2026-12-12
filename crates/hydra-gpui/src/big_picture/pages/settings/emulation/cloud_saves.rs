//! The emulation detail's cloud saves section: a subscriber's cloud saves
//! for the system (listed per platform; GameCube and Wii for Dolphin), the
//! console's back with the connector to each card, the cards and their
//! menu (Restore, Rename, Delete). Nothing is drawn without a subscription
//! or saves.
//!
//! Data through the main window's services (`emulation_saves::list_cloud`,
//! `HYDRA_DEV_EMULATION_SAVES=fixture` gives its fixture saves); Delete asks
//! the `ConfirmationModal` and calls
//! `hydra_emulators::emulation_saves::delete` (blocked in a test run). The
//! Restore and Rename modals are `cloud_modals.rs`. Not drawn: the art's
//! drop shadow (0 4px 8px, black at 0.25).

use std::time::Instant;

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, SharedString, Styled, StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::emulation_saves::CloudSave;

use super::detail::{bright, item, line, muted, section_header, settings_toast, soft};
use super::memory_cards::{octicon, token};
use super::{EmulationState, with_state};
use crate::app::{tr, tr_with};
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::context_menu::{self, ContextMenu, ContextMenuItem};
use crate::big_picture::components::modal::{ModalMotion, layer_portal};
use crate::big_picture::components::{fx, outline, toast};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

/// The Refresh button's focus id.
pub const REFRESH_ID: &str = "emulation-detail-cloud-refresh";
/// The section's focus region.
const REGION_ID: &str = "emulation-detail-cloud-saves-region";

/// A save's menu button focus id.
fn menu_id(save: &CloudSave) -> String {
    format!("emulation-cloud-menu-{}", token(&save.id))
}

/// The section's state, reset when it mounts for another system.
#[derive(Default)]
pub struct State {
    system: Option<String>,
    generation: u64,
    /// An active subscription when the saves were (re)loaded.
    subscribed: bool,
    saves: Vec<CloudSave>,
    refreshing: bool,
    /// The open menu: the save's id and where it opens.
    open_menu: Option<(String, (f32, f32))>,
    delete_target: Option<CloudSave>,
    delete_motion: ModalMotion,
    /// The save to restore and the restore modal's own state.
    pub(super) restore: super::cloud_modals::Restore,
    /// The save to rename and the Rename modal's own state.
    pub(super) rename: super::cloud_modals::Rename,
}

fn with(cx: &mut App, f: impl FnOnce(&mut State)) {
    with_state(cx, |state| f(&mut state.cloud));
}

fn mount(system: String, cx: &mut App) {
    with(cx, |s| {
        let generation = s.generation + 1;
        *s = State {
            system: Some(system.clone()),
            generation,
            ..State::default()
        };
    });
    load(system, cx);
}

/// Loads the saves: nothing without a subscription, else every platform's
/// list.
fn load(system: String, cx: &mut App) {
    let subscribed = crate::emulation_saves::subscribed(cx);
    let mut generation = 0;
    with(cx, |s| {
        s.subscribed = subscribed;
        generation = s.generation;
        if subscribed {
            s.refreshing = true;
        } else {
            s.saves.clear();
        }
    });
    if !subscribed {
        return;
    }
    let handles = crate::emulation_saves::handles();
    let dev_system = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-cloud-saves-list",
        move || {
            crate::emulation_saves::cloud_platforms(&system)
                .into_iter()
                .flat_map(|platform| crate::emulation_saves::list_cloud(&handles, platform, None))
                .collect::<Vec<_>>()
        },
        move |saves, cx| {
            // test runs: HYDRA_DEV_OPEN_RESTORE (modals/emulation_restore.rs)
            let first = saves.first().cloned();
            with(cx, |s| {
                if s.generation == generation {
                    s.saves = saves;
                    s.refreshing = false;
                }
            });
            if let Some(save) = first {
                super::cloud_modals::dev_open_restore(save, &dev_system, cx);
            }
        },
    );
}

/// Loads the saves again after a restore or a rename.
pub(super) fn reload(system: String, cx: &mut App) {
    load(system, cx);
}

/// The detail closed: the section unmounts.
pub fn unmount(state: &mut EmulationState) {
    let generation = state.cloud.generation;
    state.cloud = State {
        generation,
        ..State::default()
    };
}

fn set_delete_target(target: Option<CloudSave>, cx: &mut App) {
    with(cx, |s| {
        s.delete_motion
            .set_visible(target.is_some(), Instant::now());
        if target.is_some() {
            s.delete_target = target;
        }
    });
}

/// Deletes the save once confirmed.
fn delete(cx: &mut App) {
    let mut target = None;
    let mut system = None;
    with(cx, |s| {
        target = s.delete_target.clone();
        system = s.system.clone();
    });
    let (Some(save), Some(system)) = (target, system) else {
        return;
    };
    if hydra_core::test_mode::account_writes_blocked() {
        log::info!(
            "test mode: blocked deleting the cloud save {} (an account write)",
            save.id
        );
        set_delete_target(None, cx);
        return;
    }
    let handles = crate::emulation_saves::handles();
    let id = save.id.clone();
    crate::ui_thread::spawn(
        "bp-settings-cloud-save-delete",
        move || hydra_emulators::emulation_saves::delete(&handles.api, &handles.db, &id),
        move |result, cx| {
            set_delete_target(None, cx);
            match result {
                Ok(()) => {
                    toast::show_success("Cloud save removed", settings_toast(), cx);
                    load(system, cx);
                }
                Err(e) => log::error!("Failed to delete emulation save: {e}"),
            }
        },
    );
}

/// A Dolphin save's platform label.
fn dolphin_platform_label(platform: &str) -> Option<&'static str> {
    match platform {
        "gamecube" => Some("GameCube"),
        "wii" => Some("Wii"),
        _ => None,
    }
}

/// The date in the en-US local format, or a dash.
fn format_date(iso: Option<&str>) -> String {
    crate::emulation_saves::format_date(iso)
}

/// The cloud saves section in a detail `width` px wide; `None` while it
/// draws nothing.
pub fn render_section(
    state: &EmulationState,
    system: &str,
    width: f32,
    up: &str,
    window: &mut Window,
) -> Option<AnyElement> {
    let s = &state.cloud;
    if s.system.as_deref() != Some(system) {
        let system = system.to_string();
        window.on_next_frame(move |_, cx| mount(system, cx));
        return None;
    }
    if !s.subscribed || s.saves.is_empty() {
        return None;
    }
    let first_menu = menu_id(&s.saves[0]);
    let refresh = Button::new(REFRESH_ID, tr("settings.cloud_refresh"))
        .variant(Variant::Secondary)
        .label_style(13., 20., muted())
        .icon_asset("sync-13", 13.)
        // the refresh icon spins while refreshing: 0.9s a turn, linear
        .icon_spin(s.refreshing.then_some(900.))
        .disabled(s.refreshing)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Left, FocusOverrideTarget::Block)
                .with(FocusDirection::Right, FocusOverrideTarget::Block)
                .with(FocusDirection::Up, item(up))
                .with(FocusDirection::Down, item(&first_menu)),
        )
        .on_click({
            let system = system.to_string();
            Handler::new(move |_, cx| load(system.clone(), cx))
        })
        .render(window);
    let actions = Group::horizontal("emulation-detail-cloud-actions")
        .generated()
        .scope(|| {
            div()
                .flex()
                .items_center()
                .child(refresh)
                .into_any_element()
        });
    let header = section_header(
        tr("settings.cloud_saves_section_title"),
        None,
        Some(tr("settings.cloud_saves_section_description")),
        vec![actions],
    );

    let dolphin = system == "dolphin";
    let card_h = if dolphin { 178. } else { 153. };
    let count = s.saves.len();
    let (columns, cell) = crate::emulation_saves::detail_view::cloud_columns(width, count);
    let cards: Vec<AnyElement> = s
        .saves
        .iter()
        .enumerate()
        .map(|(index, save)| {
            let previous = index.checked_sub(1).and_then(|i| s.saves.get(i));
            render_card(s, save, previous, s.saves.get(index + 1), dolphin, window)
        })
        .collect();
    // the cards: as many columns as fit, each at least 200px or a quarter of
    // the width less 48px; 16px column gap, 40px row gap; a short last row
    // keeps the track width
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let row: Vec<AnyElement> = cards.by_ref().take(columns).collect();
        let fill = columns - row.len();
        rows.push(
            div()
                .flex()
                .gap(px(16.))
                .children(
                    row.into_iter()
                        .map(|card| div().flex_1().min_w_0().child(card)),
                )
                .children((0..fill).map(|_| div().flex_1().min_w_0()))
                .into_any_element(),
        );
    }
    let stage = div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(40.))
        .child(
            // the console's back: 320px, 12px up
            img("images/emulation/console-backside.svg")
                .flex_none()
                .mt(px(-12.))
                .w(px(320.))
                .h(px(320. * 221. / 411.)),
        )
        .child(crate::emulation_saves::detail_view::cloud_connector(
            width, -12., 40., columns, cell, card_h, count,
        ))
        .child(div().w_full().flex().flex_col().gap(px(40.)).children(rows));

    Some(Group::vertical(REGION_ID).scope(|| {
        // the section's blocks 16px apart
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(nav::elements::region_probe(REGION_ID))
            .child(header)
            .child(stage)
            .into_any_element()
    }))
}

/// One cloud save card.
fn render_card(
    s: &State,
    save: &CloudSave,
    previous: Option<&CloudSave>,
    next: Option<&CloudSave>,
    dolphin: bool,
    window: &mut Window,
) -> AnyElement {
    let name = save.name().to_string();
    let platform_label = dolphin
        .then(|| dolphin_platform_label(&save.platform))
        .flatten();
    let menu = menu_id(save);
    let pointer = nav::pointer_events();
    let visible = nav::is_focus_visible(&menu);
    let lit = visible || (pointer && fx::hovered(&menu));

    let open = {
        let id = save.id.clone();
        let menu = menu.clone();
        Handler::new(move |_, cx| {
            let position = nav::item_bounds(&menu)
                .map(|b| (f32::from(b.right()) - 8., f32::from(b.bottom()) + 8.))
                .unwrap_or((0., 0.));
            context_menu::opened();
            let id = id.clone();
            with(cx, |s| s.open_menu = Some((id, position)));
        })
    };
    let side = |save: Option<&CloudSave>| match save {
        Some(save) => item(&menu_id(save)),
        None => FocusOverrideTarget::Block,
    };
    let menu_button = FocusItem::new(menu.clone())
        .label(name.clone())
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Left, side(previous))
                .with(FocusDirection::Right, side(next))
                .with(FocusDirection::Up, item(REFRESH_ID)),
        )
        .on_click(open)
        .wrap(
            fx::track_hover(div().id(SharedString::from(menu.clone())), &menu)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .when(pointer, |d| d.cursor_pointer())
                .child(
                    // the menu icon, turned 90deg
                    div()
                        .size(px(16.))
                        .transform(ElementTransform::rotate_degrees(90.))
                        .child(octicon(
                            "kebab-horizontal",
                            16.,
                            if lit { bright() } else { muted() },
                        )),
                )
                .when(visible, |d| d.child(outline(1., 2., 4., theme::primary()))),
        );

    let context = s
        .open_menu
        .as_ref()
        .filter(|(open, _)| *open == save.id)
        .map(|(_, position)| {
            let target = save.clone();
            let (restore, rename) = (save.clone(), save.clone());
            // the save's platform, else the system's first
            let platform = if save.platform.is_empty() {
                s.system
                    .as_deref()
                    .and_then(|system| {
                        crate::emulation_saves::cloud_platforms(system)
                            .first()
                            .map(|p| p.to_string())
                    })
                    .unwrap_or_default()
            } else {
                save.platform.clone()
            };
            ContextMenu {
                key: format!("cloud-{}", token(&save.id)),
                items: vec![
                    ContextMenuItem::new("restore", tr("settings.cloud_restore"))
                        .icon_asset("history", 16.)
                        .on_select(Handler::new(move |_, cx| {
                            super::cloud_modals::open_restore(restore.clone(), platform.clone(), cx)
                        })),
                    ContextMenuItem::new("rename", tr("settings.cloud_rename_title"))
                        .icon_asset("pencil", 16.)
                        .on_select(Handler::new(move |_, cx| {
                            super::cloud_modals::open_rename(rename.clone(), cx)
                        })),
                    ContextMenuItem::new("delete", tr("settings.cloud_delete"))
                        .icon_asset("trash-16", 16.)
                        .danger(true)
                        .on_select(Handler::new(move |_, cx| {
                            set_delete_target(Some(target.clone()), cx)
                        })),
                ],
                position: *position,
                on_close: Handler::new(|_, cx| with(cx, |s| s.open_menu = None)),
                restore_focus_id: Some(menu.clone()),
            }
            .render(window)
        });

    let info = |icon: &str, text: String| {
        line(14.)
            .flex()
            .items_center()
            .gap(px(12.))
            .min_w_0()
            .letter_spacing(px(0.14))
            .text_color(muted())
            .child(octicon(icon, 16., muted()))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(text),
            )
    };
    div()
        .w_full()
        .h(px(if platform_label.is_some() { 178. } else { 153. }))
        .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
        .border_1()
        .border_color(theme::white(0.08))
        .rounded(px(8.))
        .p(px(16.))
        .flex()
        .flex_col()
        .justify_end()
        .gap(px(16.))
        .child(
            div()
                .flex_none()
                .flex()
                .items_end()
                .justify_between()
                .gap(px(8.))
                .child(
                    img("images/emulation/hydra-save-card.png")
                        .flex_none()
                        .relative()
                        .top(px(10.))
                        .w(px(60.))
                        .h(px(71.))
                        .object_fit(ObjectFit::Contain),
                )
                .child(menu_button)
                .children(context),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(
                    line(18.)
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::BOLD)
                        .letter_spacing(px(0.18))
                        .text_color(soft())
                        .child(name),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(8.))
                .min_w_0()
                .child(info(
                    "device-desktop",
                    save.hostname.clone().unwrap_or_else(|| "\u{2014}".into()),
                ))
                .children(platform_label.map(|p| info("cpu-16", p.to_string())))
                .child(info(
                    "clock-16",
                    format_date(save.local_last_modified_at.as_deref()),
                )),
        )
        .into_any_element()
}

/// The delete `ConfirmationModal` (built after the section).
pub fn render_modals(state: &EmulationState, window: &mut Window) {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let s = &state.cloud;
    // the Restore and Rename modals come first
    if let Some(system) = s.system.as_deref() {
        super::cloud_modals::render_modals(&s.restore, &s.rename, system, window);
    }
    if !s.delete_motion.mounted(Instant::now()) {
        return;
    }
    let name = s
        .delete_target
        .as_ref()
        .map(|save| save.name().to_string())
        .unwrap_or_default();
    let modal = ConfirmationModal {
        layer_id: "emulation-cloud-delete-confirmation".into(),
        title: tr("settings.cloud_delete_title"),
        description: tr_with(
            "settings.cloud_delete_description",
            &[("name", name.into())],
        ),
        confirm_label: tr("settings.cloud_delete"),
        // the default Cancel label
        cancel_label: "Cancel".into(),
        on_close: Handler::new(|_, cx| set_delete_target(None, cx)),
        on_confirm: Handler::new(|_, cx| delete(cx)),
        loading: false,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&s.delete_motion, window);
    if let Some(modal) = modal {
        layer_portal(modal);
    }
}
