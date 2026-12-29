//! Which game a command is about: a Steam game by its app id, or a custom
//! game (a non-Steam game the player added from Steam's Game Mode) by
//! `custom:<object id>`.

use hydra_cloud_save::model::GameId;
use hydra_db::keys;

use crate::{Res, fail};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRef {
    pub shop: String,
    pub object_id: String,
}

impl GameRef {
    pub fn steam(app_id: &str) -> GameRef {
        GameRef {
            shop: "steam".into(),
            object_id: app_id.into(),
        }
    }

    pub fn custom(object_id: &str) -> GameRef {
        GameRef {
            shop: "custom".into(),
            object_id: object_id.into(),
        }
    }

    /// A Steam app id, `steam:<app id>` or `custom:<object id>`.
    pub fn parse(text: &str) -> Res<GameRef> {
        if hydra_core::steam_apps::is_valid_app_id(text) {
            return Ok(GameRef::steam(text));
        }
        match text.split_once(':') {
            Some(("steam", id)) if hydra_core::steam_apps::is_valid_app_id(id) => {
                Ok(GameRef::steam(id))
            }
            Some(("custom", id))
                if !id.is_empty()
                    && id.len() <= 64
                    && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
            {
                Ok(GameRef::custom(id))
            }
            _ => fail("bad_request", format!("not a game: {text}")),
        }
    }

    pub fn is_steam(&self) -> bool {
        self.shop == "steam"
    }

    /// The name the plugin and the state file know the game by: the bare app
    /// id of a Steam game (what Steam reports), else `shop:object id`.
    pub fn key(&self) -> String {
        if self.is_steam() {
            self.object_id.clone()
        } else {
            format!("{}:{}", self.shop, self.object_id)
        }
    }

    /// The game's key in the launcher's database.
    pub fn db_key(&self) -> String {
        keys::game(&self.shop, &self.object_id)
    }

    pub fn id(&self) -> GameId {
        GameId::new(&self.shop, &self.object_id)
    }

    /// [`GameRef::key`] of a cloud save game.
    pub fn key_of(game: &GameId) -> String {
        GameRef {
            shop: game.shop.clone(),
            object_id: game.object_id.clone(),
        }
        .key()
    }
}
