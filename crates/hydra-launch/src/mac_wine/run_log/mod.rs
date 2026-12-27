//! The log of each run of a Windows game, for whoever has to find out why it
//! didn't work or ran badly. A folder per run in `<userData>/mac-runs`:
//!
//! - `summary.json`: everything in short, for programs;
//! - `hydra.log`: what Hydra did and decided, and why;
//! - `wine.log`, `wine-late*.log`: what Wine and the renderers printed, the
//!   start and the end of it, with repeated lines counted instead of kept;
//! - `game-output.log`: what the game printed. An export leaves it out;
//! - `performance.jsonl`: a line a second about the Mac and the game's
//!   processes, and one about each second with a picture;
//! - `renderer-*.log`: files that a renderer insists on writing itself.
//!
//! Personal data is taken out before anything is written (`redact`). What
//! others write themselves goes to `.raw` first, and is deleted with the
//! run's end. Old runs are deleted, and nothing is ever sent anywhere:
//! `export` makes a file that the user can send.

pub mod counters;
pub mod facts;
pub mod frames;
pub(super) mod gpu;
pub mod output;
pub mod redact;

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use super::{Program, desktop};
use counters::{GROUPS, Group, SystemMeter, Tracker};
use frames::{Frames, round};
use output::{Clues, OWN_FILE, Output};
use redact::Redactor;

const SCHEMA: u32 = 1;
const SUMMARY_FILE: &str = "summary.json";
const EVENTS_FILE: &str = "hydra.log";
const PERFORMANCE_FILE: &str = "performance.jsonl";
/// Records that others write, not cleaned yet.
const RAW_FOLDER: &str = ".raw";
const EXIT_VARIABLE: &str = "HYDRA_EXIT_LOG";
/// One folder for each prefix: its server outlives a run, and stays with the
/// folder it started with.
const EXITS_PREFIX: &str = "exits-";

/// Runs kept: so many, so much, so long.
const KEPT_RUNS: usize = 20;
const KEPT_BYTES: u64 = 300 << 20;
const KEPT_TIME: Duration = Duration::from_secs(30 * 24 * 3600);
/// About eleven hours.
const PERFORMANCE_SIZE: u64 = 20 << 20;
const RENDERER_LOG_SIZE: u64 = 2 << 20;
/// Of each of Hydra's own logs in an export.
const HYDRA_LOG_SIZE: u64 = 1 << 20;

const TICK: Duration = Duration::from_secs(1);
/// The summary is written again this often, for a run whose end is never seen.
const SAVE_TICKS: u64 = 30;
/// Looks in a row without a program of the game: a launcher may be on its way
/// to the next one.
const GONE_TICKS: u32 = 4;
/// macOS writes its crash reports a little later.
const REPORT_DELAY: Duration = Duration::from_secs(4);
/// A picture that stands this long gets a line in Hydra's log, so often.
const FROZEN_MS: f64 = 5_000.0;
const FREEZES_TOLD: u32 = 10;
/// Without any new frame for this long, too. Many games take less to load.
const SILENT_MS: f64 = 15_000.0;
/// An error after this long comes from a game that ran.
const EARLY: Duration = Duration::from_secs(60);
/// A program that ends without an error this soon wasn't played.
const AT_ONCE: Duration = Duration::from_secs(15);

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

/// `<userData>/mac-runs`.
pub fn folder() -> Option<PathBuf> {
    Some(hydra_db::paths::native_user_data()?.join("mac-runs"))
}

fn exits_in(root: &Path, prefix: &Path) -> PathBuf {
    let name = prefix.to_string_lossy();
    let digest = super::runtime::digest(&[name.as_bytes()]);
    root.join(RAW_FOLDER)
        .join(format!("{EXITS_PREFIX}{digest}"))
}

/// Makes the folder in which the prefix's server writes how programs ended.
pub fn make_exit_folder(prefix: &Path) {
    let made = folder().map(|root| {
        create_folder(&root)?;
        create_folder(&root.join(RAW_FOLDER))?;
        create_folder(&exits_in(&root, prefix))
    });
    if let Some(Err(error)) = made {
        log::warn!("[mac_wine] no record of exits: {error}");
    }
}

/// The variable that names that folder, once it is made.
pub fn exit_variable(prefix: &Path) -> Option<(&'static str, PathBuf)> {
    let folder = exits_in(&folder()?, prefix);
    folder.is_dir().then_some((EXIT_VARIABLE, folder))
}

/// Why a game that was started counts as not started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Hydra couldn't start it, in technical words.
    NotStarted(String),
    /// Files that it needs aren't there.
    MissingFiles(Vec<String>),
    Crashed,
    /// It ended by itself before it was of any use, with this code.
    EndedEarly(Option<i64>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// `shop:objectId`.
    pub key: String,
    /// The run's folder.
    pub folder: PathBuf,
    pub reason: Reason,
    pub anti_cheat: Option<&'static str>,
    /// The renderer preset it ran with.
    pub preset: String,
}

type Listener = Box<dyn Fn(Failure) + Send + Sync>;
static LISTENER: OnceLock<Listener> = OnceLock::new();

/// Who tells the user about a game that failed. The first call wins.
pub fn on_failure(listener: impl Fn(Failure) + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(listener));
}

/// The runs that go on, with their prefixes.
static ACTIVE: Mutex<Vec<(PathBuf, Run)>> = Mutex::new(Vec::new());

fn active() -> MutexGuard<'static, Vec<(PathBuf, Run)>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hydra closes the prefix's game because the user wants it.
pub fn closing(prefix: &Path) {
    for (_, run) in active().iter().filter(|(other, _)| other == prefix) {
        run.note("The user closes the game in Hydra.");
        run.state().closed = true;
    }
}

