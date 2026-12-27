//! Windows games on macOS, end to end: Hydra's launch, process watcher and
//! close with real Windows programs on the real Wine runtime.
//!
//! It needs a runtime and llvm-mingw, so it only runs when asked:
//!
//!     HYDRA_MAC_WINE=<runtime> LLVM_MINGW=<folder> HYDRA_MAC_WINE_TEST=<work folder> \
//!       cargo test -p hydra-launch --test mac_wine -- --ignored --nocapture
//!
//! Run it from a program of the user's desktop session, such as Terminal: in a
//! background session (ssh) Wine can't open windows, and the test fails.
//! `HYDRA_MAC_WINE_D3D=<folder>` with the Direct3D test programs of
//! `tools/wine/renderers` also checks every renderer preset, and
//! `HYDRA_MAC_WINE_ADHOC=<runtime>` that a prefix from a build signed ad hoc
//! runs 32-bit programs later. `HYDRA_MAC_WINE_INSTALLERS=<folder>` runs the
//! installers of real programs instead (tests/mac_wine/installers.tsv), which
//! it downloads there.
//!
//! `HYDRA_MAC_WINE_WINDOWLESS=1` runs only what opens no window, on a Mac that
//! somebody uses: the renderer presets, with their caches, and Retina mode.
//! `HYDRA_MAC_WINE_LOGS=1` instead checks the log of each run and its export.
//! `HYDRA_MAC_WINE_UPDATE=1` instead checks that a newer engine replaces the
//! files of a prefix.
//! `HYDRA_MAC_WINE_STANDIN=1` instead plays with Steam from the settings to the
//! end of the game, with a program of its own (tests/mac_wine/steam.c) for
//! Valve's client. With `HYDRA_MAC_WINE_STEAM=<folder>` it installs the real Steam client there
//! (or uses the one it finds) and checks everything up to signing in.
//! Everything else it writes is in the work folder.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use hydra_db::{Db, keys};
use hydra_launch::mac_wine::{self, processes as wine_processes};
use hydra_launch::watcher::Watcher;
use hydra_launch::{Launch, Unsupported, close_game, launch_game, processes};
use serde_json::{Map, Value, json};

struct Bench {
    work: PathBuf,
    db: Arc<Db>,
    watcher: Arc<Watcher>,
    passed: usize,
}

fn required(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} is not set")))
}

fn compile(work: &Path, compiler: &str, output: &str) -> PathBuf {
    compile_source("program.c", work, compiler, output)
}

fn compile_source(source: &str, work: &Path, compiler: &str, output: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mac_wine");
    let source = folder.join(source);
    let output = work.join(output);
    let status = Command::new(required("LLVM_MINGW").join("bin").join(compiler))
        .args([
            "-municode",
            "-mwindows",
            "-O1",
            "-Wno-macro-redefined",
            "-o",
        ])
        .arg(&output)
        .arg(source)
        .args(["-lshell32", "-ladvapi32"])
        .status()
        .unwrap();
    assert!(status.success());
    output
}

impl Bench {
    fn game(&self, id: &str, executable: &Path, more: Value) -> String {
        let key = format!("custom:{id}");
        let mut game = json!({
            "shop": "custom",
            "objectId": id,
            "title": id,
            "isDeleted": false,
            "executablePath": executable,
            "playTimeInMilliseconds": 0,
        });
        for (name, value) in more.as_object().unwrap() {
            game[name] = value.clone();
        }
        self.db.put_in(keys::GAMES, &key, &game).unwrap();
        key
    }

    fn record(&self, id: &str) -> Map<String, Value> {
        self.db
            .get_in(keys::GAMES, &format!("custom:{id}"))
            .unwrap()
    }

    fn prefix(&self, id: &str) -> PathBuf {
        self.work.join("data/wine-prefixes").join(id)
    }

    fn launch(&self, id: &str, options: &str) -> Result<Launch, String> {
        let executable = self.record(id)["executablePath"]
            .as_str()
            .unwrap()
            .to_string();
        launch_game(&self.db, "custom", id, &executable, Some(options))
    }

    fn start(&self, id: &str, options: &str) -> u32 {
        match self.launch(id, options) {
            Ok(Launch::Started(Some(pid))) => pid,
            other => panic!("{id} did not start: {other:?}"),
        }
    }

    fn tracked(&self, id: &str) -> bool {
        self.watcher.watch();
        self.watcher.is_running(&format!("custom:{id}"))
    }

    /// Ticks the watcher until the session is as wanted.
    fn wait_tracked(&self, id: &str, wanted: bool, seconds: u64) {
        let what = format!("{id} tracked: {wanted}");
        wait(&what, seconds, || self.tracked(id) == wanted);
    }

    fn programs(&self, id: &str) -> Vec<wine_processes::WineProcess> {
        wine_processes::in_prefix(&processes::list(), &self.prefix(id))
    }

    fn has_server(&self, id: &str) -> bool {
        wine_processes::server_of(&processes::list(), &self.prefix(id)).is_some()
    }

    fn wait_quiet(&self, id: &str, seconds: u64) {
        wait(&format!("{id} has no processes left"), seconds, || {
            self.programs(id).is_empty() && !self.has_server(id)
        });
    }

    fn close(&self, id: &str) {
        close_game(&self.db, "custom", id);
    }

    fn pass(&mut self, what: &str, started: Instant) {
        self.passed += 1;
        println!("PASS {what} ({} ms)", started.elapsed().as_millis());
    }
}

/// Nothing keeps running after a failed scenario.
impl Drop for Bench {
    fn drop(&mut self) {
        let prefixes = std::fs::read_dir(self.work.join("data/wine-prefixes"));
        let prefixes = prefixes.into_iter().flatten().flatten().map(|e| e.path());
        let others = ["foreign bottle", "data/mac-wine/steam-client/prefix"];
        for prefix in prefixes.chain(others.map(|prefix| self.work.join(prefix))) {
            if let Some((_, server)) = wine_processes::server_of(&processes::list(), &prefix) {
                let _ = Command::new(server)
                    .arg("-k")
                    .env("WINEPREFIX", prefix)
                    .status();
            }
        }
    }
}

/// Everything that Hydra logged, which goes into bug reports.
static LOGGED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

struct Log(Instant);

impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        *LOGGED.lock().unwrap() += &format!("{}\n", record.args());
        if record.target().starts_with("hydra_launch") {
            println!(
                "     {:>6} ms {}",
                self.0.elapsed().as_millis(),
                record.args()
            );
        }
    }
    fn flush(&self) {}
}

