//! What the user changes: a collection, the games in it, a concealed game.
//! Every change goes to the account first; when that fails the screen stays
//! on what the account has and a toast says so.

use std::time::Instant;

use gpui::{App, Window};
use hydra_bp_data::collections::MAX_COLLECTIONS;
use hydra_bp_data::toast::ToastOptions;
use hydra_core::library::{LibraryGame, Presentation};
use hydra_core::library_actions::{self, Visibility};

use super::super::{LibraryPage, page_handler};
use super::Event;
use super::layout::Area;
use crate::big_picture::components::context_menu::{ContextMenu, ContextMenuItem};
use crate::big_picture::components::modal::{ModalMotion, layer_portal};
use crate::big_picture::components::tv_dialog::{
    Hint, Pad, Rows, TvButton, TvDialog, hints, paragraph,
};
use crate::big_picture::components::{exact, toast};
use crate::services::collections::{self as service, Refusal};

const DELETE_LAYER: &str = "library-collection-delete";
const DELETE_CANCEL: &str = "library-collection-delete-cancel";
const DELETE_CONFIRM: &str = "library-collection-delete-confirm";
/// Where the card in front opens its menu, from the middle of the window.
const MENU_X: f32 = 220.;
const MENU_Y: f32 = 0.62;

/// Asks before a collection is deleted.
#[derive(Default)]
pub(in super::super) struct DeleteDialog {
    id: String,
    name: String,
    motion: ModalMotion,
}

impl DeleteDialog {
    pub fn is_open(&self) -> bool {
        self.motion.visible()
    }

    pub fn close(&mut self) {
        self.motion.set_visible(false, Instant::now());
    }
}

fn note(cx: &mut App, title: &str) {
    toast::show_success(title, ToastOptions::default(), cx);
}

fn failure(cx: &mut App, title: &str) {
    toast::show_error(title, ToastOptions::default(), cx);
}

/// The answer to the account goes back to the open library page.
fn with_page(cx: &mut App, f: impl FnOnce(&mut LibraryPage, &mut Window, &mut App) + 'static) {
    let Some(window) = crate::big_picture::window() else {
        return;
    };
    let _ = window.update(cx, |_, window, cx| {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                f(&mut root.pages.library, window, cx);
                cx.notify();
            });
        }
    });
}

fn members(row: &Presentation) -> Vec<(String, String)> {
    row.members
        .iter()
        .map(|m| (m.shop().to_string(), m.object_id().to_string()))
        .collect()
}

/// The collections and the library changed on the account.
fn reload(cx: &mut App) {
    service::load(cx);
    crate::shell::reload_library(cx);
    crate::big_picture::library::reload(cx);
}

impl LibraryPage {
    pub(super) fn retry_collections(&mut self, cx: &mut App) {
        self.retrying = true;
        service::load(cx);
    }

    /// The account's collections answered.
    pub(in crate::big_picture::pages) fn collections_loaded(
        &mut self,
        result: Result<serde_json::Value, ()>,
        cx: &mut App,
    ) {
        let failed = result.is_err();
        self.collections.apply(result);
        self.data_key.clear();
        if std::mem::take(&mut self.retrying) {
            if failed {
                failure(cx, "Collections didn't load");
            } else if let Some(open) = &mut self.shelf.open {
                open.waiting = true;
            }
        }
    }

    pub(super) fn open_collection_menu(&mut self, id: &str) {
        crate::big_picture::components::context_menu::opened();
        self.shelf.menu = Some(id.to_string());
    }

    pub(super) fn render_collection_menu(&mut self, area: &Area, window: &mut Window) {
        let Some(id) = self.shelf.menu.clone() else {
            return;
        };
        let with_id = |f: fn(&mut LibraryPage, &str, &mut Window, &mut App)| {
            let id = id.clone();
            page_handler(&self.this, move |page, window, cx| f(page, &id, window, cx))
        };
        let menu = ContextMenu {
            key: "library-collection".into(),
            items: vec![
                ContextMenuItem::new("rename", "Rename collection")
                    .icon("pencil-simple", 24.)
                    .restore_focus_on_close(false)
                    .on_select(with_id(|page, id, window, cx| {
                        page.open_name(Some(id.to_string()), None, window, cx)
                    })),
                ContextMenuItem::new("delete", "Delete collection")
                    .icon("trash", 24.)
                    .danger(true)
                    .restore_focus_on_close(false)
                    .on_select(with_id(|page, id, _, _| page.ask_to_delete(id))),
            ],
            position: (area.w / 2. + MENU_X, area.h * MENU_Y),
            on_close: page_handler(&self.this, |page, _, _| page.shelf.menu = None),
            restore_focus_id: Some(super::card_id(&id)),
        }
        .render_large(window);
        layer_portal(menu);
    }