struct State {
    summary: Map<String, Value>,
    events: Option<File>,
    redactor: Redactor,
    /// The program that Hydra started has ended, with what.
    exit: Option<Exit>,
    closed: bool,
    preset: String,
    anti_cheat: Option<&'static str>,
    /// An installer: whoever started it tells the user how it ended.
    installer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

impl Exit {
    /// Like a shell: 128 and the signal.
    pub fn shell_code(self) -> Option<i32> {
        self.code.or(self.signal.map(|signal| 128 + signal))
    }
}

struct Inner {
    key: String,
    folder: PathBuf,
    raw: PathBuf,
    exits: PathBuf,
    started: Instant,
    started_ms: f64,
    state: Mutex<State>,
    output: Mutex<Option<Output>>,
}

/// The log of one run. Everything about it may fail without the game taking
/// notice.
#[derive(Clone)]
pub struct Run(Arc<Inner>);

/// A file that only this user can read.
fn create(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // one that was there keeps its mode otherwise
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    Ok(file)
}

/// A folder that only this user can open.
fn create_folder(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    create(&part)?.write_all(bytes)?;
    std::fs::rename(&part, path)
}

/// How programs ended that did so after `since` (Unix ms), by pid.
fn exits(raw: &Path, since: f64) -> BTreeMap<u32, Value> {
    let entries = std::fs::read_dir(raw).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let pid = name.strip_prefix("exit-")?.strip_suffix(".json")?;
            let mut bytes = Vec::new();
            let file = File::open(entry.path()).ok()?;
            file.take(4096).read_to_end(&mut bytes).ok()?;
            Some((pid.parse().ok()?, serde_json::from_slice(&bytes).ok()?))
        })
        // a pid comes back after a while
        .filter(|(_, exit): &(u32, Value)| exit["t"].as_f64().is_some_and(|t| t >= since))
        .collect()
}

impl From<Option<std::process::ExitStatus>> for Exit {
    fn from(status: Option<std::process::ExitStatus>) -> Exit {
        use std::os::unix::process::ExitStatusExt;
        Exit {
            code: status.and_then(|status| status.code()),
            signal: status.and_then(|status| status.signal()),
        }
    }
}

impl Run {
    /// None when the log can't be written; the game then runs without.
    pub fn begin(program: &Program<'_>) -> Option<Run> {
        let mut names = redact::names_of_this_mac();
        names
            .accounts
            .extend(program.settings.names.iter().cloned());
        Run::begin_in(&folder()?, program, Redactor::new(&names))
            .inspect_err(|error| log::warn!("[mac_wine] no log of this run: {error}"))
            .ok()
    }