fn wait(what: &str, seconds: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// By its pid alone: while Wine's starter turns into the program, nobody can
/// read which prefix it is in.
fn wait_ended(what: &str, pid: u32) {
    wait(&format!("{what} ends"), 120, || {
        processes::list().iter().all(|process| process.pid != pid)
    });
}

fn report(folder: &Path) -> String {
    let path = folder.join("report.txt");
    wait("the program's report", 20, || path.exists());
    std::thread::sleep(Duration::from_millis(100));
    std::fs::read_to_string(path).unwrap().replace('\r', "")
}

fn place(program: &Path, folder: PathBuf, name: &str) -> PathBuf {
    std::fs::create_dir_all(&folder).unwrap();
    let target = folder.join(name);
    std::fs::copy(program, &target).unwrap();
    target
}

#[test]
#[ignore = "needs a Wine runtime and llvm-mingw"]
fn windows_games_on_macos() {
    let work = required("HYDRA_MAC_WINE_TEST").join(format!("run {}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let work = work.canonicalize().unwrap();
    // SAFETY: the only test of this binary, before any other thread starts.
    unsafe {
        std::env::set_var("HYDRA_USER_DATA", work.join("data"));
        std::env::remove_var("HYDRA_TEST_MODE");
        // a shell's own Wine settings must not reach the games
        std::env::set_var("WINEPREFIX", work.join("must not be used"));
    }
    log::set_logger(Box::leak(Box::new(Log(Instant::now())))).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let x64 = compile(&work, "x86_64-w64-mingw32-clang", "x64.exe");
    let x86 = compile(&work, "i686-w64-mingw32-clang", "x86.exe");
    let db = Arc::new(Db::open(work.join("data/db")).unwrap());
    let mut bench = Bench {
        watcher: Watcher::new(db.clone(), None, Box::new(|_| {})),
        db,
        work: work.clone(),
        passed: 0,
    };

    if std::env::var_os("HYDRA_MAC_WINE_WINDOWLESS").is_some() {
        if std::env::var_os("HYDRA_MAC_WINE_LOGS").is_some() {
            run_logs(&mut bench, &x64, &x86);
        } else if std::env::var_os("HYDRA_MAC_WINE_UPDATE").is_some() {
            an_update_replaces_the_files(&mut bench, &x64);
        } else if std::env::var_os("HYDRA_MAC_WINE_STANDIN").is_some() {
            steam_standin(&mut bench);
        } else if let Some(folder) = std::env::var_os("HYDRA_MAC_WINE_STEAM") {
            steam(&mut bench, &x64, Path::new(&folder));
        } else {
            renderer_presets(&mut bench, &required("HYDRA_MAC_WINE_D3D"));
            retina(&mut bench);
            fixes(&mut bench);
        }
        println!("{} scenarios passed", bench.passed);
        std::fs::remove_dir_all(&work).unwrap();
        return;
    }

    if let Some(folder) = std::env::var_os("HYDRA_MAC_WINE_INSTALLERS") {
        real_installers(&mut bench, Path::new(&folder));
        println!("{} scenarios passed", bench.passed);
        std::fs::remove_dir_all(&work).unwrap();
        return;
    }

    launch_and_track(&mut bench, &x64);
    close(&mut bench);
    crash_and_relaunch(&mut bench, &x64);
    launcher(&mut bench, &x64);
    two_games(&mut bench, &x64);
    another_wine(&mut bench, &x64);
    saves_stay_in_the_prefix(&mut bench, &x64);
    installer(&mut bench, &x64);
    programs_of_32_bit(&mut bench, &x86);
    if mac_wine::Runtime::current().unwrap().runs_32_bit() {
        a_prefix_gains_32_bit(&mut bench, &x64, &x86);
    }
    foreign_prefix(&mut bench, &x64);

    if let Some(programs) = std::env::var_os("HYDRA_MAC_WINE_D3D") {
        renderer_presets(&mut bench, Path::new(&programs));
    }

    assert!(!work.join("must not be used").exists());
    println!("{} scenarios passed", bench.passed);
    std::fs::remove_dir_all(&work).unwrap();
}

/// The log of each run: how the game itself ended, who is told about what, and
/// that nothing personal is in it.
fn run_logs(bench: &mut Bench, x64: &Path, x86: &Path) {
    use mac_wine::run_log::{self, Reason};
    let started = Instant::now();
    let preferences = json!({hydra_launch::RUN_LOGS_PREFERENCE: true});
    bench.db.put(keys::USER_PREFERENCES, &preferences).unwrap();
    let (tell, told) = mpsc::channel();
    let tell = std::sync::Mutex::new(tell);
    run_log::on_failure(move |failure| tell.lock().unwrap().send(failure).unwrap());
    let root = run_log::folder().unwrap();
    let summary = |id: &str| -> Value {
        let name = format!("-custom_{id}-");
        let runs = std::fs::read_dir(&root).unwrap().flatten();
        let run = runs
            .map(|entry| entry.path())
            .find(|path| path.to_string_lossy().contains(&name))
            .unwrap();
        wait("the run's end", 60, || {
            let text = std::fs::read_to_string(run.join("summary.json")).unwrap();
            text.contains("\"ended\":")
        });
        serde_json::from_slice(&std::fs::read(run.join("summary.json")).unwrap()).unwrap()
    };
    let games = bench.work.join("games");
    let wait_told = || told.recv_timeout(Duration::from_secs(180)).unwrap();

    let program = place(x64, games.join("early"), "early.exe");
    bench.game("early", &program, json!({}));
    bench.start(
        "early",
        "MY_TOKEN=hunter2hunter2 %command% -AUTH_PASSWORD=made-up-code --exit 300",
    );
    let failure = wait_told();
    let early = summary("early");
    // an engine from before that record leaves macOS's 8 bits
    let exact = early["exit"]["from"] == "engine";
    println!("     the engine tells how programs end: {exact}");
    let code = if exact { 300 } else { 300 & 0xff };
    assert_eq!(failure.reason, Reason::EndedEarly(Some(code)));
    assert_eq!(early["game"]["program"], "64-bit x86");
    assert_eq!(early["performance"]["picture"], "not covered");
    bench.pass("a game that ends at once, with its code", started);

    let started = Instant::now();
    let program = place(x64, games.join("crash"), "crash.exe");
    bench.game("crash", &program, json!({}));
    bench.start("crash", "%command% --crash");
    let failure = wait_told();
    assert_eq!(failure.reason, Reason::Crashed);
    let crash = summary("crash");
    println!("     {:#}", crash["problems"]);
    if exact {
        assert_eq!(crash["exit"]["hex"], "0xC0000005", "{}", crash["exit"]);
    }
    bench.pass("a crash", started);

    // a launcher that ends before its game does
    let started = Instant::now();
    let folder = games.join("launcher");
    let launcher = place(x64, folder.clone(), "launcher.exe");
    place(x64, folder, "game.exe");
    bench.game("launcher", &launcher, json!({}));
    bench.start("launcher", "%command% --seconds 20 --start game.exe");
    let ended = summary("launcher");
    assert_eq!(ended["status"], "ended", "{ended:#}");
    if exact {
        assert_eq!(ended["exit"]["program"], "game.exe");
    }
    let code = if exact { json!(0) } else { Value::Null };
    assert_eq!(ended["exit"]["code"], code);
    assert!(ended["performance"]["seconds_measured"].as_u64().unwrap() >= 18);
    assert!(
        ended["performance"]["processes"]["game"]["memory_mb_most"]
            .as_f64()
            .unwrap()
            > 1.
    );
    println!("     {:#}", ended["performance"]);
    bench.pass("a game that a launcher starts", started);

    let started = Instant::now();
    let program = place(x64, games.join("closed"), "closed.exe");
    bench.game("closed", &program, json!({}));
    bench.start("closed", "%command% --seconds 60");
    std::thread::sleep(Duration::from_secs(4));
    bench.close("closed");
    let closed = summary("closed");
    assert_eq!(closed["status"], "ended", "{closed:#}");
    assert_eq!(closed["closed_by_the_user_in_hydra"], true);
    assert!(closed["exit"]["ended_by"].is_string(), "{closed:#}");
    bench.pass("a game that the user closes is no failure", started);

    // one half hangs, the server too, and the other half starts it again
    let started = Instant::now();
    let program = place(x64, games.join("stuck"), "stuck.exe");
    bench.game("stuck", &program, json!({}));
    bench.start("stuck", "%command% --again");
    wait("both copies", 30, || {
        bench.programs("stuck").iter().filter(|p| !p.system).count() == 2
    });
    let prefix = bench.prefix("stuck");
    let server = wine_processes::server_of(&processes::list(), &prefix).unwrap();
    let copies = bench.programs("stuck");
    let last = copies.iter().filter(|p| !p.system).max_by_key(|p| p.pid);
    for pid in [last.unwrap().pid, server.0] {
        // SAFETY: a process that this test started.
        assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGSTOP) }, 0);
    }
    let closing = Instant::now();
    bench.close("stuck");
    println!("     closing took {} ms", closing.elapsed().as_millis());
    assert!(!bench.programs("stuck").iter().any(|p| !p.system));
    bench.wait_quiet("stuck", 10);
    bench.pass(
        "a game that hangs and starts itself again is closed",
        started,
    );

    if mac_wine::Runtime::current().unwrap().runs_32_bit() {
        let started = Instant::now();
        let program = place(x86, games.join("small"), "small.exe");
        bench.game("small", &program, json!({}));
        bench.start("small", "%command% --seconds 18");
        let small = summary("small");
        assert_eq!(small["status"], "ended", "{small:#}");
        assert_eq!(small["game"]["program"], "32-bit x86");
        bench.pass("a 32-bit game", started);
    }
    assert!(told.try_recv().is_err(), "nobody hears of the others");

    let started = Instant::now();
    let target = bench.work.join("logs.zip");
    run_log::export(&target, &[]).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&target).unwrap()).unwrap();
    let home = std::env::var("HOME").unwrap();
    let user = std::process::Command::new("id")
        .arg("-un")
        .output()
        .unwrap();
    let user = String::from_utf8(user.stdout).unwrap();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        for secret in ["hunter2hunter2", "made-up-code", home.as_str(), user.trim()] {
            let found = text.find(&secret.to_lowercase());
            assert!(found.is_none(), "in {:?} at {found:?}", file.name());
        }
    }
    if let Some(keep) = std::env::var_os("HYDRA_MAC_WINE_LOGS_KEEP") {
        std::fs::copy(&target, keep).unwrap();
    }
    bench.pass("an export without anything personal", started);
    for id in ["early", "crash", "launcher", "closed", "small"] {
        bench.wait_quiet(id, 60);
    }
}

/// A path with spaces and other scripts, arguments, the working folder and
/// environment variables; playtime while it runs; nothing left when it ends.
fn launch_and_track(bench: &mut Bench, program: &Path) {
    let folder = bench.work.join("Jogos do João/Ação & Aventura 日本語 'x'");
    let executable = place(program, folder.clone(), "O Jogo – é bom.exe");
    bench.game("first", &executable, json!({}));
    let started = Instant::now();
    bench.start(
        "first",
        r#"HYDRA_TEST_VALUE=olá %command% --seconds 9 "dois nomes" ação"#,
    );
    let text = report(&folder);
    let windows = |path: &Path| format!("Z:{}", path.display().to_string().replace('/', "\\"));
    assert!(
        text.contains(&format!("program={}\n", windows(&executable))),
        "{text}"
    );
    assert!(
        text.contains(&format!("folder={}\n", windows(&folder))),
        "{text}"
    );
    assert!(text.contains("value=olá\n"), "{text}");
    assert!(
        text.ends_with("argument=--seconds\nargument=9\nargument=dois nomes\nargument=ação\n"),
        "{text}"
    );
    bench.pass(
        "first launch: new prefix, path, folder, arguments, environment",
        started,
    );

    let tracked = Instant::now();
    bench.wait_tracked("first", true, 5);
    for _ in 0..3 {
        std::thread::sleep(Duration::from_secs(1));
        assert!(bench.tracked("first"));
    }
    let playtime = bench.record("first")["playTimeInMilliseconds"]
        .as_f64()
        .unwrap();
    assert!((2_500.0..6_000.0).contains(&playtime), "{playtime}");
    bench.pass(&format!("tracked, {playtime:.0} ms of playtime"), tracked);

    let ended = Instant::now();
    bench.wait_tracked("first", false, 15);
    bench.wait_quiet("first", 15);
    bench.pass("ended by itself, server gone", ended);
}

fn close(bench: &mut Bench) {
    let started = Instant::now();
    let pid = bench.start("first", "--window --seconds 600");
    bench.wait_tracked("first", true, 10);
    std::thread::sleep(Duration::from_secs(3));
    assert!(bench.tracked("first"));
    bench.pass(
        &format!("second launch, with a window (pid {pid})"),
        started,
    );
    let closing = Instant::now();
    bench.close("first");
    assert!(bench.programs("first").is_empty());
    assert!(!bench.has_server("first"));
    assert!(!bench.tracked("first"));
    bench.pass("closed with its server", closing);
}

fn crash_and_relaunch(bench: &mut Bench, program: &Path) {
    let folder = bench.work.join("crash");
    let executable = place(program, folder.clone(), "game.exe");
    bench.game("crash", &executable, json!({}));
    let started = Instant::now();
    bench.start("crash", "--crash");
    bench.wait_tracked("crash", true, 10);
    bench.wait_tracked("crash", false, 20);
    bench.wait_quiet("crash", 20);
    bench.pass("a crash ends the session and leaves nothing", started);
    let again = Instant::now();
    bench.start("crash", "--seconds 600");
    bench.wait_tracked("crash", true, 10);
    bench.close("crash");
    // at once, while the watcher still cleans up after the close
    bench.start("crash", "--seconds 600");
    bench.wait_tracked("crash", true, 10);
    std::thread::sleep(Duration::from_secs(8));
    assert!(
        bench.tracked("crash"),
        "the cleanup of the last run closed the new one"
    );
    bench.close("crash");
    bench.wait_quiet("crash", 5);
    bench.pass("runs again after a crash, and right after a close", again);
}

