//! The collection modals and menu: create (from the library's menu and the
//! game menu), and the collection context menu's rename and delete.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, SharedString, Window};
use hydra_core::api::{ApiError, Options};
use hydra_core::library_actions;
use serde_json::{Value, json};

use super::collections::{entity, load};
use crate::app::{self, tr, tr_with};
use crate::components::context_menu::{self, Item};
use crate::components::modal::{self, Confirm};
use crate::components::{prompt, toast};
use crate::ui_thread;

thread_local! {
    /// A rename or delete is running (the menu's rows go quiet).
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// The collection menu or one of its modals is up.
    static MENU_OR_MODAL: Cell<bool> = const { Cell::new(false) };
    /// One of its modals is up (the menu closing leaves the flag alone).
    static MODAL_UP: Cell<bool> = const { Cell::new(false) };
}

/// Hears when the collection menu or its modals open and close.
pub type OnChange = Rc<dyn Fn(bool, &mut App)>;

pub fn menu_or_modal_open() -> bool {
    MENU_OR_MODAL.with(Cell::get)
}

fn set_menu_or_modal(open: bool, on_change: &Option<OnChange>, cx: &mut App) {
    MENU_OR_MODAL.with(|m| m.set(open));
    if let Some(on_change) = on_change {
        on_change(open, cx);
    }
}

fn names(cx: &App) -> Vec<(String, String)> {
    entity(cx)
        .map(|e| e.read(cx).items.clone())
        .unwrap_or_default()
}