    fn begin_in(
        root: &Path,
        program: &Program<'_>,
        mut redactor: Redactor,
    ) -> std::io::Result<Run> {
        if let Some(folder) = program.executable.parent() {
            redactor.place(folder, "[GAME]");
        }
        if let Some(data) = root.parent() {
            redactor.place(data, "[DATA]");
        }
        let time: String = crate::library_time()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(15)
            .collect();
        let short = uuid::Uuid::new_v4().simple().to_string();
        let id = format!("{time}-{}-{}", super::plain_name(program.key), &short[..4]);
        let (folder, raw) = (root.join(&id), root.join(RAW_FOLDER).join(&id));
        let prefix = super::resolved(program.prefix);
        let exits = exits_in(root, &prefix);
        remove_old(root);
        if !active().iter().any(|(other, _)| *other == prefix) {
            for entry in std::fs::read_dir(&exits).into_iter().flatten().flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        for path in [root, &root.join(RAW_FOLDER), &folder, &raw] {
            create_folder(path)?;
        }
        let game = facts::game(program.executable);
        let events = create(&folder.join(EVENTS_FILE))?;
        let output = Output::new(&folder, redactor.clone());
        let run = Run(Arc::new(Inner {
            key: program.key.to_string(),
            folder,
            raw,
            exits,
            started: Instant::now(),
            started_ms: now_ms(),
            state: Mutex::new(State {
                summary: Map::new(),
                events: Some(events),
                redactor,
                exit: None,
                closed: false,
                preset: String::new(),
                anti_cheat: game.anti_cheat,
                installer: false,
            }),
            output: Mutex::new(Some(output)),
        }));
        let mut about = game.json();
        about["key"] = program.key.into();
        about["file"] = program.executable.to_string_lossy().into();
        run.set("schema", json!(SCHEMA));
        run.set("run", json!(id));
        run.set("status", json!("starting"));
        run.set("started", json!(crate::library_time()));
        run.set(
            "hydra",
            json!({
                "version": hydra_core::config::app_version(),
                "mac_engine": hydra_core::config::mac_engine_label(),
            }),
        );
        run.set("mac", facts::mac());
        run.set("game", about.clone());
        run.note(&format!(
            "{}, in Hydra {}",
            hydra_core::config::mac_engine_label(),
            hydra_core::config::app_version()
        ));
        run.note(&format!("Starting {}", program.executable.display()));
        run.note(&format!("The Mac: {}", facts::mac()));
        run.note(&format!("The program: {about}"));
        if let Some(name) = game.anti_cheat {
            run.note(&format!(
                "The game has an anti-cheat ({name}). It may refuse to run, and the account may be banned."
            ));
        }
        run.save();
        active().push((prefix, run.clone()));
        Ok(run)
    }

    pub fn is_installer(&self) {
        self.state().installer = true;
        self.set("installer", json!(true));
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn output(&self) -> MutexGuard<'_, Option<Output>> {
        self.0.output.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The folder for what the engine and the renderers write themselves.
    pub fn raw(&self) -> &Path {
        &self.0.raw
    }

    pub fn note(&self, text: &str) {
        let time = self.0.started.elapsed().as_secs_f64();
        let mut state = self.state();
        let line = format!("[{time:>8.1} s] {}\n", state.redactor.text(text));
        if let Some(events) = &mut state.events {
            let _ = events.write_all(line.as_bytes());
        }
    }

    fn set(&self, name: &str, value: Value) {
        self.state().summary.insert(name.into(), value);
    }

    /// A choice that nobody made by hand, or one that was, and why.
    pub fn decide(&self, what: &str, choice: &str, reason: &str) {
        self.note(&format!("{what}: {choice}. {reason}"));
        let mut state = self.state();
        let decisions = state
            .summary
            .entry("decisions")
            .or_insert_with(|| json!([]));
        if let Some(decisions) = decisions.as_array_mut() {
            decisions.push(json!({"what": what, "choice": choice, "reason": reason}));
        }
    }

    pub fn engine(&self, runtime: &super::Runtime) {
        let mut state = self.state();
        state.redactor.place(&runtime.root, "[ENGINE]");
        state.redactor.place(&runtime.renderers, "[RENDERERS]");
        drop(state);
        let field = |name: &str| runtime.build_field(name).map(str::to_string);
        self.set(
            "engine",
            json!({
                "id": runtime.id,
                "from": format!("{:?}", runtime.source).to_lowercase(),
                "built": field("built"),
                "wine": field("wine"),
                "wine_patches": field("wine_patch_id"),
                "fex": field("fex"),
                "fex_patches": field("fex_patch_id"),
                "signing": field("signing"),
                "programs": field("pe_archs"),
            }),
        );
        self.note(&format!(
            "The engine: build {} of {}, Wine {}, FEX {}",
            runtime.id,
            field("built").unwrap_or_default(),
            field("wine").unwrap_or_default(),
            field("fex").unwrap_or_default()
        ));
    }

    pub fn renderers(&self, selection: &super::Selection) {
        self.note(&format!("The renderers: {}", selection.versions.join("; ")));
        self.state().preset = selection.preset.clone();
        self.set(
            "renderers",
            json!({"preset": selection.preset, "used": selection.versions}),
        );
        self.save();
    }

    /// The command as it starts. The values of secrets are learned first, so
    /// that they don't come back in what the game prints.
    pub fn command(&self, arguments: &[String], environment: &[(String, String)]) {
        let mut state = self.state();
        let arguments = state.redactor.arguments(arguments);
        let environment: Map<String, Value> = environment
            .iter()
            .map(|(name, value)| {
                let shown = state.redactor.variable(name, value);
                (name.clone(), shown.into())
            })
            .collect();
        let redactor = state.redactor.clone();
        state.summary.insert("arguments".into(), json!(arguments));
        state
            .summary
            .insert("environment".into(), environment.clone().into());
        drop(state);
        if let Some(output) = &mut *self.output() {
            output.learn(redactor);
        }
        self.note(&format!("Arguments: {}", arguments.join(" ")));
        self.note(&format!("Environment: {}", Value::from(environment)));
    }

    /// Where the program prints to, twice.
    pub fn pipe(&self) -> std::io::Result<(std::io::PipeWriter, std::io::PipeWriter)> {
        let (reader, writer) = std::io::pipe()?;
        let second = writer.try_clone()?;
        let run = self.clone();
        std::thread::Builder::new()
            .name("mac-run-output".into())
            .spawn(move || {
                Output::read_all(reader, |line| {
                    if let Some(output) = &mut *run.output() {
                        output.line(line);
                    }
                });
            })?;
        Ok((second, writer))
    }

    /// Hydra couldn't start the program.
    pub fn not_started(&self, error: &super::Error) {
        self.note(&format!("Not started: {error}"));
        self.set("error", json!(error.to_string()));
        let told = matches!(error, super::Error::Prefix(_) | super::Error::Start(_));
        self.end(
            "not started",
            told.then(|| Reason::NotStarted(error.to_string())),
        );
    }

    /// The program that Hydra started ended.
    pub fn exited(&self, exit: Exit) {
        self.note(&match exit {
            Exit {
                code: Some(code), ..
            } => {
                format!("The program that Hydra started ended with code {code}.")
            }
            Exit { signal, .. } => {
                format!("The program that Hydra started was ended by signal {signal:?}.")
            }
        });
        self.state().exit = Some(exit);
    }

    /// Steam's game ended. Steam itself goes on for a while.
    pub fn game_ended(&self) {
        self.note("The game has ended.");
        let none = Exit {
            code: None,
            signal: None,
        };
        self.state().exit.get_or_insert(none);
    }

    /// Watches the game until its last program is gone.
    pub fn follow(&self, pid: u32, game: counters::Game) {
        self.set("status", json!("running"));
        self.note(&format!("Started as process {pid}."));
        self.save();
        let run = self.clone();
        let spawned = std::thread::Builder::new()
            .name("mac-run-watch".into())
            .spawn(move || Watch::new(&run, pid, game).run());
        if let Err(error) = spawned {
            log::warn!("[mac_wine] the run isn't watched: {error}");
        }
    }

    fn save(&self) {
        let state = self.state();
        let mut summary = Value::Object(state.summary.clone());
        state.redactor.json(&mut summary);
        drop(state);
        let written = serde_json::to_vec_pretty(&summary)
            .map_err(std::io::Error::from)
            .and_then(|bytes| write_atomically(&self.0.folder.join(SUMMARY_FILE), &bytes));
        if let Err(error) = written {
            log::warn!("[mac_wine] the run's summary: {error}");
        }
    }

    /// The renderers' own files, cleaned.
    fn keep_renderer_logs(&self) {
        let redactor = self.state().redactor.clone();
        let logs = std::fs::read_dir(self.0.raw.join("renderer"));
        for entry in logs.into_iter().flatten().flatten().take(5) {
            let Ok(text) = tail(&entry.path(), RENDERER_LOG_SIZE) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let name = super::plain_name(name.trim_end_matches(".log"));
            let path = self.0.folder.join(format!("renderer-{name}.log"));
            if let Some(output) = &mut *self.output() {
                output.look_through(&text);
            }
            if let Err(error) = write_clean(&path, &text, &redactor) {
                log::warn!("[mac_wine] {name}: {error}");
            }
        }
    }

    /// Says once that the GPU failed.
    fn tell_gpu_error(&self) {
        let sentence = self.output().as_mut().and_then(|output| {
            let error = output.gpu_error.as_mut().filter(|error| !error.told)?;
            error.told = true;
            Some(error.sentence())
        });
        if let Some(sentence) = sentence {
            self.note(&sentence);
        }
    }

    fn end(&self, status: &str, reason: Option<Reason>) {
        self.keep_renderer_logs();
        self.tell_gpu_error();
        self.set("status", json!(status));
        self.set("ended", json!(crate::library_time()));
        let seconds = self.0.started.elapsed().as_secs_f64();
        self.set("seconds", json!(round(seconds)));
        if let Some(output) = &mut *self.output() {
            output.finish();
            let error = output.gpu_error.as_ref().map(output::GpuError::json);
            self.set("gpu_error", json!(error));
            self.set("lines_folded", json!(output.folded));
            self.set("problems", output.problems());
            self.set("lines_left_out", json!(output.left_out));
        }
        if let Some(reason) = &reason {
            self.set("failure", json!(format!("{reason:?}")));
            self.note(&format!("This counts as a failed start: {reason:?}"));
        }
        self.note(&format!("The run is over: {status}, {seconds:.0} s."));
        self.save();
        self.state().events = None;
        // what is left in the prefix may go on printing
        *self.output() = None;
        let _ = std::fs::remove_dir_all(&self.0.raw);
        active().retain(|(_, run)| !Arc::ptr_eq(&run.0, &self.0));
        if let (Some(reason), Some(listener)) = (reason, LISTENER.get()) {
            let state = self.state();
            let failure = Failure {
                key: self.0.key.clone(),
                folder: self.0.folder.clone(),
                reason,
                anti_cheat: state.anti_cheat,
                preset: state.preset.clone(),
            };
            drop(state);
            listener(failure);
        }
    }
}

/// What a second's numbers of a group add up to over the run.
#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    cpu_ns: u64,
    most_cpu: f64,
    memory: f64,
    most_memory: u64,
    seconds: u64,
    read: u64,
    written: u64,
}

const MB: f64 = 1_048_576.0;

fn megabytes(bytes: u64) -> f64 {
    round(bytes as f64 / MB)
}

struct Watch<'a> {
    run: &'a Run,
    child: u32,
    tracker: Tracker,
    meter: SystemMeter,
    frames: Frames,
    file: Option<File>,
    written: u64,
    sums: HashMap<Group, Sum>,
    seconds: u64,
    cpu: (f64, f64),
    /// Sum, seconds, most.
    gpu: (f64, u64, f64),
    gpu_memory: u64,
    /// Bytes brought back from swap and put there.
    swapped: (u64, u64),
    swap: (Option<u64>, u64),
    pressure: BTreeMap<u64, u64>,
    thermal: BTreeMap<u64, u64>,
    last: Instant,
    /// When the program started: preparing its prefix can take a minute.
    began: Instant,
    /// Whether one of the game's windows gets the keyboard, and for how long.
    in_front: Option<bool>,
    front_seconds: u64,
    behind_seconds: u64,
    /// It is in Hydra's log that the picture stands still, and how often.
    frozen_told: bool,
    /// No new frame since then, and that was told.
    silent_since: Option<f64>,
    silences_told: u32,
    freezes_told: u32,
}