/// The executable starts the real game under another name and ends.
fn launcher(bench: &mut Bench, program: &Path) {
    let folder = bench.work.join("launcher");
    let executable = place(program, folder.clone(), "Launcher.exe");
    place(program, folder.join("bin"), "Real.exe");
    bench.game("launcher", &executable, json!({}));
    let started = Instant::now();
    let pid = bench.start("launcher", r"--start bin\Real.exe --seconds 600");
    wait("the launcher ends", 15, || {
        bench.programs("launcher").iter().all(|p| p.pid != pid)
    });
    std::thread::sleep(Duration::from_secs(8));
    assert!(
        bench.tracked("launcher"),
        "{:?}",
        bench.programs("launcher")
    );
    bench.close("launcher");
    bench.wait_quiet("launcher", 5);
    assert!(!bench.tracked("launcher"));
    bench.pass(
        "follows the game a launcher started, and closes it",
        started,
    );
}

fn two_games(bench: &mut Bench, program: &Path) {
    let ids = ["left", "right"];
    for id in ids {
        // the same file name on purpose
        let executable = place(program, bench.work.join(id), "game.exe");
        bench.game(id, &executable, json!({}));
    }
    let started = Instant::now();
    let right = std::thread::scope(|scope| {
        let bench = &*bench;
        let [_left, right] = ids.map(|id| scope.spawn(move || bench.start(id, "--seconds 600")));
        right.join().unwrap()
    });
    for id in ids {
        bench.wait_tracked(id, true, 10);
    }
    bench.close("left");
    bench.wait_quiet("left", 5);
    assert!(!bench.tracked("left"));
    std::thread::sleep(Duration::from_secs(8));
    assert!(bench.tracked("right") && bench.has_server("right"));
    assert!(
        bench.programs("right").iter().any(|p| p.pid == right),
        "closing one game ended the other"
    );
    bench.close("right");
    bench.wait_quiet("right", 5);
    bench.pass("two games at once, closed one after the other", started);
}

/// The same executable started by another Wine, in a prefix of its own.
fn another_wine(bench: &mut Bench, program: &Path) {
    let executable = place(program, bench.work.join("shared"), "game.exe");
    bench.game("shared", &executable, json!({}));
    let started = Instant::now();
    let foreign = bench.work.join("foreign bottle");
    std::fs::create_dir_all(&foreign).unwrap();
    let mut other = Command::new(required("HYDRA_MAC_WINE").join("bin/wine"))
        .arg(&executable)
        .args(["--seconds", "600"])
        .current_dir(&foreign)
        .env("WINEPREFIX", &foreign)
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "winemenubuilder.exe,mscoree,mshtml=d")
        .spawn()
        .unwrap();
    wait("the other Wine runs", 60, || {
        wine_processes::in_prefix(&processes::list(), &foreign)
            .iter()
            .any(|p| p.program == executable)
    });
    assert!(
        !bench.tracked("shared"),
        "another Wine's process counted as the game"
    );
    bench.start("shared", "--seconds 600");
    bench.wait_tracked("shared", true, 10);
    bench.close("shared");
    bench.wait_quiet("shared", 5);
    assert!(!bench.tracked("shared"));
    assert!(
        other.try_wait().unwrap().is_none(),
        "closing the game ended another Wine's program"
    );
    let server = wine_processes::server_of(&processes::list(), &foreign);
    let (_, binary) = server.expect("the other Wine's server");
    let stopped = Command::new(binary)
        .arg("-k")
        .env("WINEPREFIX", &foreign)
        .status()
        .unwrap();
    assert!(stopped.success());
    let _ = other.wait();
    bench.pass("another Wine running the same file is left alone", started);
}

fn saves_stay_in_the_prefix(bench: &mut Bench, program: &Path) {
    let executable = place(program, bench.work.join("saves"), "game.exe");
    bench.game("saves", &executable, json!({}));
    let started = Instant::now();
    bench.start("saves", "--save feito --seconds 2");
    report(&bench.work.join("saves"));
    let users = bench.prefix("saves").join("drive_c/users");
    let save = std::fs::read_dir(&users)
        .unwrap()
        .flatten()
        .map(|user| user.path().join("Documents/HydraTest/save.txt"))
        .find(|path| path.exists())
        .expect("the save is in the prefix");
    assert_eq!(std::fs::read_to_string(&save).unwrap(), "feito");
    let real = save.canonicalize().unwrap();
    assert!(real.starts_with(bench.prefix("saves").canonicalize().unwrap()));
    bench.wait_quiet("saves", 20);
    bench.pass("Documents is the prefix's own", started);
}

/// An installer runs in the prefix, the program it installed is found, and
/// launches.
fn installer(bench: &mut Bench, program: &Path) {
    let installed = Installer {
        object_id: "900000001",
        title: "Um Jogo",
        setup: program,
        options: r#"--install "C:\Program Files\Um Jogo é""#,
        installed: "Program Files/Um Jogo é/Jogo.exe",
        launch_options: "--seconds 600",
    };
    install_and_play(bench, &installed);
}

struct Installer<'a> {
    object_id: &'a str,
    title: &'a str,
    setup: &'a Path,
    options: &'a str,
    /// The program it installs, in drive_c.
    installed: &'a str,
    launch_options: &'a str,
}

fn install_and_play(bench: &mut Bench, installer: &Installer<'_>) {
    use hydra_downloads::installer as downloads;
    let (object_id, title) = (installer.object_id, installer.title);
    let key = format!("steam:{object_id}");
    let downloads_folder = bench.work.join("Transferências");
    let folder_name = format!("{title} [repack]");
    place(
        installer.setup,
        downloads_folder.join(&folder_name),
        "setup.exe",
    );
    let game = json!({
        "shop": "steam", "objectId": object_id, "title": title, "isDeleted": false,
    });
    bench.db.put_in(keys::GAMES, &key, &game).unwrap();
    let download = json!({
        "shop": "steam", "objectId": object_id,
        "downloadPath": downloads_folder, "folderName": folder_name,
    });
    bench.db.put_in(keys::DOWNLOADS, &key, &download).unwrap();
    // what the API answers for the game's executables
    let name = installer.installed.rsplit('/').next().unwrap();
    hydra_core::executables::remember_library(&[json!({
        "shop": "steam", "objectId": object_id,
        "executables": {"windows": [{"exe": name}]},
    })]);
    let _ = rustls::crypto::ring::default_provider().install_default();
    let api = hydra_core::api::HydraApi::new(bench.db.clone(), Default::default());

    let started = Instant::now();
    let download = download.as_object().cloned();
    let setup = downloads::find_download_installer(download.as_ref()).expect("the setup.exe");
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let prefix = bench.prefix(object_id);
    let (ended, exit) = mpsc::channel();
    mac_wine::install(
        &mac_wine::Program {
            key: &key,
            executable: &setup,
            prefix: &prefix,
            launch_options: Some(installer.options),
            settings: Default::default(),
        },
        move |code| ended.send(code).unwrap(),
    )
    .unwrap();
    assert_eq!(
        exit.recv_timeout(Duration::from_secs(300)).unwrap(),
        Some(0),
        "{title}"
    );
    let found = downloads::search_and_bind_installed_executable(
        &bench.db,
        &api,
        "steam",
        object_id,
        since,
        Some(&prefix),
    );
    assert!(found, "{title} was not found");
    let record: Map<String, Value> = bench.db.get_in(keys::GAMES, &key).unwrap();
    let executable = record["executablePath"].as_str().unwrap().to_string();
    assert_eq!(
        Path::new(&executable),
        prefix.join("drive_c").join(installer.installed)
    );
    bench.pass(
        &format!("{title}: installed in the prefix, and the program found"),
        started,
    );

    let launching = Instant::now();
    let launched = launch_game(
        &bench.db,
        "steam",
        object_id,
        &executable,
        Some(installer.launch_options),
    );
    assert!(
        matches!(launched, Ok(Launch::Started(Some(_)))),
        "{launched:?}"
    );
    let running = |bench: &Bench| {
        bench.watcher.watch();
        bench.watcher.is_running(&key)
    };
    wait("the installed program is tracked", 20, || running(bench));
    std::thread::sleep(Duration::from_secs(5));
    assert!(running(bench), "{title} ended by itself");
    close_game(&bench.db, "steam", object_id);
    assert!(!running(bench));
    bench.pass(&format!("{title}: runs and closes"), launching);
}

/// The installers of real programs (installers.tsv), each in a prefix of its
/// own. They are kept in `folder` once downloaded.
fn real_installers(bench: &mut Bench, folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    let list = include_str!("mac_wine/installers.tsv");
    let only = std::env::var("HYDRA_MAC_WINE_INSTALLER").unwrap_or_default();
    for (index, line) in list.lines().filter(|l| !l.starts_with('#')).enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [title, kind, url, sha256, options, installed] = fields[..] else {
            panic!("{line}");
        };
        if !title.contains(&only) {
            continue;
        }
        let setup = folder.join(url.rsplit('/').next().unwrap());
        if !setup.exists() {
            let part = setup.with_extension("part");
            let curl = Command::new("/usr/bin/curl")
                .args(["-fsSL", "--max-time", "300", "-o"])
                .args([part.as_os_str(), url.as_ref()])
                .status()
                .unwrap();
            assert!(curl.success(), "{url}");
            std::fs::rename(&part, &setup).unwrap();
        }
        let sum = Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(&setup)
            .output()
            .unwrap();
        assert!(
            sum.stdout.starts_with(sha256.as_bytes()),
            "{title}: SHA-256"
        );
        println!("---- {title} ({kind})");
        let object_id = format!("90000010{index}");
        install_and_play(
            bench,
            &Installer {
                object_id: &object_id,
                title,
                setup: &setup,
                options,
                installed,
                launch_options: "",
            },
        );
    }
}

