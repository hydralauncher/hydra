//! Writes the JSON Schema of every game's document into one file, the release
//! asset hydra-api validates uploads with.
//!
//! cargo run -p hydra-save-stats --features schemas --example export_schemas -- save-stats-schemas.json

use serde_json::{Value, json};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "save-stats-schemas.json".to_owned());

    let mut games: Vec<Value> = hydra_save_stats::games()
        .iter()
        .map(|game| {
            let mut schema = (game.schema)().to_value();
            close_objects(&mut schema);
            json!({
                "game": game.slug,
                "contractVersion": game.contract_version,
                "steamAppIds": game.steam_app_ids,
                "schema": schema,
            })
        })
        .collect();
    games.sort_by(|a, b| a["game"].as_str().cmp(&b["game"].as_str()));

    let file = json!({
        "crateVersion": env!("CARGO_PKG_VERSION"),
        "games": games,
    });
    let text = serde_json::to_string_pretty(&file).expect("schemas serialize");
    std::fs::write(&path, text + "\n").expect("write schemas file");
    eprintln!(
        "{} game schemas written to {path}",
        file["games"].as_array().map_or(0, Vec::len)
    );
}

/// The parser never emits a field its types do not declare, so every object
/// rejects unknown keys.
fn close_objects(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if map.contains_key("properties") && !map.contains_key("additionalProperties") {
                map.insert("additionalProperties".to_owned(), Value::Bool(false));
            }
            map.values_mut().for_each(close_objects);
        }
        Value::Array(items) => items.iter_mut().for_each(close_objects),
        _ => {}
    }
}