/// Processor time of this thread alone: what the watching costs.
fn thread_time() -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: fills the struct.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

impl<'a> Watch<'a> {
    fn new(run: &'a Run, child: u32, game: counters::Game) -> Watch<'a> {
        Watch {
            run,
            child,
            tracker: Tracker::new(game),
            meter: SystemMeter::new(),
            frames: Frames::new(run.raw()),
            file: create(&run.0.folder.join(PERFORMANCE_FILE)).ok(),
            written: 0,
            sums: HashMap::new(),
            seconds: 0,
            cpu: (0.0, 0.0),
            gpu: (0.0, 0, 0.0),
            gpu_memory: 0,
            swapped: (0, 0),
            swap: (None, 0),
            pressure: BTreeMap::new(),
            thermal: BTreeMap::new(),
            last: Instant::now(),
            began: Instant::now(),
            in_front: None,
            front_seconds: 0,
            behind_seconds: 0,
            frozen_told: false,
            silent_since: None,
            silences_told: 0,
            freezes_told: 0,
        }
    }

    /// A game can go on for long after its last picture.
    fn look_at_the_picture(&mut self) {
        let picture = self.frames.main(&self.game_pids());
        let frozen = picture.and_then(|picture| self.frames.frozen(picture));
        match frozen {
            Some((from, long)) if !self.frozen_told && long >= FROZEN_MS => {
                self.frozen_told = true;
                self.freezes_told += 1;
                if self.freezes_told <= FREEZES_TOLD {
                    let from = (from - self.run.0.started_ms) / 1000.0;
                    self.run.note(&format!(
                        "The picture stands still since {from:.0} s: the game goes on drawing, but macOS shows nothing of it."
                    ));
                }
            }
            None if std::mem::take(&mut self.frozen_told) && self.freezes_told <= FREEZES_TOLD => {
                self.run.note("The picture moves again.");
            }
            _ => {}
        }
    }

    /// A game that shows no new frame hangs, or loads for long.
    fn look_for_new_frames(&mut self) {
        let picture = self.frames.main(&self.game_pids());
        let silent = picture.and_then(|picture| self.frames.silent(picture, now_ms()));
        match (silent, self.silent_since) {
            // when it goes on drawing, the line above says so
            (Some((from, long)), None) if long >= SILENT_MS && !self.frozen_told => {
                self.silent_since = Some(from);
                self.silences_told += 1;
                if self.silences_told <= FREEZES_TOLD {
                    let from = (from - self.run.0.started_ms) / 1000.0;
                    self.run.note(&format!(
                        "No new frame since {from:.0} s. The game hangs, or it loads something."
                    ));
                }
            }
            (None, Some(from)) => {
                self.silent_since = None;
                if self.silences_told <= FREEZES_TOLD {
                    let long = (now_ms() - from) / 1000.0;
                    self.run
                        .note(&format!("New frames come again, after about {long:.0} s."));
                }
            }
            _ => {}
        }
    }

    /// Games stop drawing when another app is in front.
    fn look_at_the_front(&mut self) {
        if !self.tracker.is_playing() {
            return;
        }
        let Some(front) = desktop::front() else {
            return;
        };
        let ours = self.tracker.runs(front);
        self.frames.front(now_ms(), ours);
        if ours {
            self.front_seconds += 1;
        } else {
            self.behind_seconds += 1;
        }
        match (self.in_front, ours) {
            (Some(true), false) => self
                .run
                .note("The game's window isn't in front any more. Many games pause then."),
            (Some(false) | None, true) => self.run.note("The game's window is in front."),
            _ => {}
        }
        self.in_front = Some(ours);
    }

    fn write(&mut self, lines: &[Value]) {
        let Some(file) = &mut self.file else { return };
        let mut text = String::new();
        for line in lines {
            text.push_str(&line.to_string());
            text.push('\n');
        }
        self.written += text.len() as u64;
        let failed = file.write_all(text.as_bytes()).is_err();
        if failed || self.written > PERFORMANCE_SIZE {
            let _ = file.write_all(b"{\"type\":\"full\"}\n");
            self.file = None;
        }
    }

    fn tick(&mut self) {
        let loads = self.tracker.look();
        let passed = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        let system = self.meter.look();
        self.look_at_the_front();
        let mut groups = Map::new();
        for group in GROUPS {
            let Some(load) = loads.get(&group) else {
                continue;
            };
            // of 100 for each core
            let cpu = load.cpu_ns as f64 / 1e7 / passed;
            let sum = self.sums.entry(group).or_default();
            sum.cpu_ns += load.cpu_ns;
            sum.most_cpu = sum.most_cpu.max(cpu);
            sum.memory += load.memory as f64;
            sum.most_memory = sum.most_memory.max(load.memory);
            sum.read += load.read;
            sum.written += load.written;
            sum.seconds += 1;
            let name = serde_json::to_value(group).unwrap_or_default();
            groups.insert(
                name.as_str().unwrap_or_default().into(),
                json!({
                    "processes": load.processes,
                    "cpu": round(cpu),
                    "memory_mb": megabytes(load.memory),
                    "read_mb": megabytes(load.read),
                    "written_mb": megabytes(load.written),
                    "pages_in": load.pages_in,
                }),
            );
        }
        self.seconds += 1;
        if let Some(cpu) = system.cpu_percent {
            self.cpu = (self.cpu.0 + cpu, self.cpu.1.max(cpu));
        }
        if let Some(gpu) = system.gpu_percent {
            self.gpu = (self.gpu.0 + gpu, self.gpu.1 + 1, self.gpu.2.max(gpu));
        }
        self.gpu_memory = self.gpu_memory.max(system.gpu_memory.unwrap_or(0));
        self.swapped.0 += system.swapped_in.unwrap_or(0);
        self.swapped.1 += system.swapped_out.unwrap_or(0);
        if let Some(swap) = system.swap_used {
            self.swap = (self.swap.0.or(Some(swap)), self.swap.1.max(swap));
        }
        for (level, seconds) in [
            (system.memory_pressure, &mut self.pressure),
            (system.thermal, &mut self.thermal),
        ] {
            if let Some(level) = level {
                *seconds.entry(level).or_default() += 1;
            }
        }
        let mut lines = self.frames.read();
        self.look_at_the_picture();
        self.look_for_new_frames();
        self.run.tell_gpu_error();
        lines.push(json!({
            "type": "system",
            "t": now_ms(),
            "cpu": system.cpu_percent.map(round),
            "gpu": system.gpu_percent,
            "gpu_memory_mb": system.gpu_memory.map(megabytes),
            "compressed_mb": system.compressed.map(megabytes),
            "swapped_in_mb": system.swapped_in.map(megabytes),
            "swapped_out_mb": system.swapped_out.map(megabytes),
            "swap_mb": system.swap_used.map(megabytes),
            "memory_pressure": system.memory_pressure,
            "thermal": system.thermal,
            "in_front": self.in_front,
            "processes": groups,
        }));
        self.write(&lines);
    }

    fn game_pids(&self) -> Vec<u32> {
        let everyone = self.tracker.everyone();
        everyone
            .filter(|member| member.group == Group::Game)
            .map(|member| member.pid)
            .collect()
    }

    /// The process that is the game itself: the one with the picture, else
    /// the largest one of the game's own.
    fn main_pid(&self) -> u32 {
        let game = self.game_pids();
        let drawing = self.frames.main(&game).filter(|p| p.drawn() > 0);
        drawing
            .filter(|picture| game.contains(&picture.pid))
            .map(|picture| picture.pid)
            .or_else(|| {
                let members = self.tracker.everyone();
                members
                    .filter(|member| member.group == Group::Game)
                    .max_by_key(|member| member.most_memory)
                    .map(|member| member.pid)
            })
            .unwrap_or(self.child)
    }

    fn performance(&self) -> Value {
        let (start, end) = (self.run.0.started_ms, now_ms());
        let seconds = self.seconds.max(1) as f64;
        let groups: Map<String, Value> = GROUPS
            .into_iter()
            .filter_map(|group| {
                let sum = self.sums.get(&group)?;
                let many = sum.seconds.max(1) as f64;
                let value = json!({
                    "cpu_average": round(sum.cpu_ns as f64 / 1e7 / many),
                    "cpu_most": round(sum.most_cpu),
                    "memory_mb_average": round(sum.memory / many / MB),
                    "memory_mb_most": megabytes(sum.most_memory),
                    "read_mb": megabytes(sum.read),
                    "written_mb": megabytes(sum.written),
                });
                let name = serde_json::to_value(group).ok()?;
                Some((name.as_str()?.to_string(), value))
            })
            .collect();
        let levels = |found: &BTreeMap<u64, u64>, names: &[(u64, &str)]| -> Value {
            let named = found.iter().map(|(level, seconds)| {
                let name = names.iter().find(|(known, _)| known == level);
                let name = name.map_or(level.to_string(), |(_, name)| (*name).to_string());
                (name, json!(seconds))
            });
            Value::Object(named.collect())
        };
        let picture = self.frames.main(&self.game_pids());
        json!({
            // not zero: nothing told
            "picture": picture.map_or(json!("not covered"), |p| self.frames.summary(p, start, end)),
            "pictures_of_other_processes": self.frames.pictures.len().saturating_sub(1),
            "frame_record_full": self.frames.full,
            "seconds_measured": self.seconds,
            "seconds_in_front": self.front_seconds,
            "seconds_behind_other_windows": self.behind_seconds,
            "mac_cpu_average": round(self.cpu.0 / seconds),
            "mac_cpu_most": round(self.cpu.1),
            "gpu_busy_average": (self.gpu.1 > 0).then(|| round(self.gpu.0 / self.gpu.1 as f64)),
            "gpu_busy_most": (self.gpu.1 > 0).then(|| round(self.gpu.2)),
            "gpu_memory_mb_most": (self.gpu_memory > 0).then(|| megabytes(self.gpu_memory)),
            "swapped_in_mb": megabytes(self.swapped.0),
            "swapped_out_mb": megabytes(self.swapped.1),
            "swap_mb_at_start": self.swap.0.map(megabytes),
            "swap_mb_most": megabytes(self.swap.1),
            "memory_pressure_seconds": levels(&self.pressure, &[(1, "normal"), (2, "warning"), (4, "critical")]),
            "thermal_seconds": levels(&self.thermal, &[(0, "nominal"), (1, "moderate"), (2, "heavy"), (3, "trapping"), (4, "sleeping")]),
            "processes": groups,
            "watching_costs_ms_a_second": (thread_time().as_secs_f64() * 1e6 / seconds).round() / 1000.0,
        })
    }

    fn processes(&self) -> Value {
        let mut members: Vec<_> = self.tracker.everyone().collect();
        members.sort_by_key(|member| std::cmp::Reverse(member.most_memory));
        let shown = members.iter().take(40).map(|member| {
            json!({
                "pid": member.pid,
                "program": member.name,
                "group": member.group,
                "cpu_s": round(member.cpu_ns() as f64 / 1e9),
                "memory_mb_most": megabytes(member.most_memory),
                "read_mb": megabytes(member.read()),
            })
        });
        shown.collect()
    }

    fn save(&self) {
        self.run.set("performance", self.performance());
        self.run.set("processes", self.processes());
        self.run.save();
    }

    /// The game's own exit, and whether that was an error.
    fn exit(&self) -> (Value, Option<i64>, bool) {
        let exit = self.run.state().exit;
        let told = exits(&self.run.0.exits, self.run.0.started_ms);
        let main = self.main_pid();
        // a launcher may start its game under another name than its file's,
        // which only the engine tells
        let name = told
            .get(&main)
            .and_then(|exit| exit["program"].as_str().map(str::to_string))
            .or_else(|| {
                let mut members = self.tracker.everyone();
                let member = members.find(|member| member.pid == main)?;
                Some(member.name.clone())
            });
        if let Some(code) = told.get(&main).and_then(|t| t.get("code")?.as_i64()) {
            let how = told[&main].get("how").and_then(Value::as_str);
            let how = ["exit", "terminated", "exception"]
                .into_iter()
                .find(|known| Some(*known) == how);
            // the 0xC... codes are Windows' errors
            let crashed = how == Some("exception") || (code as u32) >> 28 == 0xC;
            let value = json!({
                "program": name, "pid": main, "code": code,
                "hex": format!("0x{:08X}", code as u32), "how": how, "from": "engine",
            });
            return (value, Some(code), crashed);
        }
        match exit.filter(|_| main == self.child) {
            Some(exit) => {
                let code = exit.code.map(i64::from);
                let value = json!({
                    "program": name, "pid": main, "code": code, "signal": exit.signal,
                    "from": "macOS", "note": "only the lowest 8 bits of the Windows code",
                });
                (value, code, exit.signal.is_some())
            }
            None => {
                let value = json!({
                    "program": name, "pid": main, "code": null,
                    "note": "not known: the game was started by another program",
                    "code_of_the_first_program": exit.and_then(|exit| exit.code),
                });
                (value, None, false)
            }
        }
    }

    fn run(mut self) {
        let mut gone = 0;
        let mut ticks = 0_u64;
        loop {
            std::thread::sleep(TICK);
            self.tick();
            ticks += 1;
            if ticks.is_multiple_of(SAVE_TICKS) {
                self.save();
            }
            let started_runs = self.run.state().exit.is_none();
            gone = if started_runs || self.tracker.is_playing() {
                0
            } else {
                gone + 1
            };
            if gone >= GONE_TICKS {
                break;
            }
        }
        std::thread::sleep(REPORT_DELAY);
        let last = self.frames.read();
        self.write(&last);
        let (mut exit, code, crashed) = self.exit();
        let closed = self.run.state().closed;
        if closed {
            exit["ended_by"] = json!("Close game in Hydra, so the code means nothing");
        }
        let programs = self.tracker.everyone().map(|m| m.name.clone()).collect();
        let reports = crash_reports(self.run.0.started_ms, programs);
        self.run.note(&format!("The game's exit: {exit}"));
        if !reports.is_empty() {
            self.run.note(&format!(
                "macOS wrote crash reports: {}",
                reports.join(", ")
            ));
        }
        self.run.set("exit", exit);
        self.run.set("crash_reports", json!(reports));
        let clues = self
            .run
            .output()
            .as_ref()
            .map(|output| output.clues.clone())
            .unwrap_or_default();
        let pictured = self
            .frames
            .main(&self.game_pids())
            .is_some_and(|picture| picture.drawn() > 0);
        let installer = self.run.state().installer;
        let reason = verdict(&End {
            closed,
            time: self.began.elapsed().saturating_sub(REPORT_DELAY),
            code,
            crashed: crashed || !reports.is_empty(),
            pictured,
            clues,
        })
        .filter(|_| !installer);
        self.run.set("closed_by_the_user_in_hydra", json!(closed));
        self.save();
        let status = if reason.is_some() { "failed" } else { "ended" };
        self.run.end(status, reason);
    }
}

/// How a run ended, for the verdict.
#[derive(Clone, Debug, Default)]
struct End {
    closed: bool,
    time: Duration,
    code: Option<i64>,
    crashed: bool,
    pictured: bool,
    clues: Clues,
}

/// Whether the user has to be told, and what. A game that ran for a while may
/// end with any code: many do, and nobody wants to hear about it.
fn verdict(end: &End) -> Option<Reason> {
    let early = end.time < EARLY;
    let bad = end.code.is_some_and(|code| code != 0);
    if end.closed {
        None
    } else if !end.clues.missing.is_empty() && !end.pictured && (bad || early) {
        Some(Reason::MissingFiles(end.clues.missing.clone()))
    } else if end.crashed || (end.clues.crash.is_some() && (bad || !end.pictured)) {
        Some(Reason::Crashed)
    } else if (bad && early) || (!end.pictured && end.time < AT_ONCE) {
        Some(Reason::EndedEarly(end.code))
    } else {
        None
    }
}

/// The names of macOS's reports about programs of this run. They stay where
/// they are, and what they say isn't read.
fn crash_reports(since_ms: f64, programs: Vec<String>) -> Vec<String> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let folder = PathBuf::from(home).join("Library/Logs/DiagnosticReports");
    let since = UNIX_EPOCH + Duration::from_millis(since_ms as u64);
    let mut found: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let modified = entry.metadata().and_then(|m| m.modified());
            modified.is_ok_and(|modified| modified >= since)
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.starts_with("wine")
                || programs
                    .iter()
                    .any(|program| !program.is_empty() && name.starts_with(program))
        })
        .take(20)
        .collect();
    found.sort();
    found
}