/// Refused by a runtime that can't, run by one that can.
fn programs_of_32_bit(bench: &mut Bench, program: &Path) {
    let executable = place(program, bench.work.join("old"), "old.exe");
    bench.game("old", &executable, json!({}));
    let started = Instant::now();
    if !mac_wine::Runtime::current().unwrap().runs_32_bit() {
        assert_eq!(
            bench.launch("old", ""),
            Ok(Launch::Unsupported(Unsupported::Needs32Bit))
        );
        assert!(!bench.prefix("old").exists());
        bench.pass(
            "a 32-bit program is refused before anything is made",
            started,
        );
        return;
    }
    plays_32_bit(bench, "old");
    bench.pass("a 32-bit game runs, is tracked and closes", started);
}

fn plays_32_bit(bench: &mut Bench, id: &str) {
    bench.start(id, "--window --seconds 600");
    bench.wait_tracked(id, true, 10);
    std::thread::sleep(Duration::from_secs(3));
    assert!(bench.tracked(id));
    bench.close(id);
    assert!(bench.programs(id).is_empty());
    assert!(!bench.has_server(id));
}

/// A prefix from a runtime without 32-bit programs (`HYDRA_MAC_WINE_ADHOC`)
/// gets them, and keeps its saves, once the runtime has them.
fn a_prefix_gains_32_bit(bench: &mut Bench, x64: &Path, x86: &Path) {
    let Some(old_runtime) = std::env::var_os("HYDRA_MAC_WINE_ADHOC") else {
        println!("SKIP HYDRA_MAC_WINE_ADHOC is not set");
        return;
    };
    let runtime = required("HYDRA_MAC_WINE");
    let started = Instant::now();
    let switch = |to: &std::ffi::OsStr| {
        // SAFETY: nothing else reads or changes the environment meanwhile:
        // every game has ended.
        unsafe { std::env::set_var("HYDRA_MAC_WINE", to) }
    };
    switch(&old_runtime);
    assert!(!mac_wine::Runtime::current().unwrap().runs_32_bit());
    let folder = bench.work.join("renewed");
    let game = place(x64, folder.clone(), "game.exe");
    bench.game("renewed", &game, json!({}));
    bench.start("renewed", "--save feito --seconds 1");
    bench.wait_quiet("renewed", 40);
    let saved = |bench: &Bench| {
        std::fs::read_dir(bench.prefix("renewed").join("drive_c/users"))
            .unwrap()
            .flatten()
            .any(|user| user.path().join("Documents/HydraTest/save.txt").exists())
    };
    assert!(saved(bench));
    switch(runtime.as_os_str());
    let game = place(x86, folder, "game32.exe");
    bench.game("renewed", &game, json!({}));
    plays_32_bit(bench, "renewed");
    assert!(saved(bench));
    bench.pass(
        "a prefix made without 32-bit programs gets them and keeps its saves",
        started,
    );
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                open.push(entry.path());
            } else if kind.is_file() {
                found.push(entry.path());
            }
        }
    }
    found
}

fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A newer engine replaces the files that an older one put into a prefix,
/// whether they can be written to or not, and leaves the saves alone.
fn an_update_replaces_the_files(bench: &mut Bench, x64: &Path) {
    let started = Instant::now();
    let new = required("HYDRA_MAC_WINE");
    let old = bench.work.join("older engine");
    let run = |program: &str, arguments: &[&std::ffi::OsStr]| {
        let status = Command::new(program).args(arguments).status().unwrap();
        assert!(status.success(), "{program}");
    };
    run("/bin/cp", &["-cRp".as_ref(), new.as_ref(), old.as_ref()]);
    // the engine may be kept read-only
    run("/bin/chmod", &["-R".as_ref(), "u+w".as_ref(), old.as_ref()]);
    // what follows a program in its file does no harm
    let append = |path: &Path, text: &str| {
        use std::io::Write;
        let mut file = std::fs::File::options().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    };
    append(&old.join("BUILDINFO"), "test=older\n");
    let architectures = [
        ("system32", "aarch64-windows"),
        ("syswow64", "i386-windows"),
    ];
    for (_, architecture) in architectures {
        for file in files_in(&old.join("lib/wine").join(architecture)) {
            append(&file, "older");
            set_mode(&file, 0o444);
        }
    }
    let switch = |to: &Path| {
        // SAFETY: nothing else reads or changes the environment meanwhile:
        // every game has ended.
        unsafe { std::env::set_var("HYDRA_MAC_WINE", to) }
    };
    let play = |bench: &Bench, id: &str| {
        bench.start(id, "--save feito --seconds 1");
        // files that were in use during the update are replaced when the
        // game's session starts
        wait("the session starts", 30, || bench.has_server(id));
        bench.wait_quiet(id, 60);
    };
    // the prefix's files that the engine has too: all, older, read-only
    let count = |bench: &Bench, id: &str| {
        let mut counted = [0; 3];
        for (folder, architecture) in architectures {
            let folder = bench.prefix(id).join("drive_c/windows").join(folder);
            for file in files_in(&folder) {
                let name = file.file_name().unwrap();
                let engines = new.join("lib/wine").join(architecture).join(name);
                if file.parent() != Some(&folder) || !engines.is_file() {
                    continue;
                }
                let current = std::fs::read(&file).unwrap() == std::fs::read(engines).unwrap();
                let locked = file.metadata().unwrap().permissions().readonly();
                counted[0] += 1;
                counted[1] += u32::from(!current);
                counted[2] += u32::from(locked);
            }
        }
        counted
    };
    let ids = ["as-made", "read-only"];
    switch(&old);
    for id in ids {
        let game = place(x64, bench.work.join(id), "game.exe");
        bench.game(id, &game, json!({}));
        play(bench, id);
        let made = count(bench, id);
        println!("{id}, older engine: {made:?}");
        assert!(made[0] > 500 && made[1] == made[0], "{made:?}");
    }
    for file in files_in(&bench.prefix(ids[1]).join("drive_c/windows")) {
        set_mode(&file, 0o444);
    }
    switch(&new);
    let mut left = Vec::new();
    for id in ids {
        play(bench, id);
        let updated = count(bench, id);
        println!("{id}, newer engine: {updated:?}");
        left.push((updated[1], updated[2]));
        let users = std::fs::read_dir(bench.prefix(id).join("drive_c/users"));
        let kept = users
            .unwrap()
            .flatten()
            .any(|user| user.path().join("Documents/HydraTest/save.txt").exists());
        assert!(kept, "{id}");
    }
    assert_eq!(left, [(0, 0), (0, 0)], "older and read-only files");
    bench.pass("a newer engine replaces the files of a prefix", started);
}

/// A folder that Hydra didn't make is not used, changed or stopped.
fn foreign_prefix(bench: &mut Bench, program: &Path) {
    let started = Instant::now();
    let bottle = bench.work.join("bottle");
    std::fs::create_dir_all(&bottle).unwrap();
    std::fs::write(bottle.join("cxbottle.conf"), "somebody's").unwrap();
    let executable = place(program, bench.work.join("other"), "game.exe");
    bench.game("other", &executable, json!({ "winePrefixPath": bottle }));
    let refused = bench.launch("other", "");
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("didn't make")),
        "{refused:?}"
    );
    assert_eq!(std::fs::read_dir(&bottle).unwrap().count(), 1);
    bench.pass("somebody else's bottle is refused and unchanged", started);
}

/// A PE file's timestamp, which the test programs print of what they loaded.
fn timestamp(file: &Path) -> u32 {
    let data = std::fs::read(file).unwrap();
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    word(word(0x3C) as usize + 8)
}

