//! The General category's Appearance group: the theme actions, the theme
//! cards, the placeholder and the import, delete and delete-all modals.
//! Themes are the Electron app's `themes` sublevel (`hydra_theme::store`):
//! the store's themes come in through the `install-theme` deep link, and
//! each one can be set, unset and deleted (or all of them at once).
//! Creating a theme and the theme editor are not supported yet, so the
//! Create and edit buttons aren't drawn.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px, svg,
};
use hydra_theme::store::{self, Theme};

use super::SettingsPage;
use crate::app::{self, tr, tr_or, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::custom_theme::{self as custom, apply, slot};
use crate::nav::NavEvent;
use crate::theme::{self, hex, white};

/// `text-transform: capitalize`: each word's first letter in upper case.
fn capitalize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for c in name.chars() {
        if start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            if c.is_whitespace() {
                start = true;
            }
            out.push(c);
        }
    }
    out
}

/// A theme operation failed: it is logged.
fn log_error(what: &str, error: impl std::fmt::Display) {
    log::error!(target: "renderer", "{what}: {error}");
}

impl SettingsPage {
    /// The list, most recently updated first.
    pub(super) fn refresh_themes(&mut self) {
        self.themes = store::list(&app::db());
    }

    /// The active theme off, this one on.
    fn set_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let db = app::db();
        if store::get(&db, id).is_none() {
            return;
        }
        if let Err(error) = store::activate(&db, id) {
            log_error("Failed to set the theme", error);
            return;
        }
        custom::apply_theme(store::get(&db, id), cx);
        self.refresh_themes();
        cx.notify();
    }

    fn unset_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        custom::apply_theme(None, cx);
        if let Err(error) = store::deactivate(&app::db(), id) {
            log_error("Failed to unset the theme", error);
        }
        self.refresh_themes();
        cx.notify();
    }

    fn confirm_delete_theme(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let mut dialog = Confirm::new(
            tr("settings.delete_theme"),
            tr_with(
                "settings.delete_theme_description",
                &[("theme", name.into())],
            ),
            tr("settings.delete_theme"),
            tr("settings.cancel"),
            false,
            move |_, cx| {
                let db = app::db();
                // the active theme's CSS goes
                if store::get(&db, &id).is_some_and(|t| t.is_active) {
                    custom::apply_theme(None, cx);
                }
                if let Err(error) = store::delete(&db, &id) {
                    log_error("Failed to delete the theme", error);
                }
                let _ = weak.update(cx, |page, cx| {
                    page.refresh_themes();
                    cx.notify();
                });
            },
        );
        // the description under the title, Cancel then the action at the end
        dialog.delete_layout = true;
        modal::confirm(dialog, cx);
    }

    fn confirm_delete_all_themes(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let mut dialog = Confirm::new(
            tr("settings.delete_all_themes"),
            tr("settings.delete_all_themes_description"),
            tr("settings.delete_all_themes"),
            tr("settings.cancel"),
            false,
            move |_, cx| {
                let db = app::db();
                if store::active(&db).is_some() {
                    custom::apply_theme(None, cx);
                }
                if let Err(error) = store::delete_all(&db) {
                    log_error("Failed to delete the themes", error);
                }
                let _ = weak.update(cx, |page, cx| {
                    page.refresh_themes();
                    cx.notify();
                });
            },
        );
        dialog.delete_layout = true;
        modal::confirm(dialog, cx);
    }

    /// `/settings?theme=…&authorId=…&authorName=…` (hydralauncher://install-theme):
    /// General, with the import modal over it. The link leaves the URL
    /// (replacing the entry) so it shows once.
    pub fn open_theme_import(
        &mut self,
        name: Option<&str>,
        author_id: Option<&str>,
        author_name: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let (Some(name), Some(author_id), Some(author_name)) = (
            name.filter(|s| !s.is_empty()),
            author_id.filter(|s| !s.is_empty()),
            author_name.filter(|s| !s.is_empty()),
        ) else {
            return;
        };
        // an import is running: its dialog stays until it's done (a second
        // dialog in its place would be the one its finish closes)
        if modal::is_busy(cx) {
            log::warn!(target: "renderer", "a theme import is running; ignoring the link for {name}");
            return;
        }
        self.select("general", cx);
        cx.emit(NavEvent::Replace("/settings".into()));
        let (name, author_id, author_name) = (
            name.to_string(),
            author_id.to_string(),
            author_name.to_string(),
        );
        let weak = cx.entity().downgrade();
        let mut dialog = Confirm::new(
            tr("settings.import_theme"),
            tr_with(
                "settings.import_theme_description",
                &[("theme", name.clone().into())],
            ),
            tr("settings.import_theme"),
            tr("settings.cancel"),
            false,
            move |_, cx| import_theme(&name, &author_id, &author_name, weak, cx),
        )
        // the modal waits for the import before it closes
        .keep_open();
        dialog.delete_layout = true;
        modal::confirm(dialog, cx);
    }

    /// `div.settings-appearance`: the actions, then the cards (or the
    /// placeholder).
    pub(super) fn appearance(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let empty = self.themes.is_empty();
        let actions = div().flex().justify_between().items_center().child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    button("themes-web-store", ButtonTheme::Primary)
                        .glyph("globe", 16.)
                        .label(tr("settings.web_store"))
                        .on_click(|_, _, _| {
                            crate::services::checkout::open_external(store::STORE_URL)
                        }),
                )
                .child(
                    button("themes-clear", ButtonTheme::Danger)
                        .disabled(empty)
                        .glyph("trash", 16.)
                        .label(tr("settings.clear_themes"))
                        .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                            page.confirm_delete_all_themes(cx)
                        })),
                ),
        );
        let list = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .map(|d| apply::surface(d, slot::THEME_LIST, 0.))
            .map(|d| apply::boxed(d, slot::THEME_LIST, apply::BoxProps::INNER));
        let list = if empty {
            list.child(placeholder())
        } else {
            let cards: Vec<AnyElement> = self
                .themes
                .iter()
                .enumerate()
                .map(|(i, theme)| self.theme_card(i, theme, cx))
                .collect();
            list.children(cards)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(actions)
            .child(list)
            .into_any_element()
    }

    /// `div.theme-card`
    fn theme_card(&self, index: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (card_slot, title_slot) = if theme.is_active {
            (slot::THEME_CARD_ACTIVE, slot::THEME_CARD_ACTIVE_TITLE)
        } else {
            (slot::THEME_CARD, slot::THEME_CARD_TITLE)
        };
        let id = theme.id.clone();
        let toggle = if theme.is_active {
            button(("theme-unset", index), ButtonTheme::Dark)
                .label(tr("settings.unset_theme"))
                .on_click(
                    cx.listener(move |page: &mut SettingsPage, _, _, cx| page.unset_theme(&id, cx)),
                )
        } else {
            button(("theme-set", index), ButtonTheme::Outline)
                .label(tr("settings.set_theme"))
                .on_click(
                    cx.listener(move |page: &mut SettingsPage, _, _, cx| page.set_theme(&id, cx)),
                )
        };
        let (id, name) = (theme.id.clone(), theme.name.clone());
        // `.theme-card__actions__right Button`: padding 8px 12px
        let delete = button(("theme-delete", index), ButtonTheme::Outline)
            .glyph("trash", 16.)
            .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                page.confirm_delete_theme(id.clone(), name.clone(), cx)
            }))
            .px(px(12.));
        let delete = crate::components::title_tip::title(delete, tr("settings.delete_theme"));
        let author = theme
            .author_name
            .clone()
            .filter(|name| !name.is_empty())
            .map(|author_name| {
                let profile = theme.author.clone().unwrap_or_default();
                let name_themed = apply::text_color(slot::THEME_CARD_AUTHOR_NAME).is_some();
                // p.theme-card__author: "by" and the name's button
                div()
                    .flex()
                    .items_center()
                    .h(px(20.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .map(|d| apply::text(d, slot::THEME_CARD_AUTHOR))
                    .child(tr_or("settings.by", "by"))
                    .child(
                        div()
                            .id(("theme-author", index))
                            .ml(px(4.))
                            .text_size(px(theme::BUTTON_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::with_alpha(hex(theme::MUTED), 0.8))
                            // button.theme-card__author__name
                            .map(|d| apply::text(d, slot::THEME_CARD_AUTHOR_NAME))
                            .cursor_pointer()
                            // the native hover color only when the theme
                            // leaves the name's color alone
                            .hover(move |s| {
                                let s = s.underline();
                                let s = if name_themed {
                                    s
                                } else {
                                    s.text_color(hex(theme::MUTED))
                                };
                                apply::hover(s, slot::THEME_CARD_AUTHOR_NAME)
                            })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(NavEvent::Navigate(format!("/profile/{profile}")))
                            }))
                            .child(author_name),
                    )
            });
        div()
            .id(("theme-card", index))
            .relative()
            .w_full()
            .min_h(px(160.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(white(if theme.is_active { 0.04 } else { 0.01 }))
            .map(|d| apply::surface(d, card_slot, 8.))
            .map(|d| apply::boxed(d, card_slot, apply::BoxProps::INNER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .map(|d| apply::text(d, title_slot))
                            .child(capitalize(&theme.name)),
                    ),
            )
            .children(author)
            .child(
                div()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .bottom(px(16.))
                    .flex()
                    .justify_between()
                    .gap(px(8.))
                    .child(div().flex().gap(px(8.)).child(toggle))
                    .child(div().flex().gap(px(8.)).child(delete)),
            )
            .into_any_element()
    }
}