fn tail(path: &Path, most: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let cut = length > most;
    file.seek(SeekFrom::Start(length.saturating_sub(most)))?;
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(match text.split_once('\n') {
        // half a line can hide half a name
        Some((_, rest)) if cut => rest.to_string(),
        _ if cut => String::new(),
        _ => text,
    })
}

fn write_clean(path: &Path, text: &str, redactor: &Redactor) -> std::io::Result<()> {
    let mut clean = String::with_capacity(text.len());
    for line in text.replace('\0', "").lines() {
        clean.push_str(&redactor.text(line));
        clean.push('\n');
    }
    create(path)?.write_all(clean.as_bytes())
}

fn size_of_folder(folder: &Path) -> u64 {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

/// The runs, the newest first. Their names begin with the time.
fn runs_in(root: &Path) -> Vec<PathBuf> {
    let mut runs: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| path.join(EVENTS_FILE).exists())
        .collect();
    runs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    runs
}

/// Deletes what is too old or too much, and marks runs whose end nobody saw.
fn remove_old(root: &Path) {
    let going: Vec<PathBuf> = active().iter().map(|(_, r)| r.0.folder.clone()).collect();
    let mut bytes = 0;
    for (index, run) in runs_in(root).into_iter().enumerate() {
        if going.contains(&run) {
            continue;
        }
        bytes += size_of_folder(&run);
        let old = std::fs::metadata(run.join(EVENTS_FILE))
            .and_then(|m| m.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > KEPT_TIME));
        // the new run comes on top
        if index + 1 >= KEPT_RUNS || bytes > KEPT_BYTES || old {
            if let Err(error) = std::fs::remove_dir_all(&run) {
                log::warn!("[mac_wine] an old run stays: {error}");
            }
            continue;
        }
        let path = run.join(SUMMARY_FILE);
        let summary = std::fs::read(&path).ok();
        let summary = summary.and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if let Some(mut summary) = summary
            && matches!(summary["status"].as_str(), Some("running" | "starting"))
        {
            summary["status"] = "not seen to its end".into();
            if let Ok(bytes) = serde_json::to_vec_pretty(&summary) {
                let _ = write_atomically(&path, &bytes);
            }
        }
    }
    let raw = std::fs::read_dir(root.join(RAW_FOLDER));
    for entry in raw.into_iter().flatten().flatten() {
        let used = going
            .iter()
            .any(|run| run.file_name() == Some(&entry.file_name()));
        let exits = entry
            .file_name()
            .to_string_lossy()
            .starts_with(EXITS_PREFIX);
        if !used && !exits {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

const README: &str = "Logs of Windows games in Hydra on macOS.\n\n\
There is a folder for each run of a game. summary.json has everything in short.\n\
hydra.log is what Hydra decided, wine.log what Wine and the renderers printed, and\n\
performance.jsonl has the numbers of each second. The folder hydra has the last\n\
part of Hydra's own logs. What the tester said about a run is in its\n\
summary.json, under tester.\n\n\
What a game printed itself is not in here, as it can hold anything. It is in the\n\
file game-output.log of the run's folder on the Mac.\n\n\
Names, account ids, addresses, tokens and this Mac's name were taken out. Look\n\
through the files before you send them if you want to be sure.\n";

/// Whether there is something to export.
pub fn has_runs() -> bool {
    folder().is_some_and(|root| !runs_in(&root).is_empty())
}

/// How the tester found the last run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    RanWell,
    Problems,
    DidNotStart,
}

impl Rating {
    pub const ALL: [Rating; 3] = [Rating::RanWell, Rating::Problems, Rating::DidNotStart];

    fn text(self) -> &'static str {
        match self {
            Rating::RanWell => "ran well",
            Rating::Problems => "problems",
            Rating::DidNotStart => "did not start",
        }
    }
}

