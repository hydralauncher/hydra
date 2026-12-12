//! Resetting a game's achievements clears the trophies its PS4 ports keep, so
//! the reset isn't undone when a port opens and its trophies are read again.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::recompilation::{self, Ref};
use crate::recompilation_trophies as trophies;
use crate::recompilation_trophy_watcher::{self as watcher, Context, TrophyFiles};

/// The log without its trophy lines.
fn strip_log(file: &Path) -> std::io::Result<()> {
    let Ok(data) = fs::read(file) else {
        return Ok(());
    };
    let contents = String::from_utf8_lossy(&data).into_owned();
    let stripped = trophies::strip_log_lines(&contents);
    if stripped != contents {
        fs::write(file, stripped)?;
    }
    Ok(())
}

fn remove(file: &Path) -> std::io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn clear_trophy_files(files: &TrophyFiles) -> std::io::Result<()> {
    match files.source.kind.as_str() {
        // An empty bitmask instead of no file: it is a newer local change,
        // so a cloud save sync uploads it instead of bringing the old one back.
        "bitmask" => {
            if files.file.exists() {
                fs::write(&files.file, trophies::empty_bitmask())?;
            }
        }
        "id-time-lines" | "jsonl" => remove(&files.file)?,
        "earned-json" => {
            remove(&files.file)?;
            remove(&watcher::backup_of(&files.file))?;
        }
        "log" => {
            strip_log(&files.file)?;
            for rotated in &files.history {
                strip_log(rotated)?;
            }
        }
        _ => {}
    }
    for file in &files.reset_files {
        remove(file)?;
    }
    Ok(())
}

/// An open port keeps its trophies in memory and may hold its files, so they
/// are left alone (its watcher took them out of the count); only the rotated
/// logs are not in use.
fn reset_port_trophies(ctx: &Context, r: &Ref, is_running: bool) -> std::io::Result<()> {
    if is_running {
        if let Some(files) = watcher::resolve_files(ctx, r, None)
            && files.source.kind == "log"
        {
            for rotated in &files.history {
                strip_log(rotated)?;
            }
        }
        return Ok(());
    }
    for files in watcher::resolve_all_files(ctx, r) {
        clear_trophy_files(&files)?;
    }
    Ok(())
}

/// The ports of a LaunchBox game (its port discs and the ones running).
pub fn reset(ctx: &Context, game: &Map<String, Value>) {
    // Ports belong to LaunchBox games; another shop can share the object id.
    if game.get("shop").and_then(Value::as_str) != Some("launchbox") {
        return;
    }
    let object_id = game
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let running = recompilation::list_running_slugs(&object_id);
    let mut slugs: Vec<String> = game
        .get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("recompilationSlug").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for slug in &running {
        if !slugs.contains(slug) {
            slugs.push(slug.clone());
        }
    }
    // First, while the files still hold the old trophies, the running
    // port's watcher marks them as reset.
    recompilation::forget_running_trophies(&object_id);
    for slug in slugs {
        let Some(r) = Ref::parse(&object_id, &slug) else {
            continue;
        };
        let is_running = running.contains(&slug);
        match reset_port_trophies(ctx, &r, is_running) {
            // A closed port is cleared completely, so a saved clean-up is moot.
            Ok(()) if !is_running => watcher::clear_pending_reset(ctx, &slug),
            Ok(()) => {}
            Err(error) => log::error!(
                target: "achievements",
                "Failed to reset {slug} trophies: {error}"
            ),
        }
    }
}
