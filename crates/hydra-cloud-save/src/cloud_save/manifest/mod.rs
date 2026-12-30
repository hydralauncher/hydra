mod cache;
pub(crate) mod hints;
mod indexer;
mod lookup;
mod remote;
mod rules;
mod source;
pub(crate) mod types;

use std::path::Path;

use crate::cloud_save::error::Error;

pub use types::{GameSaveRules, GetSaveRulesForGameInput, RecompilationSaveRule, SaveRuleHints};

/// The game's save rules: a recompilation port's own rules; else the per-game
/// document from the Hydra API (cached on disk); else the legacy YAML manifest
/// (no API document cached and the API unreachable, signed out, or a shop the
/// endpoint does not serve). A custom `source_url` always reads that YAML.
/// A custom game has none: the user picks its save locations.
pub async fn get_save_rules_for_game(
    input: GetSaveRulesForGameInput,
) -> Result<GameSaveRules, Error> {
    if let Some(recompilation_rules) = input.recompilation_rules {
        hints::remember(&input.shop, &input.object_id, &SaveRuleHints::default());
        return Ok(rules::build_recompilation_save_rules(
            input.shop,
            input.object_id,
            &recompilation_rules,
        ));
    }

    if input.shop == "custom" {
        hints::remember(&input.shop, &input.object_id, &SaveRuleHints::default());
        return Ok(rules::build_game_save_rules(
            input.shop,
            input.object_id,
            None,
            SaveRuleHints::default(),
        ));
    }

    let user_data_path = Path::new(&input.user_data_path);
    let custom_source = input
        .source_url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty());
    if !custom_source {
        if let Some(remote) =
            remote::load_remote_rules(user_data_path, &input.shop, &input.object_id).await
        {
            hints::remember(&input.shop, &input.object_id, &remote.hints);
            // Like a game the YAML lacks: no manifest key when there are no rules.
            let entry = (!remote.entry.files.is_empty()).then_some(&remote.entry);
            return Ok(rules::build_game_save_rules(
                input.shop,
                input.object_id,
                entry,
                remote.hints,
            ));
        }
    }

    let source_url = source::resolve_source_url(input.source_url);
    let entry = cache::get_manifest_entry(
        user_data_path,
        &source_url,
        &input.object_id,
        input.remote_id.as_deref(),
        input.title.as_deref(),
    )
    .await
    .map_err(|error| Error::from_reason(format!("{error:#}")))?;

    hints::remember(&input.shop, &input.object_id, &SaveRuleHints::default());
    Ok(rules::build_game_save_rules(
        input.shop,
        input.object_id,
        entry.as_ref(),
        SaveRuleHints::default(),
    ))
}