/// The last run of a game, with its summary. An installer isn't one.
fn last_run(root: &Path) -> Option<(PathBuf, Value)> {
    runs_in(root).into_iter().find_map(|run| {
        let summary = std::fs::read(run.join(SUMMARY_FILE)).ok()?;
        let summary: Value = serde_json::from_slice(&summary).ok()?;
        (summary["installer"] != true).then_some((run, summary))
    })
}

/// The key of the game that ran last.
pub fn last_game() -> Option<String> {
    let (_, summary) = last_run(&folder()?)?;
    summary["game"]["key"].as_str().map(str::to_string)
}

/// Keeps what the tester says about the last run with that run. Names are
/// taken out as in `export`.
pub fn rate(rating: Option<Rating>, note: &str, names: &[String]) -> std::io::Result<()> {
    let Some(root) = folder() else { return Ok(()) };
    let mut known = redact::names_of_this_mac();
    known.accounts.extend(names.iter().cloned());
    rate_in(&root, rating, note, &Redactor::new(&known))
}

fn rate_in(
    root: &Path,
    rating: Option<Rating>,
    note: &str,
    redactor: &Redactor,
) -> std::io::Result<()> {
    let note = note.trim();
    if rating.is_none() && note.is_empty() {
        return Ok(());
    }
    let Some((folder, mut summary)) = last_run(root) else {
        return Ok(());
    };
    let said = json!({
        "result": rating.map(Rating::text),
        "note": (!note.is_empty()).then(|| redactor.text(note)),
        "time": crate::library_time(),
    });
    let going = active()
        .iter()
        .find(|(_, run)| run.0.folder == folder)
        .map(|(_, run)| run.clone());
    if let Some(run) = going {
        run.set("tester", said);
        run.save();
        return Ok(());
    }
    summary["tester"] = said;
    let bytes = serde_json::to_vec_pretty(&summary)?;
    write_atomically(&folder.join(SUMMARY_FILE), &bytes)
}

