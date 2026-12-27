//! The right-click menu of library cards and sidebar rows (Play / Close /
//! Download, the Collection submenu with favorites and the user's
//! collections, shortcuts, the Options submenu: pin, customize, hide,
//! conceal, folders, download options, remove from library, remove files;
//! Properties).
//!
//! Library writes run on a worker through hydra_core::library_actions, then
//! the library reloads and a toast reports the result. Customize and
//! Properties open the game page's options modal.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, Window};
use hydra_core::library::Presentation;
use hydra_core::library_actions::{self, Visibility};
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::components::context_menu::{self, Item};
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::services::{collection_modals, collections, games};
use crate::ui_thread;

const FAVORITES_COLLECTION_ID: &str = "__favorites__";

/// What the open menu shows and the state its toggles keep locally.
struct Open {
    group: Rc<Presentation>,
    favorite: bool,
    collection_ids: Vec<String>,
    hidden_from_others: bool,
    concealed: bool,
    collection_pending: Option<String>,
    visibility_pending: bool,
    /// The library's selected collection (closing rules when a game leaves it).
    selected_collection: Option<String>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// The shortcuts being made, by game id: set when the item is picked,
    /// cleared by the shortcut services' done signal. They outlive the
    /// menu's closing: a sidebar row's menu shows them until the work is
    /// done.
    static CREATING_SHORTCUT: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static CREATING_STEAM_SHORTCUT: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn creating(set: &'static std::thread::LocalKey<RefCell<HashSet<String>>>, id: &str) -> bool {
    set.with(|s| s.borrow().contains(id))
}

/// A shortcut item is picked: its flag goes up (false when that shortcut is
/// already being made), and the open menu follows.
fn begin_creating(
    set: &'static std::thread::LocalKey<RefCell<HashSet<String>>>,
    id: &str,
    cx: &mut App,
) -> bool {
    let added = set.with(|s| s.borrow_mut().insert(id.to_string()));
    if added {
        refresh(cx);
    }
    added
}

/// The work is done: the flag goes down and the open menu follows.
fn end_creating(
    set: &'static std::thread::LocalKey<RefCell<HashSet<String>>>,
    id: &str,
    cx: &mut App,
) {
    if set.with(|s| s.borrow_mut().remove(id)) {
        refresh(cx);
    }
}

/// Make the desktop (and Start Menu) shortcut, or the Steam one, with the
/// item disabled until the service says it is done.
fn create_shortcut(steam: bool, shop: &str, object_id: &str, id: &str, cx: &mut App) {
    let set = if steam {
        &CREATING_STEAM_SHORTCUT
    } else {
        &CREATING_SHORTCUT
    };
    if !begin_creating(set, id, cx) {
        return;
    }
    let id = id.to_string();
    let done = move |cx: &mut App| end_creating(set, &id, cx);
    if steam {
        crate::services::steam_shortcuts::create_with_toast(shop, object_id, done, cx);
    } else {
        crate::services::game_shortcuts::create_all_with_toast(shop, object_id, done, cx);
    }
}

fn with_open<R>(f: impl FnOnce(&mut Open) -> R) -> Option<R> {
    OPEN.with(|o| o.borrow_mut().as_mut().map(f))
}

/// An executable path, or a classics game with discs.
fn can_play(group: &Presentation) -> bool {
    let game = &group.game;
    game.executable_path().is_some_and(|p| !p.is_empty())
        || (game.shop() == "launchbox"
            && game
                .get("discs")
                .and_then(Value::as_array)
                .is_some_and(|d| !d.is_empty()))
}

/// Remove files' Hydra target: the member with a download folder.
fn remove_files_target(group: &Presentation) -> Option<(String, String)> {
    group.members.iter().find_map(|m| {
        m.download()
            .and_then(|d| d.get("downloadPath"))
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(|_| (m.shop().to_string(), m.object_id().to_string()))
    })
}

/// Remove files' Steam target: no member has a download, and the group's
/// Steam import has its executable in its Steam install. `Err(())` while
/// that check runs.
fn steam_uninstall_target(group: &Presentation) -> Result<Option<(String, String)>, ()> {
    if group.members.iter().any(|m| m.download().is_some()) {
        return Ok(None);
    }
    let Some(steam) = group
        .members
        .iter()
        .filter(|m| !m.flag("isDeleted"))
        .find(|m| m.shop() == "steam" && m.flag("hasActiveSteamImport"))
    else {
        return Ok(None);
    };
    if steam.executable_path().is_none_or(str::is_empty)
        || !hydra_core::steam_apps::is_valid_app_id(steam.object_id())
    {
        return Ok(None);
    }
    match super::steam_executable_check::is_steam_library_executable(&steam.0) {
        Some(true) => Ok(Some((
            steam.object_id().to_string(),
            steam.title().to_string(),
        ))),
        Some(false) => Ok(None),
        None => Err(()),
    }
}

/// The open menu's items again (a Steam executable check landed).
pub(crate) fn refresh_open(cx: &mut App) {
    refresh(cx);
}

fn items(open: &Open, cx: &App) -> Vec<Item> {
    let group = &open.group;
    let game = &group.game;
    let signed_in = app::api().is_logged_in();
    let has_executable = game.executable_path().is_some_and(|p| !p.is_empty());
    let collections_state = collections::entity(cx)
        .map(|e| e.read(cx).clone())
        .unwrap_or_default();
    let running = games::is_running(game.id(), cx);
    let downloading = group
        .members
        .iter()
        .any(hydra_core::library::is_downloading);
    // the game being deleted / its download (`downloadGameId`) being deleted
    let deleting = super::deleting::is_deleting(game.id());
    let download_deleting = game
        .str("downloadGameId")
        .is_some_and(super::deleting::is_deleting)
        || deleting;
    let playable = can_play(group);

    let mut collection_items = vec![
        Item::new(
            "favorite",
            tr("sidebar.favorites"),
            if open.favorite { "heart-fill" } else { "heart" },
        )
        .keep_open()
        .disabled(deleting),
    ];
    for (id, name) in &collections_state.items {
        collection_items.push(
            Item::new(
                format!("collection-{id}"),
                name.clone(),
                if open.collection_ids.contains(id) {
                    "folder-fill"
                } else {
                    "folder"
                },
            )
            .keep_open()
            .disabled(deleting),
        );
    }
    collection_items.push(
        Item::new(
            "collection-create",
            tr("game_details.create_collection"),
            "plus",
        )
        .separator(!collections_state.items.is_empty())
        .keep_open()
        .disabled(deleting || open.collection_pending.is_some()),
    );
    let collection_submenu = if collections_state.loading {
        vec![Item::new("collection-loading", tr("game_details.loading"), "").disabled(true)]
    } else {
        collection_items
    };

    let mut list = vec![
        Item::new(
            "play",
            if running {
                tr("game_details.close")
            } else if playable {
                tr("game_details.play")
            } else {
                tr("game_details.download")
            },
            if running {
                "x"
            } else if playable {
                "play"
            } else {
                "download"
            },
        )
        .disabled(deleting || (!playable && !running && (download_deleting || downloading))),
        Item::new("collection", tr("game_details.collection"), "folder")
            .disabled(deleting || open.collection_pending.is_some())
            .submenu(collection_submenu),
    ];
    if has_executable {
        list.push(
            Item::new(
                "shortcuts",
                tr("game_details.create_shortcut_simple"),
                "link",
            )
            .disabled(deleting)
            .submenu(vec![
                Item::new(
                    "desktop-shortcut",
                    tr("game_details.create_shortcut_simple"),
                    "link",
                )
                .disabled(deleting || creating(&CREATING_SHORTCUT, game.id())),
                Item::new(
                    "steam-shortcut",
                    tr("game_details.create_steam_shortcut"),
                    "steam",
                )
                .disabled(deleting || creating(&CREATING_STEAM_SHORTCUT, game.id())),
            ]),
        );
    }
    let pinned = game.flag("isPinned");
    let mut manage = vec![
        Item::new(
            "pin-game",
            if pinned {
                tr("game_details.unpin_game")
            } else {
                tr("game_details.pin_game")
            },
            if pinned { "pin-slash" } else { "pin" },
        )
        .disabled(deleting),
        Item::new("customize", tr("game_details.customize_game"), "image").disabled(deleting),
    ];
    if game.shop() != "custom" || (signed_in && super::library_sync::has_active_subscription()) {
        manage.push(
            Item::new(
                "hide-game",
                if open.hidden_from_others {
                    tr("game_details.unhide_game")
                } else {
                    tr("game_details.hide_game")
                },
                "eye-closed",
            )
            .keep_open()
            .disabled(deleting || open.visibility_pending || !signed_in),
        );
    }
    manage.push(
        Item::new(
            "conceal-game",
            if open.concealed {
                tr("game_details.reveal_game")
            } else {
                tr("game_details.conceal_game")
            },
            "lock",
        )
        .keep_open()
        .disabled(deleting || open.visibility_pending || !signed_in),
    );
    // a PS4 game with an extracted folder takes an update
    if game.shop() == "launchbox"
        && crate::services::ps4_pkg::has_game_folder(
            game.shop(),
            game.object_id(),
            &crate::services::ps4_pkg::disc_key(&game.0),
        ) == Some(true)
    {
        let picking = crate::services::ps4_pkg::is_picking(
            game.shop(),
            game.object_id(),
            hydra_emulators::ps4_pkg::actions::Accept::Update,
        );
        manage.push(
            Item::new(
                "apply-ps4-update",
                tr("game_details.apply_ps4_update"),
                "sync",
            )
            .disabled(deleting || picking),
        );
        let picking_dlc = crate::services::ps4_pkg::is_picking(
            game.shop(),
            game.object_id(),
            hydra_emulators::ps4_pkg::actions::Accept::Dlc,
        );
        if crate::services::ps4_pkg::has_emulator_game_folder(
            game.shop(),
            game.object_id(),
            &crate::services::ps4_pkg::disc_key(&game.0),
        ) == Some(true)
        {
            manage.push(
                Item::new(
                    "apply-ps4-dlc",
                    tr("game_details.apply_ps4_dlc"),
                    "package-plus",
                )
                .disabled(deleting || picking_dlc),
            );
        }
    }
    if has_executable {
        manage.push(
            Item::new("open-folder", tr("game_details.open_folder"), "folder").disabled(deleting),
        );
        manage.push(
            Item::new(
                "download-options",
                tr("game_details.open_download_options"),
                "download",
            )
            .disabled(deleting || download_deleting || downloading),
        );
    }
    let download_path = group.members.iter().find_map(|m| {
        m.download()
            .and_then(|d| d.get("downloadPath"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    if download_path.is_some() {
        manage.push(
            Item::new(
                "download-location",
                tr("game_details.open_download_location"),
                "folder",
            )
            .disabled(deleting || download_deleting),
        );
    }
    manage.push(
        Item::new(
            "remove-library",
            tr("game_details.remove_from_library"),
            "x",
        )
        .danger()
        .keep_open()
        .disabled(deleting),
    );
    // Remove files: the Hydra download, else the Steam uninstall
    // (probed only without a Hydra target)
    let hydra_available = remove_files_target(group).is_some() || download_path.is_some();
    // the Hydra target's own removal
    let remove_target_deleting = remove_files_target(group)
        .is_some_and(|(shop, id)| super::deleting::is_deleting(&format!("{shop}:{id}")));
    let steam = if hydra_available {
        Ok(None)
    } else {
        steam_uninstall_target(group)
    };
    let steam_pending = steam.is_err();
    if hydra_available || steam_pending || matches!(steam, Ok(Some(_))) {
        manage.push(
            Item::new("remove-files", tr("game_details.remove_files"), "trash")
                .danger()
                .keep_open()
                .disabled(
                    deleting
                        || download_deleting
                        || remove_target_deleting
                        || downloading
                        || (!hydra_available && steam_pending),
                ),
        );
    }
    list.push(
        Item::new("manage", tr("game_details.options"), "gear")
            .disabled(deleting)
            .submenu(manage),
    );
    list.push(
        Item::new("properties", tr("game_details.properties"), "pencil")
            .separator(true)
            .disabled(deleting),
    );
    list
}

fn refresh(cx: &mut App) {
    if !context_menu::is_open(cx) {
        return;
    }
    let items = OPEN.with(|o| o.borrow().as_ref().map(|open| items(open, cx)));
    if let Some(items) = items {
        context_menu::update(items, cx);
    }
}

/// Collections changed (loaded, created, renamed): the open menu follows.
pub fn init(cx: &mut App) {
    if let Some(entity) = collections::entity(cx) {
        cx.observe(&entity, |_, cx| refresh(cx)).detach();
    }
}

/// Right-click on a library game at `(x, y)`.
pub fn show(
    group: Rc<Presentation>,
    x: f32,
    y: f32,
    selected_collection: Option<String>,
    cx: &mut App,
) {
    super::analytics::pressed("game_menu");
    let game = &group.game;
    let open = Open {
        favorite: game.flag("favorite"),
        collection_ids: game.collection_ids(),
        hidden_from_others: game.flag("isHiddenFromOthers"),
        concealed: game.flag("isConcealed"),
        collection_pending: None,
        visibility_pending: false,
        selected_collection,
        group: group.clone(),
    };
    // the PS4 game folder is asked for on every open
    crate::services::ps4_pkg::ask_game_folder(
        game.shop(),
        game.object_id(),
        &crate::services::ps4_pkg::disc_key(&game.0),
        true,
    );
    let list = items(&open, cx);
    let plain_danger = !game.executable_path().is_some_and(|p| !p.is_empty());
    OPEN.with(|o| *o.borrow_mut() = Some(open));
    // right-click on the Collection submenu's collections
    let secondary: context_menu::OnSecondary =
        Rc::new(|id: &str, x: f32, y: f32, _: &mut Window, cx: &mut App| {
            let Some(collection) = id.strip_prefix("collection-") else {
                return;
            };
            if collection == "create" || collection == "loading" {
                return;
            }
            let name = collections::entity(cx).and_then(|e| {
                e.read(cx)
                    .items
                    .iter()
                    .find(|(c, _)| c == collection)
                    .map(|(_, n)| n.clone())
            });
            if let Some(name) = name {
                // the "collection" submenu stays open while that menu or its modals are up
                let on_change: collection_modals::OnChange = Rc::new(|open: bool, cx: &mut App| {
                    context_menu::force_submenu(if open { "collection" } else { "" }, cx);
                });
                collection_modals::open_context_menu(collection, &name, x, y, Some(on_change), cx);
            }
        });
    context_menu::show(x, y, list, plain_danger, activated, Some(secondary), cx);
    // collections load whenever the menu opens
    if app::api().is_logged_in() {
        collections::load(cx);
    }
}

/// HYDRA_DEV_GAME_MENU=<shop:objectId>[|<submenu>]: that library game's
/// menu at (420, 300), with that submenu held open (`manage` is Options),
/// for captures (the scripts only left-click). `dropdown`: a sample
/// dropdown menu with a danger item (components::dropdown's tones).
fn dev_menu(cx: &mut App) {
    let Ok(spec) = std::env::var("HYDRA_DEV_GAME_MENU") else {
        return;
    };
    if spec == "dropdown" {
        use crate::components::dropdown;
        let anchor = gpui::Bounds::new(
            gpui::point(gpui::px(420.), gpui::px(260.)),
            gpui::size(gpui::px(120.), gpui::px(36.)),
        );
        dropdown::show(
            vec![
                dropdown::Item::new("open", tr("game_details.open_folder"), "file-directory"),
                dropdown::Item::new("update", tr("game_details.apply_ps4_update"), "sync-16"),
                dropdown::Item::new("uninstall", tr("recompilation.uninstall"), "trash-16")
                    .danger(),
            ],
            anchor,
            dropdown::Align::Start,
            |_, _, _| {},
            cx,
        );
        return;
    }
    let (id, submenu) = match spec.split_once('|') {
        Some((id, submenu)) => (id.to_string(), Some(submenu.to_string())),
        None => (spec, None),
    };
    let db = app::db();
    ui_thread::spawn(
        "dev-game-menu",
        move || crate::data::load(&db),
        move |loaded, cx| {
            let Some(group) = loaded.groups.into_iter().find(|g| g.game.id() == id) else {
                log::warn!("HYDRA_DEV_GAME_MENU: no library game {id}");
                return;
            };
            show(Rc::new(group), 420., 300., None, cx);
            if let Some(submenu) = submenu {
                context_menu::force_submenu(&submenu, cx);
            }
        },
    );
}

/// HYDRA_DEV_GAME_MENU_SHORTCUT=<shop:objectId | auto>: that library game's
/// menu (auto: the first game with an executable) at (420, 300) with Create
/// shortcut's submenu open, both of its items picked (disabled while their
/// shortcuts are made, the work held back 3s so a shot sees it), then the
/// services' done signal enables them again. Runs
/// only with HYDRA_SHORTCUTS_PATH and HYDRA_STEAM_PATH set (fixture folders:
/// nothing lands on the real desktop or in the real Steam).
pub fn dev_shortcut(cx: &mut App) {
    dev_menu(cx);
    let Ok(id) = std::env::var("HYDRA_DEV_GAME_MENU_SHORTCUT") else {
        return;
    };
    let fixture = |var: &str| std::env::var_os(var).is_some_and(|v| !v.is_empty());
    if !fixture("HYDRA_SHORTCUTS_PATH") || !fixture("HYDRA_STEAM_PATH") {
        log::warn!(
            "HYDRA_DEV_GAME_MENU_SHORTCUT needs HYDRA_SHORTCUTS_PATH and HYDRA_STEAM_PATH (fixture folders)"
        );
        return;
    }
    let db = app::db();
    ui_thread::spawn(
        "dev-game-menu-shortcut",
        move || crate::data::load(&db),
        move |loaded, cx| {
            let has_executable =
                |g: &Presentation| g.game.executable_path().is_some_and(|p| !p.is_empty());
            // "auto": the first game with an executable
            let Some(group) = loaded
                .groups
                .into_iter()
                .find(|g| has_executable(g) && (id == "auto" || g.game.id() == id))
            else {
                log::warn!("HYDRA_DEV_GAME_MENU_SHORTCUT: no library game {id} with an executable");
                return;
            };
            let id = group.game.id().to_string();
            let (shop, object_id) = (
                group.game.shop().to_string(),
                group.game.object_id().to_string(),
            );
            show(Rc::new(group), 420., 300., None, cx);
            context_menu::force_submenu("shortcuts", cx);
            begin_creating(&CREATING_SHORTCUT, &id, cx);
            begin_creating(&CREATING_STEAM_SHORTCUT, &id, cx);
            log::info!("HYDRA_DEV_GAME_MENU_SHORTCUT: making {id}'s shortcuts in 3s");
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(3))
                    .await;
                let _ = cx.update(|cx| {
                    for (steam, set) in [
                        (false, &CREATING_SHORTCUT),
                        (true, &CREATING_STEAM_SHORTCUT),
                    ] {
                        let id = id.clone();
                        let done = move |cx: &mut App| {
                            log::info!(
                                "HYDRA_DEV_GAME_MENU_SHORTCUT: {} shortcut done",
                                if steam { "Steam" } else { "desktop" }
                            );
                            end_creating(set, &id, cx)
                        };
                        if steam {
                            crate::services::steam_shortcuts::create_with_toast(
                                &shop, &object_id, done, cx,
                            );
                        } else {
                            crate::services::game_shortcuts::create_all_with_toast(
                                &shop, &object_id, done, cx,
                            );
                        }
                    }
                });
            })
            .detach();
        },
    );
}

/// Run `action` for every member on a worker.
fn run_for_members(
    group: &Presentation,
    action: impl Fn(
        &hydra_db::Db,
        &hydra_core::api::HydraApi,
        &str,
        &str,
    ) -> Result<(), library_actions::ActionError>
    + Send
    + 'static,
    done: impl FnOnce(Result<(), String>, &mut App) + 'static,
    cx: &mut App,
) {
    let (db, api) = (app::db(), app::api());
    let members: Vec<(String, String)> = group
        .members
        .iter()
        .map(|m| (m.shop().to_string(), m.object_id().to_string()))
        .collect();
    ui_thread::spawn_local(
        cx,
        move || {
            for (shop, object_id) in &members {
                action(&db, &api, shop, object_id).map_err(|e| e.to_string())?;
            }
            Ok(())
        },
        done,
    );
}

fn activated(id: &str, window: &mut Window, cx: &mut App) {
    let Some(group) = with_open(|o| o.group.clone()) else {
        return;
    };
    let game = &group.game;
    let route = crate::nav::GameRoute {
        shop: group.catalogue_shop.clone(),
        object_id: group.catalogue_object_id.clone(),
        title: game.title().to_string(),
    };
    match id {
        "play" => {
            if games::is_running(game.id(), cx) {
                games::close(game.shop(), game.object_id());
            } else if can_play(&group) {
                // classics launch through their emulator
                games::play(game.shop(), game.object_id(), cx);
            } else {
                // the game page with the repacks modal
                crate::game::open_page_with(route, crate::game::PageModal::Repacks, cx);
            }
        }
        "favorite" => toggle_favorite(cx),
        "collection-create" => {
            if !app::api().is_logged_in() {
                crate::services::auth::sign_in(cx);
                return;
            }
            // once created, the game goes into the new collection right away
            context_menu::force_submenu("collection", cx);
            collection_modals::create_collection_modal(
                Some(Rc::new(|id: String, cx: &mut App| {
                    context_menu::force_submenu("", cx);
                    toggle_collection(id, cx);
                })),
                cx,
            );
            // cancelled too: the submenu stops being forced open
            crate::components::prompt::on_closed(|_, cx| context_menu::force_submenu("", cx), cx);
        }
        id if id.starts_with("collection-") => {
            toggle_collection(id.trim_start_matches("collection-").to_string(), cx)
        }
        "pin-game" => {
            let pin = !game.flag("isPinned");
            run_for_members(
                &group,
                move |db, api, shop, object_id| {
                    library_actions::set_pinned(db, api, shop, object_id, pin)
                },
                move |result, cx| {
                    match result {
                        Ok(()) => toast::success(
                            tr(if pin {
                                "game_details.game_added_to_pinned"
                            } else {
                                "game_details.game_removed_from_pinned"
                            }),
                            cx,
                        ),
                        Err(error) => {
                            log::error!("Failed to toggle pin: {error}");
                            toast::error(tr("game_details.failed_update_pinned"), cx);
                        }
                    }
                    crate::shell::reload_library(cx);
                },
                cx,
            );
        }
        "hide-game" => {
            let value = !with_open(|o| o.hidden_from_others).unwrap_or(false);
            set_visibility(Visibility::HiddenFromOthers, value, cx);
        }
        "conceal-game" => {
            let value = !with_open(|o| o.concealed).unwrap_or(false);
            set_visibility(Visibility::Concealed, value, cx);
        }
        "apply-ps4-update" => crate::services::ps4_pkg::pick(
            game.shop(),
            game.object_id(),
            hydra_emulators::ps4_pkg::actions::Accept::Update,
            |_| {},
            None,
            cx,
        ),
        "apply-ps4-dlc" => crate::services::ps4_pkg::pick(
            game.shop(),
            game.object_id(),
            hydra_emulators::ps4_pkg::actions::Accept::Dlc,
            |_| {},
            None,
            cx,
        ),
        "open-folder" => {
            if let Some(exe) = game.executable_path() {
                crate::game::options::reveal(std::path::Path::new(exe));
            }
        }
        "download-options" => {
            crate::game::open_page_with(route, crate::game::PageModal::Repacks, cx)
        }
        "download-location" => {
            // the download member's folder, selected
            let download = group.members.iter().find_map(|m| {
                let d = m.download()?;
                let folder = d.get("folderName").and_then(Value::as_str)?;
                let base = d.get("downloadPath").and_then(Value::as_str)?;
                (!folder.is_empty() && !base.is_empty())
                    .then(|| std::path::Path::new(base).join(folder))
            });
            if let Some(path) = download {
                crate::game::options::reveal(&path);
            }
        }
        "remove-files" => {
            let Some((shop, object_id)) = remove_files_target(&group) else {
                // the Steam uninstall confirmation, then the uninstall
                if let Ok(Some((app_id, title))) = steam_uninstall_target(&group) {
                    context_menu::force_submenu("manage", cx);
                    let (shop, object_id) = (
                        group.game.shop().to_string(),
                        group.game.object_id().to_string(),
                    );
                    let mut confirm = Confirm::new(
                        tr("game_details.steam_uninstall_title"),
                        tr_with(
                            "game_details.steam_uninstall_description",
                            &[("game", title.into())],
                        ),
                        tr("game_details.steam_uninstall_confirm"),
                        tr("game_details.cancel"),
                        true,
                        move |_, cx| {
                            context_menu::force_submenu("", cx);
                            context_menu::close(cx);
                            // the live target: the same Steam app, still Steam's
                            let live = app::find_library_game(&shop, &object_id)
                                .and_then(|g| steam_uninstall_target(&g).ok().flatten());
                            if live.as_ref().map(|(id, _)| id) != Some(&app_id) {
                                toast::error(tr("game_details.remove_files_target_changed"), cx);
                                return;
                            }
                            crate::game::option_actions::request_steam_uninstall(&app_id, cx);
                        },
                    );
                    confirm.delete_layout = true;
                    modal::confirm(confirm, cx);
                    modal::on_closed(|_, cx| context_menu::force_submenu("", cx), cx);
                }
                return;
            };
            context_menu::force_submenu("manage", cx);
            let key = format!("{shop}:{object_id}");
            let has_archive = hydra_downloads::removal::has_source_archive(&app::db(), &key);
            let mut confirm = Confirm::new(
                tr("downloads.delete_modal_title"),
                tr("downloads.delete_modal_description"),
                tr("downloads.delete"),
                tr("downloads.cancel"),
                true,
                |_, _| {},
            );
            confirm.delete_layout = true;
            confirm.checkbox = has_archive.then(|| tr("downloads.delete_source_archive"));
            confirm.on_confirm = Box::new(move |checked, _, cx| {
                remove_files(&shop, &object_id, has_archive && checked, cx)
            });
            modal::confirm(confirm, cx);
            modal::on_closed(|_, cx| context_menu::force_submenu("", cx), cx);
        }
        "remove-library" => {
            context_menu::force_submenu("manage", cx);
            let description = tr_with(
                super::custom_games::remove_description(game.shop(), game.object_id()),
                &[("game", game.title().to_string().into())],
            );
            // the description under the title
            let mut confirm = Confirm::new(
                tr("game_details.remove_from_library_title"),
                description,
                tr("game_details.remove"),
                tr("game_details.cancel"),
                true,
                |_, cx| remove_from_library(cx),
            );
            confirm.delete_layout = true;
            modal::confirm(confirm, cx);
            modal::on_closed(|_, cx| context_menu::force_submenu("", cx), cx);
        }
        // the game page's options modal: Customization / General
        "customize" | "properties" => {
            let category = if id == "customize" {
                "assets"
            } else {
                "general"
            };
            let shop = game.shop();
            let object_id = game.object_id();
            let entry = app::find_library_game(shop, object_id).filter(|entry| {
                entry
                    .members
                    .iter()
                    .any(|member| member.shop() == shop && member.object_id() == object_id)
            });
            if let Some(entry) = entry {
                let member_route = crate::nav::GameRoute {
                    shop: shop.to_string(),
                    object_id: object_id.to_string(),
                    title: game.title().to_string(),
                };
                crate::shell::open_context_game_options(member_route, entry, category, cx);
            } else {
                crate::game::open_page_with(route, crate::game::PageModal::Options(category), cx);
            }
        }
        // desktop (+ Start Menu on Windows)
        "desktop-shortcut" => create_shortcut(false, game.shop(), game.object_id(), game.id(), cx),
        "steam-shortcut" => create_shortcut(true, game.shop(), game.object_id(), game.id(), cx),
        other => log::info!("game menu: unhandled {other}"),
    }
    let _ = window;
}

/// Remove from library, after the confirmation.
fn remove_from_library(cx: &mut App) {
    context_menu::force_submenu("", cx);
    context_menu::close(cx);
    let Some(group) = with_open(|o| o.group.clone()) else {
        return;
    };
    // a member that is downloading has its download cancelled first
    for member in &group.members {
        if member.download_status() == Some("active") {
            crate::services::downloads::cancel(member.shop(), member.object_id());
        }
    }
    run_for_members(
        &group,
        |db, api, shop, object_id| library_actions::remove_from_library(db, api, shop, object_id),
        |result, cx| {
            match result {
                Ok(()) => toast::success(tr("game_details.game_removed_from_library"), cx),
                Err(error) => {
                    log::error!("Failed to remove from library: {error}");
                    toast::error(tr("game_details.failed_remove_from_library"), cx);
                }
            }
            crate::shell::reload_library(cx);
            collections::load(cx);
        },
        cx,
    );
}

/// Remove files, then the toast.
fn remove_files(shop: &str, object_id: &str, delete_archive: bool, cx: &mut App) {
    context_menu::force_submenu("", cx);
    context_menu::close(cx);
    let db = app::db();
    let key = format!("{shop}:{object_id}");
    // the target downloading or already being deleted: nothing to do
    let downloading = db
        .get_in::<serde_json::Map<String, Value>>(hydra_db::keys::DOWNLOADS, &key)
        .is_some_and(|d| hydra_downloads::layout::is_active_like(&d));
    if downloading || super::deleting::is_deleting(&key) {
        return;
    }
    super::deleting::begin(&key, cx);
    let remove = crate::services::epic::removal(&key, delete_archive);
    ui_thread::spawn(
        "remove-files",
        move || remove(&db),
        move |result, cx| {
            super::deleting::end(&key, cx);
            match result {
                Ok(()) => toast::success(tr("game_details.files_removed_success"), cx),
                Err(error) => {
                    log::error!("Failed to remove files: {error}");
                    toast::error(tr("game_details.failed_remove_files"), cx);
                }
            }
            crate::services::downloads::touch(cx);
            crate::shell::reload_library(cx);
        },
    );
}

/// Favorite or unfavorite, shown at once: services/favorites.rs writes it
/// in the background and puts the library back if the write fails.
fn toggle_favorite(cx: &mut App) {
    let Some((group, favorite, busy)) =
        with_open(|o| (o.group.clone(), o.favorite, o.collection_pending.is_some()))
    else {
        return;
    };
    if busy {
        return;
    }
    let adding = !favorite;
    // leaving the Favorites collection's view closes the menu
    let close = with_open(|o| {
        o.favorite = adding;
        !adding && o.selected_collection.as_deref() == Some(FAVORITES_COLLECTION_ID)
    })
    .unwrap_or(false);
    let members = group
        .members
        .iter()
        .map(|m| (m.shop().to_string(), m.object_id().to_string()))
        .collect();
    crate::services::favorites::set(members, adding, cx);
    if close {
        context_menu::close(cx);
    } else {
        refresh(cx);
    }
}

/// Add the game to a collection, or take it out.
fn toggle_collection(collection_id: String, cx: &mut App) {
    let Some((group, ids, busy)) = with_open(|o| {
        (
            o.group.clone(),
            o.collection_ids.clone(),
            o.collection_pending.is_some(),
        )
    }) else {
        return;
    };
    if busy {
        return;
    }
    let assigned = ids.contains(&collection_id);
    let next: Vec<String> = if assigned {
        ids.iter()
            .filter(|id| **id != collection_id)
            .cloned()
            .collect()
    } else {
        ids.iter()
            .cloned()
            .chain(std::iter::once(collection_id.clone()))
            .collect()
    };
    with_open(|o| o.collection_pending = Some(collection_id.clone()));
    refresh(cx);
    // every member gets the group's next set
    let ids_for_worker = next.clone();
    run_for_members(
        &group,
        move |db, api, shop, object_id| {
            library_actions::assign_collections(db, api, shop, object_id, &ids_for_worker)
        },
        move |result, cx| {
            match result {
                Ok(()) => {
                    toast::success(tr("game_details.game_collection_updated"), cx);
                    let close = with_open(|o| {
                        o.collection_ids = next;
                        assigned && o.selected_collection.as_deref() == Some(collection_id.as_str())
                    })
                    .unwrap_or(false);
                    if close {
                        context_menu::close(cx);
                    }
                }
                Err(error) => {
                    log::error!("Failed to assign game to collection: {error}");
                    toast::error(tr("game_details.failed_update_game_collection"), cx);
                }
            }
            with_open(|o| o.collection_pending = None);
            refresh(cx);
            crate::shell::reload_library(cx);
        },
        cx,
    );
}

/// Hide from others or conceal, or undo it.
fn set_visibility(field: Visibility, value: bool, cx: &mut App) {
    let Some((group, busy)) = with_open(|o| (o.group.clone(), o.visibility_pending)) else {
        return;
    };
    if busy {
        return;
    }
    with_open(|o| o.visibility_pending = true);
    refresh(cx);
    run_for_members(
        &group,
        move |db, api, shop, object_id| {
            library_actions::set_visibility(db, api, shop, object_id, field, value).map(|_| ())
        },
        move |result, cx| {
            match result {
                Ok(()) => {
                    with_open(|o| match field {
                        Visibility::HiddenFromOthers => o.hidden_from_others = value,
                        Visibility::Concealed => o.concealed = value,
                    });
                    toast::success(tr("game_details.game_visibility_updated"), cx);
                    context_menu::close(cx);
                }
                Err(error) => {
                    log::error!("Failed to update game visibility: {error}");
                    toast::error(tr("game_details.failed_update_game_visibility"), cx);
                }
            }
            with_open(|o| o.visibility_pending = false);
            refresh(cx);
            crate::shell::reload_library(cx);
        },
        cx,
    );
}
