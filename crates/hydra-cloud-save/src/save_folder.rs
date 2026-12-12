//! The folder of a game's first save file, found with the v2 engine: the
//! game's rules from the Ludusavi manifest (by its object id, as Ludusavi
//! names it), resolved for this machine and scanned; the folder of the first
//! file found, in path order. The rules without a game or store placeholder
//! (`<home>`, app data, documents, ...) come first, and only when they have
//! no files does a file under the install folder or Steam's userdata count.
//! Nothing is hashed or written.

use std::path::Path;

use crate::cloud_save::manifest::{get_save_rules_for_game, GetSaveRulesForGameInput};
use crate::cloud_save::path_resolution::{resolve_save_rules, ResolveSaveRulesInput};
use crate::cloud_save::save_scanner::{scan_resolved_save_rules, ScannedCloudSaveRule};
use crate::context;
use crate::ctx::Ctx;
use crate::error::Result;
use crate::model::GameId;

/// The folder of the game's first save file on this machine, if any.
pub fn first_save_folder(ctx: &Ctx, game: &GameId) -> Option<String> {
    match scan(ctx, game) {
        Ok(rules) => folder_of_first_file(&rules),
        Err(error) => {
            log::error!("[getGameSaveFolder] Error getting save folder: {error}");
            None
        }
    }
}

fn scan(ctx: &Ctx, game: &GameId) -> Result<Vec<ScannedCloudSaveRule>> {
    let context = context::game_context(ctx, game, None)?;
    let path_context = context.path_context;
    let save_rules = crate::block_on(get_save_rules_for_game(GetSaveRulesForGameInput {
        shop: game.shop.clone(),
        object_id: game.object_id.clone(),
        title: None,
        remote_id: None,
        user_data_path: ctx.user_data.to_string_lossy().into_owned(),
        source_url: None,
        recompilation_rules: None,
    }))?;
    let resolved = resolve_save_rules(ResolveSaveRulesInput {
        shop: game.shop.clone(),
        object_id: game.object_id.clone(),
        platform: path_context.platform,
        home_dir: path_context.home_dir,
        documents_dir: path_context.documents_dir,
        app_data_dir: path_context.app_data_dir,
        executable_path: path_context.executable_path,
        wine_prefix_path: path_context.wine_prefix_path,
        steam_path: path_context.steam_path,
        rules: save_rules.rules,
    })?;
    Ok(crate::block_on(scan_resolved_save_rules(resolved))?)
}

/// A rule under a game or store placeholder (`<root>`, `<game>`, `<base>`,
/// `<storeUserId>`, `<storeGameId>`).
fn needs_root(raw_path: &str) -> bool {
    [
        "<root>",
        "<game>",
        "<base>",
        "<storeUserId>",
        "<storeGameId>",
    ]
    .iter()
    .any(|token| raw_path.contains(token))
}

/// The folder of the first file, the files sorted by their path (with
/// forward slashes).
fn folder_of_first_file(rules: &[ScannedCloudSaveRule]) -> Option<String> {
    let first = |rootless_only: bool| {
        rules
            .iter()
            .filter(|rule| !rootless_only || !needs_root(&rule.raw_path))
            .flat_map(|rule| &rule.scanned_paths)
            .flat_map(|path| &path.files)
            .map(|file| file.absolute_path.as_str())
            .min_by_key(|path| path.replace('\\', "/"))
    };
    let file = first(true).or_else(|| first(false))?;
    let parent = Path::new(file).parent()?.to_string_lossy().into_owned();
    (!parent.is_empty()).then_some(parent)
}