/// Puts every run and the end of Hydra's own logs into one zip. `names` are
/// those of the user's accounts. Sends nothing.
pub fn export(target: &Path, names: &[String]) -> std::io::Result<()> {
    let mut known = redact::names_of_this_mac();
    known.accounts.extend(names.iter().cloned());
    let root = folder().ok_or_else(|| std::io::Error::other("no data folder"))?;
    export_from(
        &root,
        hydra_core::logger::logs_dir(),
        target,
        &Redactor::new(&known),
    )
}

fn export_from(
    root: &Path,
    hydra: Option<&Path>,
    target: &Path,
    redactor: &Redactor,
) -> std::io::Result<()> {
    let part = target.with_extension("zip.part");
    let made = (|| {
        let mut zip = zip::ZipWriter::new(create(&part)?);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut add = |name: String, text: &[u8]| -> std::io::Result<()> {
            zip.start_file(name, options)
                .map_err(std::io::Error::other)?;
            zip.write_all(text)
        };
        // a second time: the log may be from before a name was known
        let clean = |text: String| -> String {
            text.lines()
                .map(|line| redactor.text(line) + "\n")
                .collect()
        };
        add("README.txt".into(), README.as_bytes())?;
        for run in runs_in(root) {
            let name = run.file_name().unwrap_or_default().to_string_lossy();
            for entry in std::fs::read_dir(&run)?.flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                let path = format!("{name}/{file}");
                if file == PERFORMANCE_FILE {
                    // numbers under known names only
                    add(path, &std::fs::read(entry.path())?)?;
                } else if file == SUMMARY_FILE {
                    let bytes = std::fs::read(entry.path())?;
                    if let Ok(mut summary) = serde_json::from_slice(&bytes) {
                        redactor.json(&mut summary);
                        add(path, &serde_json::to_vec_pretty(&summary)?)?;
                    }
                } else if file.ends_with(".log") && file != OWN_FILE {
                    let text = tail(&entry.path(), u64::MAX)?;
                    add(path, clean(text).as_bytes())?;
                }
            }
        }
        for name in ["error.txt", "info.txt", "logs.txt"] {
            let text = hydra.map(|folder| tail(&folder.join(name), HYDRA_LOG_SIZE));
            if let Some(Ok(text)) = text {
                add(format!("hydra/{name}"), clean(text).as_bytes())?;
            }
        }
        zip.finish().map_err(std::io::Error::other)?.sync_all()?;
        std::fs::rename(&part, target)
    })();
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

#[cfg(test)]
mod tests;
