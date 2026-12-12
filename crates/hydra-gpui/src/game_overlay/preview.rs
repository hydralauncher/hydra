use gpui::App;
use hydra_capture::screenshot_input::OverlayPreview;
use hydra_core::{
    achievement_store::{self, Memory},
    achievement_watcher::{NotificationInfo, notification_info},
};
use serde_json::Value;

use crate::{achievement_notification, app};

const SAMPLE_GROUP_SIZE: usize = 3;

pub(super) fn show(preview: OverlayPreview, key: String, cx: &mut App) {
    match preview {
        OverlayPreview::Screenshot | OverlayPreview::ScreenshotError => {
            let game = app::db()
                .get_in::<Value>(hydra_db::keys::GAMES, &key)
                .and_then(|game| game.get("title")?.as_str().map(str::to_owned))
                .unwrap_or(key);
            achievement_notification::preview_screenshot(
                game,
                preview == OverlayPreview::ScreenshotError,
                cx,
            );
        }
        OverlayPreview::Achievement | OverlayPreview::Combined => {
            let requested = key.clone();
            crate::ui_thread::spawn(
                "overlay-preview",
                move || catalogue(&requested),
                move |(sample, count), cx| {
                    if !super::preview_game_is(&key, cx) {
                        return;
                    }
                    match preview {
                        OverlayPreview::Achievement => {
                            achievement_notification::preview_achievement(sample, cx)
                        }
                        OverlayPreview::Combined => {
                            achievement_notification::preview_combined(count, cx)
                        }
                        _ => {}
                    }
                },
            );
        }
    }
}

fn catalogue(key: &str) -> (Option<NotificationInfo>, usize) {
    let Some((shop, id)) = key.split_once(':') else {
        return (None, SAMPLE_GROUP_SIZE);
    };
    let definitions = achievement_store::memory()
        .get(shop, id)
        .map(|entry| entry.definitions)
        .filter(|entries| !entries.is_empty())
        .or_else(|| {
            app::db()
                .get_in::<Value>(hydra_db::keys::GAMES, key)
                .map(|_| {
                    achievement_store::game_achievement_data(
                        &app::api(),
                        &app::db(),
                        &Memory::default(),
                        shop,
                        id,
                        true,
                    )
                    .unwrap_or_default()
                })
        })
        .unwrap_or_default();
    let visible: Vec<_> = definitions
        .iter()
        .filter(|definition| {
            definition
                .get("displayName")
                .and_then(Value::as_str)
                .is_some_and(|title| !title.trim().is_empty())
                && definition.get("hidden").and_then(Value::as_bool) != Some(true)
                && definition.get("hidden").and_then(Value::as_i64) != Some(1)
        })
        .collect();
    let selected = (!visible.is_empty())
        .then(|| {
            let index = uuid::Uuid::new_v4().as_u128() as usize % visible.len();
            notification_info(&[visible[index]], false)
                .into_iter()
                .next()
        })
        .flatten();
    let count = if definitions.len() >= 2 {
        definitions.len().min(SAMPLE_GROUP_SIZE)
    } else {
        SAMPLE_GROUP_SIZE
    };
    (selected, count)
}
