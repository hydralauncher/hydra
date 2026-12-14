use std::path::Path;

use hydra_core::scan::{CustomGameUpdate, update_custom_game};
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

type Record = Map<String, Value>;

fn text(game: &Record, field: &str) -> Option<String> {
    game.get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn has_icon(game: &Record) -> bool {
    ["iconUrl", "customIconUrl"].iter().any(|field| {
        text(game, field).is_some_and(|url| {
            url.strip_prefix("local:")
                .is_none_or(|path| Path::new(path).exists())
        })
    })
}

pub fn assign(db: &Db, key: &str) -> bool {
    let Some(game) = db.get_in::<Record>(keys::GAMES, key) else {
        return false;
    };
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true) || has_icon(&game) {
        return false;
    }
    let Some(executable) = text(&game, "executablePath") else {
        return false;
    };
    let executable = Path::new(&executable);
    if !executable.is_file() {
        return false;
    }
    let Some(icon) = super::file_icon::executable_icon(executable) else {
        return false;
    };
    let Some(dir) =
        hydra_db::paths::native_user_data().map(|data| data.join("Assets").join("custom-games"))
    else {
        return false;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let path = dir.join(format!("icon-{}.png", uuid::Uuid::new_v4()));
    if let Err(error) = icon.save(&path) {
        log::warn!(
            "custom game icon: couldn't write {}: {error}",
            path.display()
        );
        return false;
    }
    let update = CustomGameUpdate {
        title: text(&game, "title").unwrap_or_default(),
        icon_url: Some(format!("local:{}", path.display())),
        logo_image_url: text(&game, "logoImageUrl"),
        library_hero_image_url: text(&game, "libraryHeroImageUrl"),
        ..Default::default()
    };
    match update_custom_game(db, key, &update) {
        Ok(_) => true,
        Err(error) => {
            log::warn!("custom game icon: couldn't save the icon of {key}: {error}");
            let _ = std::fs::remove_file(&path);
            false
        }
    }
}

pub fn backfill(db: &Db) -> usize {
    db.entries::<Record>(keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .filter(|(key, _)| key.starts_with("custom:"))
        .filter(|(key, _)| assign(db, key))
        .count()
}