    fn ask_to_delete(&mut self, id: &str) {
        let Some(name) = self.collection_name(id) else {
            return;
        };
        let dialog = &mut self.shelf.delete;
        dialog.id = id.to_string();
        dialog.name = name;
        dialog.motion = ModalMotion::new();
        dialog.motion.set_visible(true, Instant::now());
    }

    pub(super) fn render_delete_dialog(&mut self, window: &mut Window) {
        let close = page_handler(&self.this, |page, window, _| {
            page.shelf.delete.close();
            let id = page.shelf.delete.id.clone();
            page.shelf.focus_card(&id, window);
        });
        let confirm = page_handler(&self.this, |page, _, _| page.delete_collection());
        let busy = self.shelf.busy;
        let rows = Rows::new([vec![DELETE_CANCEL, DELETE_CONFIRM]]);
        let text = crate::app::tr_with(
            "big_picture.library_delete_collection",
            &[("collectionName", self.shelf.delete.name.clone().into())],
        );
        let cancel = close.clone();
        TvDialog {
            layer_id: DELETE_LAYER,
            title: exact("Delete collection?"),
            initial_focus: DELETE_CANCEL.into(),
            back_label: "Cancel",
            on_close: close,
            busy,
            narrow: true,
            rows,
            footer: vec![
                TvButton::new(DELETE_CANCEL, exact("Cancel"))
                    .disabled(busy)
                    .on_click(cancel),
                TvButton::new(DELETE_CONFIRM, exact("Delete collection"))
                    .icon("trash")
                    .loading(busy)
                    .on_click(confirm),
            ],
        }
        .render(&self.shelf.delete.motion, window, |sizes, _, _| {
            vec![paragraph(text, sizes)]
        });
    }

    fn delete_collection(&mut self) {
        if self.shelf.busy {
            return;
        }
        self.shelf.busy = true;
        let id = self.shelf.delete.id.clone();
        let library = crate::app::library();
        let custom = service::custom_games_in(&id, library.iter().flat_map(|g| g.members.iter()));
        let (api, db) = (crate::app::api(), crate::app::db());
        crate::ui_thread::spawn(
            "bp-delete-collection",
            {
                let id = id.clone();
                move || service::delete(&api, &db, &id, &custom)
            },
            move |result, cx| {
                match &result {
                    Ok(()) => {
                        note(cx, "Collection deleted");
                        crate::shell::on_collection_deleted(id.clone(), cx);
                    }
                    Err(error) => {
                        log::error!("Failed to delete the collection: {error}");
                        failure(cx, "Failed to delete collection");
                    }
                }
                let deleted = result.is_ok();
                with_page(cx, move |page, window, _| {
                    page.shelf.busy = false;
                    page.shelf.delete.close();
                    if !deleted {
                        page.shelf.focus_card(&id, window);
                        return;
                    }
                    page.focus_after_delete(&id, window);
                    page.collections.remove(&id);
                    page.data_key.clear();
                    page.shelf.event = Some(Event::Deleted(id.clone()));
                    // the library behind it showed it
                    if page.tab == id {
                        page.set_tab("all");
                        page.shelf.opened = None;
                        page.shelf
                            .set_back_to(super::ids::FILTERS_COLLECTIONS_BUTTON_ID.into());
                    }
                });
                reload(cx);
            },
        );
    }

    /// Creates or renames. An error of the name goes back to its screen.
    pub(super) fn save_name(
        &mut self,
        id: Option<String>,
        game: Option<String>,
        name: String,
        cx: &mut App,
    ) {
        if self.shelf.busy {
            return;
        }
        if id.is_none() && self.collections.sorted().len() >= MAX_COLLECTIONS {
            failure(cx, "Collection limit reached");
            return;
        }
        self.shelf.busy = true;
        let api = crate::app::api();
        let renames = id.is_some();
        crate::ui_thread::spawn(
            "bp-save-collection",
            {
                let (id, name) = (id.clone(), name.clone());
                move || match id {
                    Some(id) => service::rename(&api, &id, &name).map(|()| id),
                    None => service::create(&api, &name),
                }
            },
            move |result, cx| {
                let refusal = result.as_ref().err().and_then(service::refusal);
                match (&result, refusal) {
                    (Ok(_), _) => note(
                        cx,
                        if renames {
                            "Collection renamed"
                        } else {
                            "Collection created"
                        },
                    ),
                    // said under the name
                    (_, Some(Refusal::NameTaken | Refusal::NameRequired)) => {}
                    (_, Some(Refusal::LimitReached)) => failure(cx, "Collection limit reached"),
                    (Err(error), None) => {
                        log::error!("Failed to save the collection: {error}");
                        failure(
                            cx,
                            if renames {
                                "Failed to rename collection"
                            } else {
                                "Failed to create collection"
                            },
                        );
                    }
                }
                with_page(cx, move |page, window, cx| {
                    page.shelf.busy = false;
                    match (result, refusal) {
                        (Ok(id), _) => {
                            page.shelf.name.close_now(window);
                            page.collections.put(&id, &name);
                            page.data_key.clear();
                            if !renames {
                                page.shelf.event = Some(Event::Created(id.clone()));
                                if let Some(game) = &game {
                                    page.toggle_member(game, &id);
                                }
                            }
                            page.shelf.focus_card(&id, window);
                            reload(cx);
                        }
                        (_, Some(Refusal::NameTaken)) => {
                            page.shelf.name.refuse("Collection name already in use")
                        }
                        (_, Some(Refusal::NameRequired)) => {
                            page.shelf.name.refuse("Collection name is required")
                        }
                        _ => {}
                    }
                });
            },
        );
    }

