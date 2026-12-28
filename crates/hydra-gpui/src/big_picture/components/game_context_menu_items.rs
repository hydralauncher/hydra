//! The items of a library game's context menu and of a store game's, for
//! the shared [`super::context_menu::ContextMenu`].

use hydra_core::library::LibraryGame;

use super::context_menu::ContextMenuItem;
use crate::big_picture::nav::Handler;

/// What a library game's menu items do (the items left out are `None`).
pub struct LibraryMenuHandlers {
    pub launch_or_download: Handler,
    pub toggle_favorite: Handler,
    pub view_achievements: Option<Handler>,
    pub share: Option<Handler>,
    /// The game's collections.
    pub collection: Option<Handler>,
    pub options: Option<Handler>,
    pub conceal: Option<ConcealItem>,
    pub uninstall: Option<Handler>,
    pub remove_from_library: Option<Handler>,
}

/// Conceals the game, or shows it again.
pub struct ConcealItem {
    pub concealed: bool,
    pub disabled: bool,
    pub toggle: Handler,
}

/// A library game's menu items. The options item is labelled
/// `game_options`, which the menu's exact-text translation turns into its
/// label.
pub fn library_game_items(
    game: &LibraryGame,
    handlers: LibraryMenuHandlers,
    favorite_loading: bool,
) -> Vec<ContextMenuItem> {
    let playable = hydra_bp_data::library_page::is_playable(game);
    let favorite = game.flag("favorite");
    let mut items = vec![
        ContextMenuItem::new(
            "launch-or-download",
            if playable {
                "Launch Game"
            } else {
                "Download Game"
            },
        )
        .icon(
            if playable {
                "play-fill"
            } else {
                "download-simple"
            },
            18.,
        )
        .on_select(handlers.launch_or_download),
        ContextMenuItem::new(
            "favorite",
            if favorite {
                "Remove from Favorites"
            } else {
                "Mark as Favorite"
            },
        )
        .icon(if favorite { "heart-fill" } else { "heart" }, 18.)
        .disabled(favorite_loading)
        .on_select(handlers.toggle_favorite),
    ];
    if game.number("achievementCount").unwrap_or(0.) > 0.
        && let Some(view) = handlers.view_achievements
    {
        items.push(
            ContextMenuItem::new("view-achievements", "View Achievements")
                .icon("trophy", 18.)
                .restore_focus_on_close(false)
                .on_select(view),
        );
    }
    if let Some(share) = handlers.share {
        items.push(
            ContextMenuItem::new("share", "Share")
                .icon("export", 18.)
                .on_select(share),
        );
    }
    if let Some(collection) = handlers.collection {
        items.push(
            ContextMenuItem::new("collection", "Collection")
                .icon("folder", 18.)
                .restore_focus_on_close(false)
                .on_select(collection),
        );
    }
    if let Some(options) = handlers.options {
        items.push(
            ContextMenuItem::new("options", "game_options")
                .icon("gear", 18.)
                .on_select(options),
        );
    }
    if let Some(conceal) = handlers.conceal {
        let (label, icon) = if conceal.concealed {
            ("Reveal", "lock-open")
        } else {
            ("Conceal", "lock")
        };
        items.push(
            ContextMenuItem::new("conceal", label)
                .icon(icon, 18.)
                .disabled(conceal.disabled)
                .on_select(conceal.toggle),
        );
    }
    let downloaded = game
        .download()
        .and_then(|d| d.get("downloadPath"))
        .and_then(|v| v.as_str())
        .is_some_and(|p| !p.is_empty());
    if downloaded && let Some(uninstall) = handlers.uninstall {
        items.push(
            ContextMenuItem::new("uninstall", "Uninstall")
                .icon("trash", 18.)
                .danger(true)
                .restore_focus_on_close(false)
                .on_select(uninstall),
        );
    }
    if let Some(remove) = handlers.remove_from_library {
        items.push(
            ContextMenuItem::new("remove-from-library", "Remove from Library")
                .icon("x-circle", 18.)
                .danger(true)
                .restore_focus_on_close(false)
                .on_select(remove),
        );
    }
    items
}

/// What a store game's menu items need.
pub struct CatalogMenuArgs {
    pub can_add_to_library: bool,
    pub adding_to_library: bool,
    /// The store game's achievement count (a catalogue row has none).
    pub achievement_count: f64,
    pub open_download_options: Handler,
    pub add_to_library: Handler,
    pub view_achievements: Handler,
    pub share: Handler,
}

/// A store game's menu items.
pub fn catalog_game_items(args: CatalogMenuArgs) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();
    if args.can_add_to_library {
        items.push(
            ContextMenuItem::new("download-options", "Download Options")
                .icon("download-simple", 18.)
                .restore_focus_on_close(false)
                .on_select(args.open_download_options),
        );
        items.push(
            ContextMenuItem::new("add-to-library", "Add to Library")
                .icon("bookmark-simple", 18.)
                .disabled(args.adding_to_library)
                .restore_focus_on_close(false)
                .on_select(args.add_to_library),
        );
    }
    if args.achievement_count > 0. {
        items.push(
            ContextMenuItem::new("view-achievements", "View Achievements")
                .icon("trophy", 18.)
                .restore_focus_on_close(false)
                .on_select(args.view_achievements),
        );
    }
    items.push(
        ContextMenuItem::new("share", "Share")
            .icon("export", 18.)
            .on_select(args.share),
    );
    items
}