/// The API's `message` code, when it sent one.
fn api_message(error: &ApiError) -> Option<String> {
    match error {
        ApiError::Status {
            body: Some(body), ..
        } => body
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

/// The server's name errors in words, else `fallback`.
fn error_message(error: &ApiError, fallback: &str) -> SharedString {
    let text = error.to_string() + &api_message(error).unwrap_or_default();
    if text.contains("game/collection-name-already-in-use") {
        return tr("sidebar.collection_name_already_in_use");
    }
    if text.contains("game/collection-name-required") {
        return tr("sidebar.collection_name_required");
    }
    tr(fallback)
}

/// The server refused the name (taken or empty): the user picks another.
fn name_refused(error: &ApiError) -> bool {
    let text = error.to_string() + &api_message(error).unwrap_or_default();
    text.contains("game/collection-name-already-in-use")
        || text.contains("game/collection-name-required")
}

fn auth() -> Options {
    Options {
        needs_auth: true,
        ..Default::default()
    }
}

/// The create-collection modal; `on_created` gets the new collection's id.
pub fn create_collection_modal(on_created: Option<Rc<dyn Fn(String, &mut App)>>, cx: &mut App) {
    if !app::api().is_logged_in() {
        crate::services::auth::sign_in(cx);
        return;
    }
    prompt::show(
        prompt::Prompt {
            title: tr("sidebar.create_collection"),
            description: Some(tr("sidebar.create_collection_description")),
            body: None,
            label: tr("sidebar.collection_name"),
            placeholder: tr("sidebar.collection_name_placeholder"),
            text: String::new(),
            confirm_label: tr("sidebar.create"),
            confirm_icon: None,
            cancel_label: tr("sidebar.cancel"),
            max_len: Some(60),
            needs_text: true,
            // Create needs a name; Enter doesn't submit
            submit_on_enter: false,
            on_submit: Rc::new(move |name, _, cx| create(name, on_created.clone(), cx)),
        },
        cx,
    );
}

/// Validate, POST /profile/games/collections, toast.
fn create(name: String, on_created: Option<Rc<dyn Fn(String, &mut App)>>, cx: &mut App) {
    let name = name.trim().to_string();
    if name.is_empty() {
        prompt::set_error(tr("sidebar.collection_name_required"), cx);
        return;
    }
    let normalized = name.to_lowercase();
    if names(cx)
        .iter()
        .any(|(_, n)| n.trim().to_lowercase() == normalized)
    {
        prompt::set_error(tr("sidebar.collection_name_already_in_use"), cx);
        return;
    }
    prompt::set_busy(true, tr("sidebar.creating_collection"), cx);
    let api = app::api();
    // on_created isn't Send: the reply comes back through spawn_local
    ui_thread::spawn_local(
        cx,
        move || {
            api.post(
                "/profile/games/collections",
                &json!({ "name": name }),
                auth(),
            )
        },
        move |result, cx| {
            prompt::set_busy(false, tr("sidebar.create"), cx);
            match result {
                Ok(collection) => {
                    toast::success(tr("sidebar.collection_created"), cx);
                    let id = collection
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    load(cx);
                    if let Some(created) = on_created {
                        created(id, cx);
                    }
                    prompt::close(cx);
                }
                Err(error) => match api_message(&error).as_deref() {
                    Some("game/collection-name-already-in-use") => {
                        prompt::set_error(tr("sidebar.collection_name_already_in_use"), cx)
                    }
                    Some("game/collection-name-required") => {
                        prompt::set_error(tr("sidebar.collection_name_required"), cx)
                    }
                    Some("game/collection-limit-reached") => {
                        toast::error(tr("sidebar.collection_limit_reached"), cx)
                    }
                    _ => {
                        log::error!("Failed to create collection: {error}");
                        toast::error(tr("sidebar.failed_create_collection"), cx);
                    }
                },
            }
        },
    );
}

fn menu_items() -> Vec<Item> {
    let busy = BUSY.with(Cell::get);
    vec![
        Item::new(
            "rename-collection",
            tr("library.rename_collection"),
            "pencil",
        )
        .disabled(busy),
        Item::new(
            "delete-collection",
            tr("library.delete_collection"),
            "trash",
        )
        .danger()
        .disabled(busy),
    ]
}

/// A right-click on a collection at `(x, y)` (over the game menu's submenu,
/// or the library's own collection rows).
pub fn open_context_menu(
    id: &str,
    name: &str,
    x: f32,
    y: f32,
    on_change: Option<OnChange>,
    cx: &mut App,
) {
    let (id, name) = (id.to_string(), name.to_string());
    let handler = {
        let on_change = on_change.clone();
        move |item: &str, _: &mut Window, cx: &mut App| match item {
            "rename-collection" => open_rename(&id, &name, on_change.clone(), cx),
            "delete-collection" => open_delete(&id, &name, on_change.clone(), cx),
            _ => {}
        }
    };
    set_menu_or_modal(true, &on_change, cx);
    // the menu closing clears the flag, unless an item opened a modal
    let on_close: Rc<dyn Fn(&mut Window, &mut App)> = {
        let on_change = on_change.clone();
        Rc::new(move |_, cx| {
            if !MODAL_UP.with(Cell::get) {
                set_menu_or_modal(false, &on_change, cx)
            }
        })
    };
    if context_menu::is_open(cx) {
        context_menu::show_secondary(x, y, menu_items(), handler, Some(on_close), cx);
    } else {
        context_menu::show(x, y, menu_items(), false, handler, None, cx);
        MENU_OR_MODAL.with(|m| m.set(false));
    }
}

/// The rename modal (the name field, Cancel / Rename).
fn open_rename(id: &str, name: &str, on_change: Option<OnChange>, cx: &mut App) {
    let (id, original) = (id.to_string(), name.to_string());
    MODAL_UP.with(|m| m.set(true));
    set_menu_or_modal(true, &on_change, cx);
    prompt::show(
        prompt::Prompt {
            title: tr("library.rename_collection"),
            description: Some(tr("library.rename_collection_description")),
            body: None,
            label: tr("sidebar.collection_name"),
            placeholder: tr("sidebar.collection_name_placeholder"),
            text: name.to_string(),
            confirm_label: tr("library.rename_collection"),
            confirm_icon: None,
            cancel_label: tr("sidebar.cancel"),
            max_len: Some(60),
            needs_text: true,
            submit_on_enter: false,
            on_submit: Rc::new(move |text, _, cx| rename(&id, &original, &text, cx)),
        },
        cx,
    );
    prompt::on_closed(
        move |_, cx| {
            MODAL_UP.with(|m| m.set(false));
            set_menu_or_modal(false, &on_change, cx)
        },
        cx,
    );
}

fn set_busy(busy: bool, cx: &mut App) {
    BUSY.with(|b| b.set(busy));
    if context_menu::secondary_open(cx) {
        context_menu::update_secondary(menu_items(), cx);
    }
}

/// PUT /profile/games/collections/:id { name }.
fn rename(id: &str, original: &str, text: &str, cx: &mut App) {
    if BUSY.with(Cell::get) {
        return;
    }
    let next = text.trim().to_string();
    if next.is_empty() {
        toast::error(tr("sidebar.collection_name_required"), cx);
        return;
    }
    if next == original.trim() {
        prompt::close(cx);
        return;
    }
    set_busy(true, cx);
    prompt::set_busy(true, tr("library.renaming_collection"), cx);
    let api = app::api();
    let id = id.to_string();
    ui_thread::spawn(
        "rename-collection",
        move || {
            api.put(
                &format!("/profile/games/collections/{id}"),
                &json!({ "name": next }),
                auth(),
            )
        },
        |result, cx| {
            set_busy(false, cx);
            prompt::set_busy(false, tr("library.rename_collection"), cx);
            match result {
                Ok(_) => {
                    load(cx);
                    toast::success(tr("library.collection_renamed"), cx);
                    prompt::close(cx);
                }
                Err(error) => {
                    if !name_refused(&error) {
                        log::error!("Failed to rename collection: {error}");
                    }
                    toast::error(
                        error_message(&error, "library.failed_rename_collection"),
                        cx,
                    );
                }
            }
        },
    );
}

/// The delete confirmation (primary confirm button).
fn open_delete(id: &str, name: &str, on_change: Option<OnChange>, cx: &mut App) {
    let id = id.to_string();
    MODAL_UP.with(|m| m.set(true));
    set_menu_or_modal(true, &on_change, cx);
    let description = tr_with(
        "library.delete_collection_description",
        &[("collectionName", name.to_string().into())],
    );
    modal::confirm(
        Confirm::new(
            tr("library.delete_collection_title"),
            description,
            tr("library.delete_collection"),
            tr("sidebar.cancel"),
            false,
            move |_, cx| delete(&id, cx),
        )
        // stays open until the DELETE answers
        .keep_open(),
        cx,
    );
    modal::on_closed(
        move |_, cx| {
            MODAL_UP.with(|m| m.set(false));
            set_menu_or_modal(false, &on_change, cx)
        },
        cx,
    );
}

/// DELETE it, take custom games out of it locally, leave it if it was
/// selected, reload.
fn delete(id: &str, cx: &mut App) {
    if BUSY.with(Cell::get) {
        return;
    }
    set_busy(true, cx);
    // the custom games in it, each with its other collections
    let custom: Vec<(String, Vec<String>)> = app::library()
        .iter()
        .flat_map(|g| g.members.iter())
        .filter(|m| m.shop() == "custom" && m.collection_ids().iter().any(|c| c == id))
        .map(|m| {
            (
                m.object_id().to_string(),
                m.collection_ids().into_iter().filter(|c| c != id).collect(),
            )
        })
        .collect();
    let (api, db) = (app::api(), app::db());
    let id = id.to_string();
    ui_thread::spawn(
        "delete-collection",
        {
            let id = id.clone();
            move || {
                api.delete(&format!("/profile/games/collections/{id}"), auth())
                    .and_then(|_| {
                        for (object_id, ids) in &custom {
                            library_actions::assign_collections(
                                &db, &api, "custom", object_id, ids,
                            )
                            .map_err(|error| ApiError::Network(error.to_string()))?;
                        }
                        Ok(())
                    })
            }
        },
        move |result, cx| {
            set_busy(false, cx);
            match result {
                Ok(()) => {
                    modal::finish_confirm(cx);
                    crate::shell::on_collection_deleted(id, cx);
                    load(cx);
                    crate::shell::reload_library(cx);
                    toast::success(tr("library.collection_deleted"), cx);
                }
                Err(error) => {
                    log::error!("Failed to delete collection: {error}");
                    // (the action ran once: it closes rather than offer a dead button)
                    modal::finish_confirm(cx);
                    toast::error(
                        error_message(&error, "library.failed_delete_collection"),
                        cx,
                    )
                }
            }
        },
    );
}