/// `button.theme-placeholder`: shown when there are no themes. Creating a
/// theme is not supported yet, so it takes no clicks.
fn placeholder() -> AnyElement {
    div()
        .w_full()
        .min_h(px(160.))
        .px(px(24.))
        .py(px(40.))
        .flex()
        .flex_col()
        .justify_center()
        .items_center()
        .gap(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(theme::border())
        .bg(white(0.01))
        .child(
            svg()
                .path(icon("alert"))
                .size(px(32.))
                .text_color(hex(theme::BODY))
                .opacity(0.7),
        )
        .child(
            div()
                .max_w(px(400.))
                .text_center()
                .text_size(px(theme::BODY_SIZE))
                .line_height(px(theme::BODY_SIZE * 1.6))
                .text_color(theme::with_alpha(hex(theme::BODY), 0.85))
                .child(tr("settings.no_themes")),
        )
        .into_any_element()
}

/// The import: the store theme saved, its CSS and achievement sound fetched
/// from the store, then it replaces the active theme. The modal stays
/// (busy) until it's done; a theme whose CSS can't be fetched stays saved
/// but isn't set.
fn import_theme(
    name: &str,
    author_id: &str,
    author_name: &str,
    page: gpui::WeakEntity<SettingsPage>,
    cx: &mut gpui::App,
) {
    let failed = |error: String, cx: &mut gpui::App| {
        log_error("Failed to import the theme", error);
        toast::error(tr("settings.error_importing_theme"), cx);
        modal::finish_confirm(cx);
    };
    let theme = store::new_store_theme(name, author_id, author_name);
    let db = app::db();
    if let Err(error) = store::put(&db, &theme) {
        failed(error.to_string(), cx);
        return;
    }
    let Some(root) = custom::themes_root() else {
        failed("no folder for the themes".into(), cx);
        return;
    };
    crate::ui_thread::spawn(
        "theme-import",
        move || {
            // the stylesheet first (saved in the theme's folder for the
            // loader): without it the theme can't show
            let css = hydra_theme::fetch::theme_css(&theme, &store::theme_dir(&root, &theme))
                .map(|_| hydra_theme::fetch::import_store_sound(&theme, &root));
            (theme, root, css)
        },
        move |(mut theme, root, css), cx| {
            use hydra_theme::fetch::StoreSound;
            let sound = match css {
                Ok(sound) => sound,
                Err(error) => {
                    failed(error, cx);
                    let _ = page.update(cx, |page, cx| {
                        page.refresh_themes();
                        cx.notify();
                    });
                    return;
                }
            };
            let db = app::db();
            match sound {
                // hasCustomSound: true
                StoreSound::Imported(_) => {
                    theme.has_custom_sound = Some(true);
                    theme.updated_at = store::now();
                    if let Err(error) = store::put(&db, &theme) {
                        log_error("Failed to import theme sound", error);
                    }
                }
                // the loader's marker: don't ask the store again
                StoreSound::Missing => {
                    let dir = store::theme_dir(&root, &theme);
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(dir.join(".no-sound"), b"");
                }
                StoreSound::Unreachable => {}
            }
            if let Err(error) = store::activate(&db, &theme.id) {
                failed(error.to_string(), cx);
                return;
            }
            custom::apply_theme(store::get(&db, &theme.id), cx);
            let _ = page.update(cx, |page, cx| {
                page.refresh_themes();
                cx.notify();
            });
            toast::success(tr("settings.theme_imported"), cx);
            modal::finish_confirm(cx);
        },
    );
}
