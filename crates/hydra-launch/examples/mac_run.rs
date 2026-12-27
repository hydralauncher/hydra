//! Starts one Windows program on macOS as Hydra does (prefix, renderers, fixes,
//! log of the run) without Hydra's window, and waits for its end:
//!
//! `HYDRA_USER_DATA=<folder> mac_run <name or Steam app id> <program.exe> [--seconds N]
//! [--graphics <preset>] [--options "<launch options>"]`
//!
//! `HYDRA_MAC_WINE` and `HYDRA_MAC_RENDERERS` name the engine. Two at a time need
//! two data folders. After `--seconds` the game is closed as by "Close game".

#[cfg(target_os = "macos")]
fn main() {
    use std::time::{Duration, Instant};

    use hydra_db::{Db, keys};
    use hydra_launch::mac_wine::{processes as wine, run_log};
    use hydra_launch::{Launch, anticheat, processes};
    use serde_json::json;

    struct Print;
    impl log::Log for Print {
        fn enabled(&self, _: &log::Metadata<'_>) -> bool {
            true
        }
        fn log(&self, record: &log::Record<'_>) {
            if record.target().starts_with("hydra_launch") {
                println!("{}", record.args());
            }
        }
        fn flush(&self) {}
    }

    let mut words = std::env::args().skip(1);
    let usage = "mac_run <name or Steam app id> <program.exe> [--seconds N] [--graphics <preset>] [--options \"...\"]";
    let id = words.next().expect(usage);
    let program = std::path::absolute(words.next().expect(usage)).unwrap();
    let (mut seconds, mut graphics, mut options) = (None, None, None);
    while let Some(word) = words.next() {
        let value = words.next().expect(usage);
        match word.as_str() {
            "--seconds" => seconds = Some(value.parse::<u64>().expect(usage)),
            "--graphics" => graphics = Some(value),
            "--options" => options = Some(value),
            _ => panic!("{usage}"),
        }
    }
    let data =
        std::env::var_os("HYDRA_USER_DATA").expect("set HYDRA_USER_DATA to a folder of its own");
    let data = std::path::PathBuf::from(data);
    std::fs::create_dir_all(&data).unwrap();
    log::set_logger(&Print).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    if let Some(name) = anticheat::detect(&program, &[]) {
        eprintln!("{name} found: this tool starts no game with an anti-cheat");
        std::process::exit(3);
    }

    let db = Db::open(data.join("mac-run-db")).unwrap();
    let preferences = json!({ hydra_launch::RUN_LOGS_PREFERENCE: true });
    db.put(keys::USER_PREFERENCES, &preferences).unwrap();
    let steam = id.bytes().all(|b| b.is_ascii_digit());
    let shop = if steam { "steam" } else { "custom" };
    let game = json!({
        "shop": shop, "objectId": id, "title": id, "isDeleted": false,
        "executablePath": program, "playTimeInMilliseconds": 0,
        (hydra_launch::GRAPHICS_FIELD): graphics,
    });
    db.put_in(keys::GAMES, &format!("{shop}:{id}"), &game)
        .unwrap();
    run_log::on_failure(|failure| println!("FAILED {:?}", failure.reason));

    let started = hydra_launch::launch_game(
        &db,
        shop,
        &id,
        &program.to_string_lossy(),
        options.as_deref(),
    );
    println!("{started:?}");
    if !matches!(started, Ok(Launch::Started(_))) {
        std::process::exit(2);
    }
    let prefix = data.join("wine-prefixes").join(&id);
    let running = || {
        let list = processes::list();
        !wine::in_prefix(&list, &prefix).is_empty() || wine::server_of(&list, &prefix).is_some()
    };
    let begun = Instant::now();
    let mut closed = false;
    std::thread::sleep(Duration::from_secs(3));
    while running() {
        if !closed && seconds.is_some_and(|limit| begun.elapsed() >= Duration::from_secs(limit)) {
            println!("closing after {} s", begun.elapsed().as_secs());
            hydra_launch::close_game(&db, shop, &id);
            closed = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    // the log's last lines come after the game's
    let name = format!("-{shop}_{id}-");
    let newest = || {
        let runs = std::fs::read_dir(run_log::folder()?).ok()?.flatten();
        let runs = runs.map(|run| run.path());
        runs.filter(|run| run.to_string_lossy().contains(&name))
            .max()
    };
    let summary = || {
        let text = std::fs::read(newest()?.join("summary.json")).ok()?;
        let summary: serde_json::Value = serde_json::from_slice(&text).ok()?;
        (!summary["ended"].is_null()).then_some(summary)
    };
    for _ in 0..60 {
        if let Some(summary) = summary() {
            println!("exit {}", summary["exit"]);
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("RUN {}", newest().unwrap_or_default().display());
}

#[cfg(not(target_os = "macos"))]
fn main() {}