    /// Adds the game to a collection, or takes it out.
    pub(super) fn toggle_member(&mut self, game: &str, collection: &str) {
        if self.shelf.busy {
            return;
        }
        let Some(row) = self.data.row(game).cloned() else {
            return;
        };
        let mut ids = row.game.collection_ids();
        let inside = ids.iter().any(|id| id == collection);
        if inside {
            ids.retain(|id| id != collection);
        } else {
            ids.push(collection.to_string());
        }
        self.shelf.busy = true;
        let members = members(&row);
        let (db, api) = (crate::app::db(), crate::app::api());
        crate::ui_thread::spawn(
            "bp-assign-collections",
            move || {
                members.iter().try_for_each(|(shop, object_id)| {
                    library_actions::assign_collections(&db, &api, shop, object_id, &ids)
                        .map_err(|error| error.to_string())
                })
            },
            move |result, cx| {
                if let Err(error) = &result {
                    log::error!("Failed to update the game's collections: {error}");
                    failure(cx, "Failed to update collection");
                }
                with_page(cx, move |page, _, _| {
                    page.shelf.busy = false;
                    page.shelf.dropping = result.is_ok();
                });
                crate::shell::reload_library(cx);
                crate::big_picture::library::reload(cx);
            },
        );
    }

    /// Conceals the game, or shows it in the library again.
    pub(in super::super) fn toggle_concealed(&mut self, game: &LibraryGame) {
        let Some(row) = self.data.row(game.id()).cloned() else {
            return;
        };
        let conceal = !self.is_concealed(game.id());
        let members = members(&row);
        let title = game.title().to_string();
        let image = game.str("iconUrl").map(str::to_string);
        let (db, api) = (crate::app::db(), crate::app::api());
        crate::ui_thread::spawn(
            "bp-conceal",
            move || {
                members.iter().try_for_each(|(shop, object_id)| {
                    library_actions::set_visibility(
                        &db,
                        &api,
                        shop,
                        object_id,
                        Visibility::Concealed,
                        conceal,
                    )
                    .map(|_| ())
                    .map_err(|error| error.to_string())
                })
            },
            move |result, cx| {
                match result {
                    Ok(()) => {
                        let key = if conceal {
                            "big_picture.library_game_concealed"
                        } else {
                            "big_picture.library_game_revealed"
                        };
                        let message = crate::app::tr_with(key, &[("game", title.into())]);
                        toast::show_success(
                            "Game visibility updated",
                            ToastOptions {
                                message: Some(message.to_string()),
                                image_url: image,
                                ..Default::default()
                            },
                            cx,
                        );
                    }
                    Err(error) => {
                        log::error!("Failed to update the game's visibility: {error}");
                        failure(cx, "Could not update game visibility");
                    }
                }
                crate::shell::reload_library(cx);
                crate::big_picture::library::reload(cx);
            },
        );
    }

    pub(in super::super) fn is_concealed(&self, game: &str) -> bool {
        self.data.concealed.iter().any(|row| row.game.id() == game)
    }
}

/// The hints under the name screen and its buttons.
pub(super) fn name_hints(
    typing: bool,
    on_field: bool,
    sizes: &crate::big_picture::components::tv_dialog::Sizes,
) -> gpui::AnyElement {
    let list = if typing {
        vec![Hint::new(Pad::Back, "Hide keyboard")]
    } else {
        vec![
            Hint::new(Pad::Confirm, if on_field { "Type" } else { "Select" }),
            Hint::new(Pad::Back, "Cancel"),
        ]
    };
    hints(list, sizes)
}