/// One game, one prefix: its record alone switches the renderer.
fn renderer_presets(bench: &mut Bench, programs: &Path) {
    let runtime = mac_wine::Runtime::current().unwrap();
    let presets = mac_wine::renderers::presets(&runtime);
    assert!(!presets.is_empty(), "no renderers are installed");
    let mut problems = Vec::new();
    let first = programs.join("d3d11-x86_64.exe");
    hide_windows(
        bench,
        "d3d",
        &place(&first, bench.work.join("d3d"), "first.exe"),
    );
    for preset in &presets {
        for version in preset.covers.split(", ") {
            let name = format!("d3d{version}-x86_64.exe");
            if !programs.join(&name).exists() {
                continue;
            }
            let program = place(&programs.join(&name), bench.work.join("d3d"), &name);
            let choice = json!({ "macWinePreset": preset.id, "protonLogEnabled": true });
            bench.game("d3d", &program, choice);
            let started = Instant::now();
            let log = mac_wine::log_file("custom:d3d").unwrap();
            let _ = std::fs::remove_file(&log);
            let pid = bench.start("d3d", "");
            wait_ended("the renderer test", pid);
            std::thread::sleep(Duration::from_millis(300));
            let log = String::from_utf8_lossy(&std::fs::read(&log).unwrap()).into_owned();
            let what = format!("{} with {}", name, preset.id);
            let last = log.lines().rev().take(8).collect::<Vec<_>>();
            assert!(log.contains("@lab end "), "{what}: {last:?}");
            // DXMT stops at feature level 11_1
            let failed: Vec<&str> = log
                .lines()
                .filter(|line| line.starts_with("@lab check") && line.contains("\"ok\":false"))
                .filter(|line| !line.contains("\"feature_level_12_0\""))
                .collect();
            if !failed.is_empty() {
                problems.push(format!("{what}: {failed:?}"));
            }
            // the DLL it drew with is the preset's
            let loaded = log
                .lines()
                .find(|line| line.contains(&format!("\"module.d3d{version}\"")))
                .unwrap_or_else(|| panic!("{what} named no module"));
            let dll = format!("lib/wine/aarch64-windows/d3d{version}.dll");
            let from = std::fs::read_dir(&runtime.renderers)
                .unwrap()
                .flatten()
                .map(|renderer| renderer.path())
                .filter(|folder| folder.join(&dll).exists())
                .find(|folder| {
                    let stamp = timestamp(&folder.join(&dll));
                    loaded.contains(&format!("{stamp:x}")) || loaded.contains(&format!("{stamp:X}"))
                })
                .unwrap_or_else(|| panic!("{what} used Wine's own: {loaded}"));
            let from = from.file_name().unwrap().to_string_lossy().into_owned();
            let wanted = match version {
                "12" if !preset.d3d12.is_empty() => &preset.d3d12,
                _ => &preset.renderers,
            };
            assert!(wanted.contains(&from), "{what} loaded {from}'s");
            cache_is_used(bench, programs, version, preset, &from);
            let checks = log.matches("@lab check").count();
            println!("     {what}: loaded {from}, {checks} checks");
            bench.pass(&what, started);
        }
    }
    println!("     cache folders: {:?}", caches());
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Makes the prefix of a game whose windows nobody sees: Wine's null driver
/// has them, unlike a Wine without a driver, but doesn't show them.
fn hide_windows(bench: &Bench, id: &str, program: &Path) {
    bench.game(id, program, json!({}));
    let driverless = "WINEDLLOVERRIDES=winemenubuilder.exe,mscoree,mshtml,winemac.drv= %command%";
    wait_ended("the first start", bench.start(id, driverless));
    let runtime = mac_wine::Runtime::current().unwrap();
    let key = r"HKCU\Software\Wine\Drivers";
    let set = Command::new(runtime.root.join("bin/wine"))
        .args(["reg", "add", key, "/v", "Graphics", "/d", "null", "/f"])
        .env("WINEPREFIX", bench.prefix(id))
        .env("WINEDEBUG", "-all")
        .status();
    assert!(set.unwrap().success());
    mac_wine::clean_up(&bench.prefix(id));
    bench.wait_quiet(id, 60);
}

/// A program with many shaders fills the cache folder that Hydra gave the
/// renderer that draws it. The small ones above need none.
fn cache_is_used(
    bench: &Bench,
    programs: &Path,
    version: &str,
    preset: &mac_wine::renderers::Preset,
    renderer: &str,
) {
    let name = format!("scene-d3d{version}-x86_64.exe");
    if !programs.join(&name).exists() {
        return;
    }
    let program = place(&programs.join(&name), bench.work.join("d3d"), &name);
    bench.game("d3d", &program, json!({ "macWinePreset": preset.id }));
    let pid = bench.start("d3d", "--scene shaders");
    wait_ended("the scene", pid);
    let ours = format!("{renderer}-");
    assert!(
        caches().iter().any(|name| name.starts_with(&ours)),
        "{name} with {}: nothing in {renderer}'s cache folder, only {:?}",
        preset.id,
        caches()
    );
}

/// The renderers that wrote into the cache folder of the game `d3d`.
fn caches() -> Vec<String> {
    let root = hydra_db::paths::native_user_data()
        .unwrap()
        .join("mac-wine/shader-cache");
    let filled = |folder: &Path| std::fs::read_dir(folder).is_ok_and(|mut f| f.next().is_some());
    std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .filter(|game| game.file_name().to_string_lossy().contains("d3d"))
        .flat_map(|game| std::fs::read_dir(game.path()).unwrap().flatten())
        .filter(|cache| filled(&cache.path()))
        .map(|cache| cache.file_name().to_string_lossy().into_owned())
        .collect()
}

/// What Wine's registry says of the prefix, read from its file.
fn registry_value(prefix: &Path, name: &str) -> Option<String> {
    let registry = std::fs::read(prefix.join("user.reg")).unwrap();
    String::from_utf8_lossy(&registry)
        .lines()
        .find_map(|line| Some(line.strip_prefix(&format!("\"{name}\"="))?.to_string()))
}

/// The switch reaches the prefix's registry, both ways, and only then.
fn retina(bench: &mut Bench) {
    let programs = required("HYDRA_MAC_WINE_D3D");
    let program = place(
        &programs.join("d3d9-x86_64.exe"),
        bench.work.join("retina"),
        "game.exe",
    );
    hide_windows(bench, "retina", &program);
    for (on, wanted) in [
        (false, None),
        (true, Some("\"y\"")),
        (true, Some("\"y\"")),
        (false, Some("\"n\"")),
    ] {
        let started = Instant::now();
        bench.game("retina", &program, json!({ "macWineRetina": on }));
        let pid = bench.start("retina", "");
        wait_ended("the program", pid);
        mac_wine::clean_up(&bench.prefix("retina"));
        bench.wait_quiet("retina", 60);
        let found = registry_value(&bench.prefix("retina"), "RetinaMode");
        assert_eq!(found.as_deref(), wanted, "Retina {on}");
        bench.pass(&format!("Retina mode {on}: {found:?}"), started);
    }
}

/// A game that a fix is known for gets it, also in the prefix's registry, and
/// loses it when the user turns it off.
fn fixes(bench: &mut Bench) {
    let programs = required("HYDRA_MAC_WINE_D3D");
    let program = place(
        &programs.join("d3d9-x86_64.exe"),
        bench.work.join("fixes"),
        "game.exe",
    );
    hide_windows(bench, "fixes", &program);
    for (on, wanted) in [
        (Some(false), None),
        (None, Some("\"Y\"")),
        (Some(true), Some("\"Y\"")),
        (Some(false), None),
    ] {
        let started = Instant::now();
        // the id of a game with a tested fix, for a program of ours
        let mut record = json!({ "shop": "steam", "objectId": "12120" });
        if let Some(on) = on {
            record["macWineFixes"] = json!({ "mac-12120-display-sizes": on });
        }
        bench.game("fixes", &program, record);
        let pid = bench.start("fixes", "");
        wait_ended("the program", pid);
        mac_wine::clean_up(&bench.prefix("fixes"));
        bench.wait_quiet("fixes", 60);
        let found = registry_value(&bench.prefix("fixes"), "EmulateModeset");
        assert_eq!(found.as_deref(), wanted, "the fix is on: {on:?}");
        bench.pass(&format!("a fix, on: {on:?}: {found:?}"), started);
    }
    assert!(
        !bench
            .prefix("fixes")
            .join("drive_c/hydra-fixes.reg")
            .exists()
    );

    // mtld3d's log is in Hydra's folder, and nothing is beside the game
    let files = |folder: &Path| -> Vec<String> {
        let entries = std::fs::read_dir(folder).unwrap().flatten();
        let mut names: Vec<_> = entries
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(files(program.parent().unwrap()), ["game.exe"]);
    let logs = bench.work.join("data/mac-wine/renderer-logs");
    let own = files(&logs)
        .into_iter()
        .find(|name| name.starts_with("custom_fixes-"))
        .expect("a folder of the game's");
    let found = files(&logs.join(own));
    assert!(found.iter().any(|name| name.ends_with(".log")), "{found:?}");
    bench.pass(&format!("renderer logs: {found:?}"), Instant::now());
}

/// The real client, without a window: Hydra installs it, tells that nobody is
/// signed in, and starts, watches and ends it in a game's prefix.
fn steam(bench: &mut Bench, program: &Path, folder: &Path) {
    use hydra_launch::SteamProblem;
    use mac_wine::steam::{self, State};

    // as Hydra does when it starts
    let _ = rustls::crypto::ring::default_provider().install_default();
    // SAFETY: only the watcher's threads are there, which read no variables.
    unsafe { std::env::set_var("HYDRA_STEAM", folder) };
    let started = Instant::now();
    if steam::state() == State::Missing {
        steam::install_now();
        assert_eq!(steam::state(), State::Installing);
        wait("Steam's installation", 1500, || {
            steam::state() != State::Installing
        });
        assert_eq!(steam::state(), State::SignedOut);
        bench.pass("Steam installs itself without a window", started);
    }
    assert_eq!(steam::state(), State::SignedOut);
    let started = Instant::now();
    let game = place(program, bench.work.join("steam game"), "game.exe");
    let record = json!({ "shop": "steam", "macWineSteam": true });
    bench.game("steam", &game, record);
    let refused = bench.launch("steam", "");
    let sign_in = Ok(Launch::Unsupported(Unsupported::Steam(
        SteamProblem::SignIn,
    )));
    assert_eq!(refused, sign_in);
    assert!(
        !bench.prefix("steam").exists(),
        "asked before anything else"
    );
    bench.pass("a game asks the user to sign in", started);

    // a name without a login: the client starts, and waits for the user
    let home = folder.join("prefix");
    let runtime = mac_wine::Runtime::current().unwrap();
    let remember = |arguments: &[&str]| {
        for (program, arguments) in [("wine", arguments), ("wineserver", &["-w"][..])] {
            let status = Command::new(runtime.root.join("bin").join(program))
                .args(arguments)
                .env("WINEPREFIX", &home)
                .env("WINEDEBUG", "-all")
                .status();
            assert!(status.unwrap().success());
        }
    };
    let key = r"HKCU\Software\Valve\Steam";
    let name = [
        "reg",
        "add",
        key,
        "/v",
        "AutoLoginUser",
        "/d",
        "hydra-nobody",
        "/f",
    ];
    remember(&name);
    assert_eq!(steam::state(), State::Ready);

    // another game runs with Steam
    let started = Instant::now();
    hide_windows(bench, "steam", &game);
    hide_windows(bench, "busy", &game);
    let other = bench.start("busy", "--seconds 40");
    let running = std::fs::write(
        folder.join("running"),
        format!("{}\n", bench.prefix("busy").display()),
    );
    running.unwrap();
    let mut client = Command::new("/usr/bin/lockf")
        .args(["-k", "-t", "0"])
        .arg(folder.join("lock"))
        .args(["/bin/sleep", "8"])
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let steam_game = |bench: &Bench| {
        bench.game(
            "steam",
            &game,
            json!({ "shop": "steam", "macWineSteam": true }),
        );
    };
    steam_game(bench);
    let refused = bench.launch("steam", "");
    let busy = Ok(Launch::Unsupported(Unsupported::Steam(SteamProblem::Busy)));
    assert_eq!(refused, busy);
    client.wait().unwrap();
    bench.close("busy");
    wait_ended("the other game", other);
    bench.pass("only one game at a time runs with Steam", started);

    let started = Instant::now();
    let prefix = bench.prefix("steam");
    let seen = std::sync::atomic::AtomicBool::new(false);
    let refused = std::thread::scope(|scope| {
        let launch =
            scope.spawn(|| launch_game(&bench.db, "custom", "steam", game.to_str().unwrap(), None));
        while !launch.is_finished() {
            let client = wine_processes::in_prefix(&processes::list(), &prefix)
                .iter()
                .any(|p| p.program.ends_with("Steam/steam.exe"));
            seen.fetch_or(client, std::sync::atomic::Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(500));
        }
        launch.join().unwrap()
    });
    let too_slow = Ok(Launch::Unsupported(Unsupported::Steam(
        SteamProblem::TooSlow,
    )));
    assert_eq!(refused, too_slow);
    assert!(seen.into_inner(), "Steam never ran in the game's prefix");
    let linked = prefix.join("drive_c/Program Files (x86)/Steam");
    let target = linked.read_link().unwrap();
    assert!(target.starts_with(folder), "{}", target.display());
    bench.wait_quiet("steam", 30);
    bench.pass(
        "Steam runs in the game's prefix and ends without a login",
        started,
    );
    remember(&["reg", "delete", key, "/v", "AutoLoginUser", "/f"]);
    assert_eq!(steam::state(), State::SignedOut);
}

/// The account that the stand-in signs in to. It belongs in no log, and in no
/// prefix once Steam is removed.
const ACCOUNT: &str = "hydrastandinaccount";

fn wine_in(prefix: &Path, arguments: &[&str]) {
    let runtime = mac_wine::Runtime::current().unwrap();
    for (program, arguments) in [("wine", arguments), ("wineserver", &["-w"][..])] {
        let status = Command::new(runtime.root.join("bin").join(program))
            .args(arguments)
            .env("WINEPREFIX", prefix)
            .env("WINEDEBUG", "-all")
            // no window, not even Wine's own
            .env(
                "WINEDLLOVERRIDES",
                "winemenubuilder.exe,mscoree,mshtml,winemac.drv=",
            )
            .status();
        assert!(status.unwrap().success(), "{program} {arguments:?}");
    }
}

/// What `steam::install_now` leaves behind, with the stand-in for Valve's
/// programs.
fn install_standin(work: &Path, folder: &Path) {
    let home = folder.join("prefix");
    std::fs::create_dir_all(&home).unwrap();
    wine_in(&home, &["wineboot", "-u"]);
    let drivers = r"HKCU\Software\Wine\Drivers";
    wine_in(
        &home,
        &["reg", "add", drivers, "/v", "Graphics", "/d", "null", "/f"],
    );
    for root in [r"HKLM\Software\Wow6432Node", r"HKCU\Software"] {
        let key = format!(r"{root}\Valve\Steam");
        wine_in(
            &home,
            &["reg", "add", &key, "/v", "Language", "/d", "english", "/f"],
        );
    }
    // as Valve's installer, a 32-bit program, registers it
    let service = r#""C:\Program Files (x86)\Common Files\Steam\steamservice.exe" /RunAsService"#;
    let register = [
        r"C:\windows\syswow64\sc.exe",
        "create",
        "Steam Client Service",
        "binpath=",
        service,
    ];
    wine_in(&home, &register);
    let x86 = home.join("drive_c/Program Files (x86)");
    let steam = compile_source("steam.c", work, "x86_64-w64-mingw32-clang", "steam.exe");
    place(&steam, x86.join("Steam"), "steam.exe");
    let service = compile_source("steam.c", work, "i686-w64-mingw32-clang", "service.exe");
    place(&service, x86.join("Common Files/Steam"), "steamservice.exe");
    // no user's folder, though it looks like one: the login isn't there
    let nobody = home.join("drive_c/users/Default/AppData/Local/Steam");
    std::fs::create_dir_all(nobody).unwrap();
    // Hydra writes the real ones after Steam's first session
    std::fs::write(folder.join("reg0.reg"), "").unwrap();
}

/// Files below a folder that hold the account's name, without following links.
fn files_with_the_account(folder: &Path) -> Vec<PathBuf> {
    let output = Command::new("/usr/bin/grep")
        .args(["-rlaF", ACCOUNT])
        .arg(folder)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(PathBuf::from).collect()
}

/// Makes the game's prefix with a driver that shows nothing.
fn hide_windows_of(bench: &Bench, id: &str, game: &Path) {
    bench.game(id, game, json!({}));
    let runtime = mac_wine::Runtime::current().unwrap();
    mac_wine::prepare(&mac_wine::Program {
        key: id,
        executable: game,
        prefix: &bench.prefix(id),
        launch_options: None,
        settings: Default::default(),
    })
    .unwrap();
    let drivers = r"HKCU\Software\Wine\Drivers";
    let hide = ["reg", "add", drivers, "/v", "Graphics", "/d", "null", "/f"];
    wine_in(&bench.prefix(id), &hide);
    assert!(runtime.runs_32_bit());
}

/// What the launcher window is told.
static STATUSES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

struct Statuses;

impl hydra_launch::launcher_status::Sink for Statuses {
    fn status(&self, _: &str, status: &str, _: Option<String>) {
        STATUSES.lock().unwrap().push(status.into());
    }
    fn game_detected(&self, _: &str) -> bool {
        false
    }
}

/// A game that steamcmd installed: Steam starts it, after its installers.
fn started_by_steam(
    bench: &mut Bench,
    program: &Path,
    steam_folder: &Path,
    story: &dyn Fn() -> String,
) {
    use hydra_launch::SteamProblem;
    use mac_wine::steam::{self, State};

    hydra_launch::launcher_status::install(Arc::new(Statuses));
    std::fs::write(steam_folder.join("standin.txt"), "1").unwrap();
    let folder = bench.work.join("from steam");
    let game = place(program, folder.clone(), "game.exe");
    place(program, folder.join("_CommonRedist"), "setup.exe");
    place(program, folder.join("installer"), "setup.exe");
    let about = "\"AppState\"\n{\n\t\"appid\"\t\t\"4242\"\n\t\"StateFlags\"\t\t\"4\"\n\
                 \t\"installdir\"\t\t\"Real Name\"\n}\n";
    std::fs::create_dir_all(folder.join("steamapps")).unwrap();
    std::fs::write(folder.join("steamapps/appmanifest_4242.acf"), about).unwrap();
    hide_windows_of(bench, "owned", &game);
    // nobody chose Steam: the file about the game is enough
    bench.game("owned", &game, json!({ "title": "Owned" }));
    let library = steam_folder.join("steamapps");
    let left = || {
        library.join("common/Real Name").symlink_metadata().is_ok()
            || library.join("appmanifest_4242.acf").exists()
            || steam_folder
                .ancestors()
                .nth(4)
                .unwrap()
                .join("playing")
                .exists()
    };

    let started = Instant::now();
    STATUSES.lock().unwrap().clear();
    let installers = std::thread::scope(|scope| {
        let launch = scope.spawn(|| {
            let game = game.to_str().unwrap();
            launch_game(&bench.db, "custom", "owned", game, Some("--game 20"))
        });
        let mut installers = std::collections::BTreeSet::new();
        while !launch.is_finished() {
            for process in bench.programs("owned") {
                if process.program.ends_with("setup.exe") {
                    installers.insert(process.program.clone());
                    assert!(!bench.tracked("owned"), "an installer isn't played");
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        let answer = launch.join().unwrap();
        assert!(matches!(answer, Ok(Launch::Started(Some(_)))), "{answer:?}");
        installers
    });
    assert_eq!(installers.len(), 2, "{installers:?}");
    let told: Vec<String> = STATUSES.lock().unwrap().clone();
    let steam_said: Vec<&str> = told
        .iter()
        .map(String::as_str)
        .filter(|status| status.starts_with("steam_"))
        .collect();
    // once by Steam, and once for a window that was told the layer is ready
    let wanted = ["steam_prepares", "steam_game_runs", "steam_game_runs"];
    assert_eq!(steam_said, wanted, "{told:?}");
    bench.wait_tracked("owned", true, 10);
    assert_eq!(steam::state(), State::InUse);
    assert!(left(), "the game is in Steam's library while it runs");
    bench.wait_tracked("owned", false, 60);
    wait("Steam's end", 90, || steam::state() == State::Ready);
    bench.wait_quiet("owned", 60);
    wait("the library is as before", 10, || !left());
    let played = bench.record("owned")["playTimeInMilliseconds"].as_f64();
    let played = played.unwrap();
    assert!(
        (10_000.0..=26_000.0).contains(&played),
        "{played} ms played"
    );
    let told = story();
    assert_eq!(told.matches("game starts").count(), 3, "{told}");
    assert!(
        told.contains("game starts: app 4242, user 1234, steam runs"),
        "{told}"
    );
    assert!(told.ends_with("steam ends\n"), "{told}");
    bench.pass("Steam starts its own game after the installers", started);

    // closed in Hydra
    let started = Instant::now();
    bench.start("owned", "--game 300");
    bench.wait_tracked("owned", true, 10);
    bench.close("owned");
    bench.wait_quiet("owned", 60);
    wait("the library is as before", 60, || !left());
    wait("the client is free", 60, || steam::state() == State::Ready);
    story();
    bench.pass("closing the game ends the Steam that started it", started);

    // a test that keeps saves out of the cloud
    let started = Instant::now();
    // SAFETY: as in `steam_standin`.
    unsafe { std::env::set_var("HYDRA_STEAM_END", "kill") };
    for closes in [false, true] {
        bench.start("owned", if closes { "--game 300" } else { "--game 6" });
        bench.wait_tracked("owned", true, 10);
        if closes {
            bench.close("owned");
        }
        bench.wait_quiet("owned", 60);
        wait("the library is as before", 60, || !left());
        wait("the client is free", 60, || steam::state() == State::Ready);
        let told = story();
        assert!(told.contains("game starts: app 4242"), "{told}");
        assert!(!told.contains("steam ends"), "it wasn't asked: {told}");
    }
    // SAFETY: as above.
    unsafe { std::env::remove_var("HYDRA_STEAM_END") };
    bench.pass("a test ends Steam at once", started);

    // the user stops while Steam still installs things
    let started = Instant::now();
    STATUSES.lock().unwrap().clear();
    let answer = std::thread::scope(|scope| {
        let launch = scope.spawn(|| bench.launch("owned", "--game 5"));
        let installs = || {
            let all = bench.programs("owned");
            all.iter().any(|p| p.program.ends_with("setup.exe"))
        };
        wait("an installer", 60, installs);
        steam::stop_start("custom:owned");
        launch.join().unwrap()
    });
    let stopped = Unsupported::Steam(SteamProblem::Cancelled);
    assert_eq!(answer, Ok(Launch::Unsupported(stopped)));
    let told = STATUSES.lock().unwrap().clone();
    assert!(
        told.iter().any(|status| status == "steam_stops"),
        "{told:?}"
    );
    bench.wait_quiet("owned", 60);
    assert!(!left());
    let told = story();
    assert!(!told.contains("app 4242"), "only an installer ran: {told}");
    bench.pass("the user stops the start", started);

    // a licence that nobody answers
    let started = Instant::now();
    std::fs::write(steam_folder.join("licence.txt"), "").unwrap();
    // SAFETY: as in `steam_standin`.
    unsafe { std::env::set_var("HYDRA_STEAM_LICENCE", "4") };
    STATUSES.lock().unwrap().clear();
    let answer = bench.launch("owned", "--game 5");
    let refused = Ok(Launch::Unsupported(Unsupported::Steam(
        SteamProblem::Licence,
    )));
    assert_eq!(answer, refused);
    assert!(
        STATUSES
            .lock()
            .unwrap()
            .iter()
            .any(|status| status == "steam_asks_licence")
    );
    assert!(!left());
    std::fs::remove_file(steam_folder.join("licence.txt")).unwrap();
    bench.wait_quiet("owned", 60);
    let told = story();
    assert!(!told.contains("game starts"), "{told}");
    bench.pass("a licence without an answer is told", started);

    // one that is accepted, with Steam's store on the screen from then on, and
    // one that is cancelled
    let windows = bench.work.join("windows.txt");
    // SAFETY: as in `steam_standin`.
    unsafe {
        std::env::remove_var("HYDRA_STEAM_LICENCE");
        std::env::set_var("HYDRA_STEAM_WINDOWS", &windows);
    }
    for (answer, then) in [("accept", "1 1\n2 1\n"), ("cancel", "")] {
        let started = Instant::now();
        std::fs::write(&windows, "1 1\n").unwrap();
        std::fs::write(steam_folder.join("licence.txt"), answer).unwrap();
        STATUSES.lock().unwrap().clear();
        let launched = std::thread::scope(|scope| {
            let launch = scope.spawn(|| bench.launch("owned", "--game 6"));
            let asks = || {
                let told = STATUSES.lock().unwrap();
                told.iter().any(|status| status == "steam_asks_licence")
            };
            wait("the licence", 60, asks);
            std::fs::write(&windows, then).unwrap();
            launch.join().unwrap()
        });
        let told = STATUSES.lock().unwrap().clone();
        let steps: Vec<&str> = told
            .iter()
            .map(String::as_str)
            .skip_while(|status| *status != "steam_asks_licence")
            .filter(|status| status.starts_with("steam_"))
            .collect();
        if answer == "accept" {
            assert!(
                matches!(launched, Ok(Launch::Started(Some(_)))),
                "{launched:?}"
            );
            assert_eq!(steps[1], "steam_prepares", "{told:?}");
            assert!(steps.contains(&"steam_game_runs"), "{told:?}");
        } else {
            assert_eq!(launched, Ok(Launch::Unsupported(stopped)));
            std::fs::remove_file(steam_folder.join("licence.txt")).unwrap();
        }
        bench.wait_quiet("owned", 60);
        wait("the library is as before", 60, || !left());
        wait("the client is free", 60, || steam::state() == State::Ready);
        let told = story();
        let asked = told.matches("asked for the game again").count();
        let ran = told.matches("game starts: app 4242").count();
        let once = usize::from(answer == "accept");
        // two installers and the game are one start
        assert_eq!((asked, ran.min(1)), (once, once), "{told}");
        bench.pass(&format!("a licence: {answer}"), started);
    }
    // SAFETY: as above.
    unsafe { std::env::remove_var("HYDRA_STEAM_WINDOWS") };
}

/// Prefixes share Steam's folder, and with it what Steam believes about the
/// saves. Whatever happens to a run or a prefix, no save leaves the cloud but
/// the one that was deleted in the game.
fn cloud_saves(bench: &mut Bench, program: &Path, steam_folder: &Path, story: &dyn Fn() -> String) {
    use mac_wine::steam::{self, State};

    let game = bench.work.join("from steam/game.exe");
    assert!(program.is_file() && game.is_file());
    let cloud = steam_folder.join("standin-cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    for name in ["a.sav", "b.sav"] {
        std::fs::write(cloud.join(name), "from another computer").unwrap();
    }
    let names = |folder: &Path| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let saves = |bench: &Bench, id: &str| {
        let prefix = bench.prefix(id);
        let user = hydra_core::wine::own_user_folder(&prefix).unwrap();
        prefix
            .join("drive_c/users")
            .join(user)
            .join("Saved Games/Standin")
    };
    let make = |bench: &Bench, id: &str| {
        // Hydra may still be cleaning up after the last run
        let gone = || {
            let _ = std::fs::remove_dir_all(bench.prefix(id));
            std::thread::sleep(Duration::from_secs(3));
            !bench.prefix(id).exists()
        };
        wait("the prefix is gone", 60, gone);
        hide_windows_of(bench, id, &game);
        bench.game(id, &game, json!({ "title": id }));
    };
    let playing = steam_folder.ancestors().nth(4).unwrap().join("playing");
    let ended = |bench: &Bench, id: &str| {
        wait("the library is as before", 90, || !playing.exists());
        bench.wait_quiet(id, 90);
        wait("the client is free", 60, || steam::state() == State::Ready);
    };
    // `during` happens while the game runs
    let play = |bench: &Bench, id: &str, during: &dyn Fn()| {
        bench.start(id, "--game 5");
        during();
        ended(bench, id);
        story()
    };
    let killed = |bench: &Bench, id: &str| {
        bench.start(id, "--game 300");
        let runtime = mac_wine::Runtime::current().unwrap();
        let status = Command::new(runtime.root.join("bin/wineserver"))
            .arg("-k9")
            .env("WINEPREFIX", bench.prefix(id))
            .status();
        assert!(status.unwrap().success());
        ended(bench, id);
        assert!(!story().contains("steam ends"), "it was killed");
    };
    let nothing = || {};

    // the first start ever, and one more
    let started = Instant::now();
    for _ in 0..2 {
        play(bench, "owned", &nothing);
        assert_eq!(names(&saves(bench, "owned")), ["a.sav", "b.sav"]);
        assert_eq!(names(&cloud), ["a.sav", "b.sav"]);
    }
    bench.pass("the cloud's saves come down, and stay", started);

    // a killed run, then a prefix that has none of the files
    let started = Instant::now();
    killed(bench, "owned");
    make(bench, "second");
    let told = play(bench, "second", &nothing);
    assert_eq!(names(&cloud), ["a.sav", "b.sav"], "{told}");
    assert_eq!(names(&saves(bench, "second")), ["a.sav", "b.sav"]);
    bench.pass("a new prefix after a killed run deletes no saves", started);

    // the killed run made a save, which its own prefix still has
    let started = Instant::now();
    std::fs::write(saves(bench, "owned").join("c.sav"), "new").unwrap();
    let told = play(bench, "owned", &nothing);
    assert_eq!(names(&cloud), ["a.sav", "b.sav", "c.sav"], "{told}");
    bench.pass("a killed run's save still gets to the cloud", started);

    let started = Instant::now();
    let deleted = saves(bench, "owned").join("a.sav");
    play(bench, "owned", &|| std::fs::remove_file(&deleted).unwrap());
    assert_eq!(names(&cloud), ["b.sav", "c.sav"]);
    let told = play(bench, "owned", &nothing);
    assert_eq!(names(&saves(bench, "owned")), ["b.sav", "c.sav"], "{told}");
    bench.pass(
        "a save that is deleted in the game leaves the cloud",
        started,
    );

    let started = Instant::now();
    killed(bench, "owned");
    make(bench, "owned");
    let told = play(bench, "owned", &nothing);
    assert_eq!(names(&cloud), ["b.sav", "c.sav"], "{told}");
    assert_eq!(names(&saves(bench, "owned")), ["b.sav", "c.sav"]);
    bench.pass(
        "a reset prefix after a killed run deletes no saves",
        started,
    );

    // Close gives Steam the time for its last sync, so nothing counts as cut off
    let started = Instant::now();
    bench.start("owned", "--game 300");
    let made = saves(bench, "owned").join("d.sav");
    std::fs::write(&made, "just before Close").unwrap();
    bench.close("owned");
    ended(bench, "owned");
    let told = story();
    assert!(told.ends_with("steam ends\n"), "{told}");
    assert_eq!(names(&cloud), ["b.sav", "c.sav", "d.sav"], "{told}");
    let user = saves(bench, "owned");
    let user = user.ancestors().nth(2).unwrap();
    let number = std::fs::read_to_string(user.join("AppData/Local/hydra-steam-cloud.txt"));
    let number = number.unwrap().split(' ').next().unwrap().to_string();
    let marks = names(&playing.with_file_name("cloud").join("unfinished"));
    assert!(!marks.contains(&format!("{number}-4242")), "{marks:?}");
    make(bench, "second");
    play(bench, "second", &nothing);
    assert_eq!(names(&cloud), ["b.sav", "c.sav", "d.sav"]);
    let deleted = saves(bench, "second").join("d.sav");
    play(bench, "second", &|| std::fs::remove_file(&deleted).unwrap());
    assert_eq!(names(&cloud), ["b.sav", "c.sav"]);
    std::fs::remove_file(&made).unwrap();
    bench.pass("Close brings the last save to the cloud first", started);

    // Steam goes down in its last sync, then while it downloads
    let started = Instant::now();
    std::fs::write(steam_folder.join("crash.txt"), "exit").unwrap();
    let told = play(bench, "owned", &nothing);
    assert!(told.contains("steam crashes"), "{told}");
    make(bench, "second");
    std::fs::write(steam_folder.join("crash.txt"), "start").unwrap();
    let answer = bench.launch("second", "--game 5");
    assert!(!matches!(answer, Ok(Launch::Started(_))), "{answer:?}");
    ended(bench, "second");
    let told = story();
    assert!(told.contains("steam crashes"), "{told}");
    assert_eq!(
        names(&saves(bench, "second")),
        ["b.sav"],
        "only one arrived"
    );
    for id in ["second", "owned"] {
        let told = play(bench, id, &nothing);
        assert_eq!(names(&cloud), ["b.sav", "c.sav"], "{id}: {told}");
        assert_eq!(names(&saves(bench, id)), ["b.sav", "c.sav"], "{id}");
    }
    bench.pass("a crash in the middle of a sync deletes no saves", started);
    std::fs::remove_dir_all(&cloud).unwrap();
}

/// From the settings to the end of the game, with a stand-in for Steam.
fn steam_standin(bench: &mut Bench) {
    use hydra_launch::{SteamProblem, launch_game_without_steam};
    use mac_wine::steam::{self, State};
    use std::os::unix::fs::PermissionsExt;

    // SAFETY: only the watcher's threads are there, which read no variables.
    unsafe {
        std::env::remove_var("HYDRA_STEAM");
        std::env::set_var("HYDRA_STEAM_WAIT", "12");
    }
    let folder = bench.work.join("data/mac-wine/steam-client");
    let x86 = "drive_c/Program Files (x86)";
    let steam_folder = folder.join("prefix").join(x86).join("Steam");
    let story = || {
        let text = std::fs::read_to_string(steam_folder.join("standin.log")).unwrap_or_default();
        let _ = std::fs::remove_file(steam_folder.join("standin.log"));
        text
    };
    let sign_in_takes =
        |seconds: &str| std::fs::write(steam_folder.join("standin.txt"), seconds).unwrap();
    let refused = |problem| Ok(Launch::Unsupported(Unsupported::Steam(problem)));
    let with_steam = |title: &str| json!({ "shop": "steam", "macWineSteam": true, "title": title });
    let program = compile_source("steam.c", &bench.work, "x86_64-w64-mingw32-clang", "g.exe");
    let without = |bench: &Bench, id: &str, game: &Path| {
        let game = game.to_str().unwrap();
        launch_game_without_steam(&bench.db, "custom", id, game, Some("--game 3"))
    };

    // not installed
    let started = Instant::now();
    let game = place(&program, bench.work.join("first game"), "first.exe");
    let other = place(&program, bench.work.join("other game"), "other.exe");
    bench.game("first", &game, with_steam("First Game"));
    assert_eq!(steam::state(), State::Missing);
    let answer = bench.launch("first", "--game 3");
    assert_eq!(answer, refused(SteamProblem::NotInstalled));
    assert!(
        !bench.prefix("first").exists(),
        "asked before anything else"
    );
    assert!(!folder.exists(), "nothing is installed by itself");
    bench.pass("a game says that Steam isn't installed", started);

    hide_windows_of(bench, "first", &game);
    hide_windows_of(bench, "other", &other);
    bench.game("first", &game, with_steam("First Game"));
    bench.game("other", &other, with_steam("Other Game"));

    // installed, nobody signed in, and a folder that others can read
    let started = Instant::now();
    install_standin(&bench.work, &folder);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    sign_in_takes("3");
    assert_eq!(steam::state(), State::SignedOut);
    let answer = bench.launch("first", "--game 3");
    assert_eq!(answer, refused(SteamProblem::SignIn));
    bench.pass("a game says that nobody is signed in", started);

    // the user signs in and quits; something of Steam stays behind
    let started = Instant::now();
    steam::open();
    wait("Steam's window", 30, || steam::state() == State::Open);
    let answer = bench.launch("first", "--game 3");
    assert_eq!(answer, refused(SteamProblem::SignIn));
    wait("the login", 90, || steam::state() == State::Ready);
    assert_eq!(
        story(),
        "service of 32 bits\nsteam starts: service running\nsteam asks for a name and a password\nsteam is signed in\nsteam ends\n"
    );
    assert!(LOGGED.lock().unwrap().contains("ending its session"));
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let excluded = Command::new("/usr/bin/tmutil")
        .arg("isexcluded")
        .arg(&folder)
        .output()
        .unwrap();
    let excluded = String::from_utf8(excluded.stdout).unwrap();
    assert!(excluded.contains("[Excluded]"), "{excluded}");
    bench.pass("signing in makes Steam ready, in a private folder", started);

    // the whole launch
    let started = Instant::now();
    let pid = bench.start("first", "--game 12");
    assert_eq!(steam::state(), State::InUse);
    assert_eq!(
        hydra_launch::game_with_steam(&bench.db).as_deref(),
        Some("First Game")
    );
    let answer = bench.launch("other", "--game 3");
    assert_eq!(answer, refused(SteamProblem::Busy));
    // a removal has to wait for the game
    steam::remove_now();
    wait("the refused removal", 30, || {
        steam::state() != State::Removing
    });
    assert_eq!(steam::state(), State::InUse);
    // the other one plays without it meanwhile
    match without(bench, "other", &other) {
        Ok(Launch::Started(Some(pid))) => wait_ended("the other game", pid),
        answer => panic!("{answer:?}"),
    }
    wait_ended("the game", pid);
    bench.wait_quiet("first", 60);
    bench.wait_quiet("other", 60);
    wait("the client is free", 10, || steam::state() == State::Ready);
    let alone = std::fs::read_to_string(other.with_file_name("standin.log")).unwrap();
    assert_eq!(
        alone,
        "game starts: app none, user 0, steam is off\ngame ends: steam is off\n"
    );
    assert_eq!(
        story(),
        "service of 32 bits\nsteam starts silently: service running\nsteam is signed in\n\
         game starts: app first, user 1234, steam runs\ngame ends: steam runs\nsteam ends\n"
    );
    bench.pass("Steam starts before its game and ends after it", started);

    // closing the game in Hydra ends Steam as well, in another prefix: one that
    // an older Hydra linked for the wrong user, so that Steam asked to sign in
    let started = Instant::now();
    let login = "AppData/Local/Steam";
    let users = |prefix: &Path| prefix.join("drive_c/users");
    let user = hydra_core::wine::own_user_folder(&bench.prefix("other")).unwrap();
    let own = users(&bench.prefix("other")).join(&user).join(login);
    let wrong = users(&bench.prefix("other")).join("Default").join(login);
    std::fs::create_dir_all(wrong.parent().unwrap()).unwrap();
    let shared = users(&folder.join("prefix"));
    std::os::unix::fs::symlink(shared.join("Default").join(login), &wrong).unwrap();
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("own.txt"), ACCOUNT).unwrap();
    bench.start("other", "--game 60");
    assert!(wrong.symlink_metadata().is_err());
    assert_eq!(own.read_link().unwrap(), shared.join(&user).join(login));
    assert_eq!(
        hydra_launch::game_with_steam(&bench.db).as_deref(),
        Some("Other Game")
    );
    wait("the other game", 30, || {
        let told = std::fs::read_to_string(steam_folder.join("standin.log"));
        told.is_ok_and(|told| told.contains("game starts"))
    });
    bench.close("other");
    bench.wait_quiet("other", 60);
    assert_eq!(steam::state(), State::Ready);
    let told = story();
    assert!(told.contains("app other, user 1234, steam runs"), "{told}");
    assert!(told.ends_with("steam ends\n"), "{told}");
    bench.pass("closing the game ends Steam in another prefix", started);

    // no login in time, and then without Steam
    let started = Instant::now();
    // a killed Steam left its user there, which is nobody's login now
    let killed = |prefix: &Path| {
        for (name, number) in [("ActiveUser", "0x1234"), ("pid", "0x20")] {
            let active = r"HKCU\Software\Valve\Steam\ActiveProcess";
            let kind = "REG_DWORD";
            let left = [
                "reg", "add", active, "/v", name, "/t", kind, "/d", number, "/f",
            ];
            wine_in(prefix, &left);
        }
    };
    killed(&bench.prefix("first"));
    sign_in_takes("-1");
    let answer = bench.launch("first", "--game 3");
    assert_eq!(answer, refused(SteamProblem::TooSlow));
    bench.wait_quiet("first", 30);
    assert_eq!(steam::state(), State::Ready);
    story();
    match without(bench, "first", &game) {
        Ok(Launch::Started(Some(pid))) => wait_ended("the game", pid),
        answer => panic!("{answer:?}"),
    }
    bench.wait_quiet("first", 60);
    assert_eq!(
        story(),
        "game starts: app none, user 0, steam is off\ngame ends: steam is off\n"
    );
    bench.pass(
        "a slow Steam is given up, and the game runs without it",
        started,
    );

    // the user stays signed in all the same, in the game's prefix and in the
    // client's own
    let started = Instant::now();
    let home = folder.join("prefix");
    let remembered = |prefix: &Path| {
        let registry = std::fs::read_to_string(prefix.join("user.reg")).unwrap();
        registry.contains(&format!(r#""AutoLoginUser"="{ACCOUNT}""#))
    };
    sign_in_takes("1");
    killed(&bench.prefix("first"));
    bench.start("first", "--game 3");
    bench.wait_quiet("first", 90);
    let told = story();
    assert!(told.contains("steam is signed in"), "{told}");
    assert!(!told.contains("asks"), "{told}");
    assert!(remembered(&bench.prefix("first")) && remembered(&home));
    killed(&home);
    steam::open();
    wait("Steam's window", 60, || steam::state() == State::Open);
    wait("Steam's end", 90, || steam::state() == State::Ready);
    let told = story();
    assert!(told.contains("steam is signed in"), "{told}");
    assert!(!told.contains("asks"), "{told}");
    assert!(remembered(&home));
    bench.pass("the user stays signed in after a killed Steam", started);

    started_by_steam(bench, &program, &steam_folder, &story);
    cloud_saves(bench, &program, &steam_folder, &story);

    // removed: the login, the links, and the account's name in the prefixes
    let started = Instant::now();
    let save = bench.prefix("first").join(x86).join("save.txt");
    std::fs::write(&save, "saved").unwrap();
    let prefixes = bench.work.join("data/wine-prefixes");
    assert!(!files_with_the_account(&prefixes).is_empty());
    steam::remove_now();
    assert_eq!(steam::state(), State::Removing);
    wait("the removal", 120, || steam::state() == State::Missing);
    assert!(!folder.exists());
    for id in ["first", "other"] {
        let link = bench.prefix(id).join(x86).join("Steam");
        assert!(link.symlink_metadata().is_err(), "{}", link.display());
        assert!(!bench.has_server(id));
    }
    assert_eq!(std::fs::read_to_string(&save).unwrap(), "saved");
    assert_eq!(files_with_the_account(&bench.work), [] as [PathBuf; 0]);
    let answer = bench.launch("first", "--game 3");
    assert_eq!(answer, refused(SteamProblem::NotInstalled));
    bench.pass("removing Steam leaves nothing of the login", started);
    assert!(!LOGGED.lock().unwrap().contains(ACCOUNT));
}
