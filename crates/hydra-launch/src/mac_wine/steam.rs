//! Valve's Windows Steam client, for games that need Steam.
//!
//! Steam for Mac can't serve a Windows program, and programs find Steam only
//! in their own Wine session. So the client is installed once, in a prefix of
//! its own, and runs inside the game's prefix from links to that copy. This is
//! `tools/wine/steam.sh` of the runtime, with the same files, so both can use
//! one installation:
//!
//! - `prefix`: the installed client, and the login that Steam keeps in it;
//! - `reg0.reg`..`reg2.reg`, `machine-guid`: what a game's prefix has to know;
//! - `lock`: held while a client runs, whoever started it; `running` names
//!   the prefix. Two clients would damage the shared files;
//! - `linked`: the games' prefixes that have links to it, for `remove_now`;
//! - `cloud`: which prefix has which saves in Steam's cloud, see `cloud.rs`.
//!
//! Whoever can read the folder can use the login. It is the user's alone, and
//! `hydra_db::paths::is_in_mac_steam_client` keeps it out of cloud saves, also
//! through the links in a game's prefix. Nothing here logs what Steam wrote.
//!
//! The user signs in to Steam in Steam's own window. Hydra never asks for,
//! reads or stores a password or a token: it only looks at whether Steam
//! remembers somebody.

mod cloud;
pub mod play;

use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use fs2::FileExt;
use sha2::{Digest, Sha256};

use super::processes::{self, WineProcess};
use super::runtime::Runtime;
use super::{Wine, prefix};
use crate::{SteamProblem, launcher_status, processes as system_processes};

/// Valve's installer. A new one from Valve needs its hash here.
const INSTALLER: &str = "https://cdn.fastly.steamstatic.com/client/installer/SteamSetup.exe";
const INSTALLER_SHA256: &str = "7d3654531c32d941b8cae81c4137fc542172bfa9635f169cb392f245a0a12bcb";
const INSTALLER_MAX: u64 = 64 << 20;
/// What the client takes after its first update, with room to unpack it.
const NEEDED_SPACE: u64 = 3 << 30;

const X86: &str = "drive_c/Program Files (x86)";
const PROGRAM: &str = r"C:\Program Files (x86)\Steam\steam.exe";
const KEYS: [&str; 3] = [
    r"HKLM\Software\Wow6432Node\Valve",
    r"HKCU\Software\Valve",
    r"HKLM\System\CurrentControlSet\Services\Steam Client Service",
];
const COMPUTER: &str = r"HKLM\Software\Microsoft\Cryptography";
const ACTIVE: &str = r"HKCU\Software\Valve\Steam\ActiveProcess";
const DRIVERS: &str = r"HKCU\Software\Wine\Drivers";
/// .NET has to load, only the browser engine Wine would offer is left out.
pub(super) const OVERRIDES: &str = "winemenubuilder.exe=d;mshtml=";
/// Steam writes this once its first window is there.
const READY_LINE: &str = "login window painted";
const SERVICE: &str = "Steam Client Service";
const SERVICE_PROGRAM: &str =
    r#""C:\Program Files (x86)\Common Files\Steam\steamservice.exe" /RunAsService"#;
/// `sc.exe` for 32-bit programs: a service has the bits of who registers it.
const SC: &str = r"C:\windows\syswow64\sc.exe";
/// What Steam wrote in a prefix, which leaves with the client. Games keep
/// their own settings in the keys above these.
const STEAM_KEYS: [&str; 2] = [
    r"HKLM\Software\Wow6432Node\Valve\Steam",
    r"HKCU\Software\Valve\Steam",
];
/// Changes when `link` does more, so that linked prefixes get it too.
const LINK_VERSION: &str = "2";
/// A file in a game's prefix: which login it was linked with.
const LINK_STAMP: &str = "hydra-steam.txt";
/// Where Steam keeps the login, in a user's folder.
const LOGIN: &str = "AppData/Local/Steam";
/// The name of a folder that Hydra moved out of the login's way, with a number.
const ASIDE: &str = "Steam set aside by Hydra ";
/// Runs Steam with the lock until everything in the prefix has ended.
const RUN: &str = r#"printf '%s\n' "$WINEPREFIX" > "$1"; cd "$2" || exit 1; w=$0; shift 2; "$w/wine" steam.exe "$@"; "$w/wineserver" -w"#;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
const SETUP_TIMEOUT: Duration = Duration::from_secs(600);
/// Without a new line in Steam's logs, its first update counts as stuck.
const UPDATE_SILENCE: Duration = Duration::from_secs(600);
/// How long a game waits for Steam, in seconds. As in `steam.sh`.
const WAIT_VARIABLE: &str = "HYDRA_STEAM_WAIT";
const SIGN_IN_WAIT: Duration = Duration::from_secs(90);
/// Steam closes its window for a moment when it updates itself.
const WINDOW_GONE: Duration = Duration::from_secs(15);
const STOP_WAIT: Duration = Duration::from_secs(20);
/// Steam syncs the game's saves before it quits. One that is cut off then can
/// take saves for deleted the next time.
const QUIT_WAIT: Duration = Duration::from_secs(60);
const SERVICE_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Problem(SteamProblem),
    /// Something the user can't act on, for the log.
    Broken(String),
}

impl Failure {
    pub fn problem(&self) -> SteamProblem {
        match self {
            Failure::Problem(problem) => *problem,
            Failure::Broken(_) => SteamProblem::Failed,
        }
    }
}

impl From<SteamProblem> for Failure {
    fn from(problem: SteamProblem) -> Failure {
        Failure::Problem(problem)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Problem(problem) => write!(f, "{problem:?}"),
            Failure::Broken(error) => write!(f, "{error}"),
        }
    }
}

fn broken(what: &str) -> impl Fn(std::io::Error) -> Failure {
    move |error| match error.kind() {
        std::io::ErrorKind::StorageFull => SteamProblem::NoSpace(NEEDED_SPACE).into(),
        _ => Failure::Broken(format!("{what}: {error}")),
    }
}

/// Who runs the client now.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Holder {
    Nobody,
    Prefix(PathBuf),
}

/// The one installation.
#[derive(Clone, Debug)]
pub struct Client {
    folder: PathBuf,
    /// Hydra's own folder. One that was chosen isn't deleted.
    managed: bool,
}

impl Client {
    pub fn current() -> Option<Client> {
        Some(Client {
            managed: hydra_db::paths::chosen_mac_steam_client().is_none(),
            folder: hydra_db::paths::mac_steam_client()?,
        })
    }

    /// Only the user may read the folder, and Time Machine leaves it out:
    /// whoever has a copy can use the login, which Wine doesn't protect.
    fn keep_private(&self) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&self.folder)?.permissions().mode();
        if mode & 0o777 != 0o700 {
            let private = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&self.folder, private)?;
        }
        let marked = self.folder.join("not-in-backups");
        if !marked.exists() {
            let status = hydra_core::process::command("/usr/bin/tmutil")
                .arg("addexclusion")
                .arg(&self.folder)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if status.success() {
                std::fs::write(marked, "")?;
            } else {
                log::warn!("[mac_wine] Time Machine may copy Steam's folder: {status}");
            }
        }
        Ok(())
    }

    fn home(&self) -> PathBuf {
        self.folder.join("prefix")
    }

    /// The client's own folder.
    fn steam_folder(&self) -> PathBuf {
        self.home().join(X86).join("Steam")
    }

    fn registry(&self, index: usize) -> PathBuf {
        self.folder.join(format!("reg{index}.reg"))
    }

    /// There while an installation runs, or after one that didn't end.
    fn unfinished(&self) -> PathBuf {
        self.folder.join("installing")
    }

    pub fn is_installed(&self) -> bool {
        !self.unfinished().exists()
            && self.registry(0).is_file()
            && self.steam_folder().join("steam.exe").is_file()
    }

    /// Steam remembers a user. Only whether there is a name is looked at.
    fn remembers_a_user(&self) -> bool {
        std::fs::read(self.home().join("user.reg"))
            .is_ok_and(|bytes| names_a_user(&String::from_utf8_lossy(&bytes)))
    }

    fn lock_file(&self) -> Option<File> {
        File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.folder.join("lock"))
            .ok()
    }

    fn holder(&self) -> Holder {
        // flock(2), like the lockf(1) that holds it
        if self
            .lock_file()
            .is_none_or(|lock| FileExt::try_lock_exclusive(&lock).is_ok())
        {
            return Holder::Nobody;
        }
        let running = std::fs::read_to_string(self.folder.join("running")).unwrap_or_default();
        Holder::Prefix(real(Path::new(running.trim())))
    }

    /// The user's folder name in Wine, which is the same in every prefix.
    fn windows_user(&self) -> Option<String> {
        hydra_core::wine::own_user_folder(&self.home())
    }

    /// Hydra once took another folder, such as `Default`, for the user's: the
    /// login was linked there, and Steam made a folder of its own for the user
    /// and asked to sign in. The link goes, and that folder is set aside.
    fn undo_wrong_links(&self, prefix: &Path, user: &str) -> std::io::Result<()> {
        let (users, shared) = (
            prefix.join("drive_c/users"),
            self.home().join("drive_c/users"),
        );
        let wrong: Vec<PathBuf> = std::fs::read_dir(&users)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| !entry.file_name().eq_ignore_ascii_case(user))
            .map(|entry| entry.path().join(LOGIN))
            .filter(|link| {
                std::fs::read_link(link)
                    .is_ok_and(|target| target.starts_with(&shared) && target.ends_with(LOGIN))
            })
            .collect();
        if wrong.is_empty() {
            return Ok(());
        }
        // first, since the links are what tells whose the folder is
        let own = users.join(user).join(LOGIN);
        if own.symlink_metadata().is_ok_and(|found| found.is_dir()) {
            use std::os::unix::fs::PermissionsExt;
            let aside = (1..)
                .map(|number| own.with_file_name(format!("{ASIDE}{number}")))
                .find(|path| path.symlink_metadata().is_err())
                .unwrap_or_else(|| own.with_file_name(ASIDE));
            // it may hold a login
            std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700))?;
            std::fs::rename(&own, aside)?;
            log::info!("[mac_wine] set aside the Steam folder of the prefix's user");
        }
        for link in wrong {
            std::fs::remove_file(link)?;
        }
        Ok(())
    }

    /// What `undo_wrong_links` set aside: Steam made it for this client's
    /// games, and it may hold a login.
    fn delete_set_aside(prefix: &Path) {
        for user in hydra_core::wine::user_folders(prefix) {
            let local = prefix
                .join("drive_c/users")
                .join(user)
                .join("AppData/Local");
            for entry in std::fs::read_dir(local).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().starts_with(ASIDE)
                    && entry.file_type().is_ok_and(|kind| kind.is_dir())
                    && let Err(error) = std::fs::remove_dir_all(entry.path())
                {
                    log::warn!("[mac_wine] {}: {error}", entry.path().display());
                }
            }
        }
    }

    /// The folders a game's prefix shares, relative to it.
    fn shared_folders(&self) -> Result<[String; 3], Failure> {
        let user = self
            .windows_user()
            .ok_or_else(|| Failure::Broken("Steam's prefix has no user".into()))?;
        Ok([
            format!("{X86}/Steam"),
            format!("{X86}/Common Files/Steam"),
            format!("drive_c/users/{user}/{LOGIN}"),
        ])
    }

    /// The games' prefixes that have links to the client.
    fn linked(&self) -> Vec<PathBuf> {
        std::fs::read_to_string(self.folder.join("linked"))
            .unwrap_or_default()
            .lines()
            .map(PathBuf::from)
            .collect()
    }

    fn remember_linked(&self, prefix: &Path) -> std::io::Result<()> {
        if self.linked().iter().any(|known| known == prefix) {
            return Ok(());
        }
        let mut list = File::options()
            .create(true)
            .append(true)
            .open(self.folder.join("linked"))?;
        writeln!(list, "{}", prefix.display())
    }

    /// Takes the links out of a game's prefix again, and nothing else.
    fn unlink_folders(&self, prefix: &Path) {
        if let Some(user) = self.windows_user()
            && let Err(error) = self.undo_wrong_links(prefix, &user)
        {
            log::warn!("[mac_wine] {}: {error}", prefix.display());
        }
        for folder in self.shared_folders().into_iter().flatten() {
            let link = prefix.join(&folder);
            if std::fs::read_link(&link).is_ok_and(|target| target == self.home().join(&folder))
                && let Err(error) = std::fs::remove_file(&link)
            {
                log::warn!("[mac_wine] {}: {error}", link.display());
            }
        }
    }

    /// Links the client into a game's prefix. An installation of the
    /// prefix's own is left alone, and reported.
    fn link_folders(&self, prefix: &Path) -> Result<(), Failure> {
        if let Some(user) = self.windows_user() {
            self.undo_wrong_links(prefix, &user)
                .map_err(broken("wrong links"))?;
        }
        for folder in self.shared_folders()? {
            let (shared, link) = (self.home().join(&folder), prefix.join(&folder));
            if std::fs::read_link(&link).is_ok_and(|target| target == shared) {
                continue;
            }
            if link.symlink_metadata().is_ok() {
                // a folder without anything in it is nobody's Steam
                std::fs::remove_dir(&link).map_err(|_| SteamProblem::OwnCopy)?;
            }
            let failed = broken("link");
            if let Some(parent) = link.parent() {
                std::fs::create_dir_all(parent).map_err(&failed)?;
            }
            std::os::unix::fs::symlink(&shared, &link).map_err(&failed)?;
        }
        Ok(())
    }

    /// A program of the client itself, not a game in its library, nor one of
    /// Wine's in the client's own prefix.
    fn runs(&self, process: &WineProcess) -> bool {
        let folder = real(&self.folder);
        !process.system
            && processes::starts_with_ignoring_case(&process.program, &folder)
            && !process
                .program
                .components()
                .any(|part| part.as_os_str().eq_ignore_ascii_case("steamapps"))
    }
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Whether a prefix's `user.reg` has a name in `AutoLoginUser`.
fn names_a_user(registry: &str) -> bool {
    registry
        .lines()
        .skip_while(|line| !line.starts_with(r"[Software\\Valve\\Steam]"))
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.strip_prefix(r#""AutoLoginUser"=""#))
        .any(|name| name != "\"")
}

/// The programs of the client among a prefix's processes.
pub(super) fn is_client(process: &WineProcess) -> bool {
    Client::current().is_some_and(|client| client.runs(process))
}

/// A prefix as Steam wants it, without the game's renderers.
fn wine_for(runtime: &Runtime, prefix: &Path) -> Wine {
    Wine {
        root: runtime.root.clone(),
        prefix: prefix.to_path_buf(),
        environment: vec![("WINEDLLOVERRIDES".into(), OVERRIDES.into())],
    }
}

/// Runs a program to its end, and gives what it printed.
fn run(wine: &Wine, arguments: &[&str], timeout: Duration) -> Result<String, Failure> {
    // a pipe would stay open in whatever Wine leaves running
    let path = std::env::temp_dir().join(format!("hydra-steam-{}", uuid::Uuid::new_v4()));
    let output = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(broken("output"))?;
    let mut command = hydra_core::process::command(wine.program());
    wine.configure(&mut command);
    command
        .args(arguments)
        .current_dir(&wine.prefix)
        .stdout(output);
    let result = (|| {
        let mut child = command.spawn().map_err(broken("wine"))?;
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait().map_err(broken("wine"))? {
                Some(status) if status.success() => break,
                Some(status) => {
                    let what = arguments[..arguments.len().min(3)].join(" ");
                    return Err(Failure::Broken(format!("{what}: {status}")));
                }
                None if Instant::now() > deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::Broken(format!("{} timed out", arguments[0])));
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        let bytes = std::fs::read(&path).map_err(broken("output"))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })();
    let _ = std::fs::remove_file(&path);
    result
}

/// A value of the registry of a prefix.
fn value(wine: &Wine, key: &str, name: &str) -> Option<String> {
    let output = run(wine, &["reg", "query", key, "/v", name], COMMAND_TIMEOUT).ok()?;
    output.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some(name)).then(|| words.nth(1).map(str::to_string))?
    })
}

fn signed_in(wine: &Wine) -> bool {
    value(wine, ACTIVE, "ActiveUser").is_some_and(|id| id != "0x0")
}

/// A client that was killed leaves its process and its user in `ACTIVE`, which
/// would pass for a login of the one that starts next. Only these two numbers
/// are cleared. What Steam remembers of the user is elsewhere and stays.
fn clear_active_process(wine: &Wine) -> Result<(), Failure> {
    if !signed_in(wine) {
        return Ok(());
    }
    for name in ["ActiveUser", "pid"] {
        let zero = [
            "reg",
            "add",
            ACTIVE,
            "/v",
            name,
            "/t",
            "REG_DWORD",
            "/d",
            "0",
            "/f",
        ];
        run(wine, &zero, COMMAND_TIMEOUT)?;
    }
    Ok(())
}

/// Ends the session, which writes the registry.
fn end_session(wine: &Wine) {
    for argument in ["-k", "-w"] {
        let mut command = hydra_core::process::command(wine.root.join("bin/wineserver"));
        wine.configure(&mut command);
        // -k answers with 1 when none was running
        let _ = command.arg(argument).status();
    }
}

/// Holds Hydra's own work on the client's files together.
static WORK: Mutex<()> = Mutex::new(());

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the client in a prefix. The child ends when everything in the
/// prefix has ended, or with 75 when another client runs.
fn spawn(client: &Client, wine: &Wine, arguments: &[&str]) -> Result<Child, Failure> {
    let mut command = hydra_core::process::command("/usr/bin/lockf");
    wine.configure(&mut command);
    command
        .args(["-k", "-t", "0"])
        .arg(client.folder.join("lock"))
        .args(["/bin/sh", "-c", RUN])
        .arg(wine.root.join("bin"))
        .arg(client.folder.join("running"))
        .arg(wine.prefix.join(X86).join("Steam"))
        .args(arguments);
    command.spawn().map_err(broken("lockf"))
}

/// The game's prefix that runs the client.
pub fn used_by() -> Option<PathBuf> {
    let client = Client::current().filter(Client::is_installed)?;
    match client.holder() {
        Holder::Prefix(prefix) if prefix != real(&client.home()) => Some(prefix),
        _ => None,
    }
}

/// For tests that mustn't put saves into the user's cloud, as in
/// `steam-play.sh`: `kill` ends Steam at once after the game. That gives it no
/// time to sync, but is no promise: only turning the cloud off in Steam is.
const END_VARIABLE: &str = "HYDRA_STEAM_END";

pub(super) fn ends_hard() -> bool {
    std::env::var_os(END_VARIABLE).is_some_and(|how| how == "kill")
}

/// Ends the client in a prefix without asking it.
pub(super) fn kill(client: &Client, prefix: &Path) {
    let deadline = Instant::now() + STOP_WAIT;
    loop {
        let mut left = processes::in_prefix(&system_processes::list(), prefix);
        left.retain(|process| client.runs(process));
        if left.is_empty() || Instant::now() > deadline {
            log::warn!("[mac_wine] Steam was killed, {END_VARIABLE} is set");
            break;
        }
        for process in left {
            let _ = system_processes::kill_hard(process.pid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    changed();
}

/// Asks the client in a prefix to quit, and waits for it. Steam writes its
/// files and syncs the game's saves first.
pub(super) fn quit(root: &Path, prefix: &Path) {
    let Some(client) = Client::current() else {
        return;
    };
    let programs = || -> Vec<WineProcess> {
        let mut all = processes::in_prefix(&system_processes::list(), prefix);
        all.retain(|process| client.runs(process));
        all
    };
    // what a Steam that crashed left behind has nothing to sync
    if !programs().iter().any(is_steam_itself)
        || hydra_core::test_mode::block("Steam shutdown (mac_wine)")
    {
        return;
    }
    // a login that was just made has to be written
    if ends_hard() && real(prefix) != real(&client.home()) {
        kill(&client, prefix);
        return;
    }
    let wine = Wine {
        root: root.to_path_buf(),
        prefix: prefix.to_path_buf(),
        environment: vec![("WINEDLLOVERRIDES".into(), OVERRIDES.into())],
    };
    if let Err(error) = run(&wine, &[PROGRAM, "-shutdown"], STOP_WAIT) {
        log::warn!("[mac_wine] Steam -shutdown: {error}");
    }
    let mut deadline = Instant::now() + QUIT_WAIT;
    let mut ended = false;
    loop {
        let left = programs();
        if !ended && !left.iter().any(is_steam_itself) {
            ended = true;
            // its service can stay
            deadline = Instant::now() + SERVICE_WAIT;
        }
        if left.is_empty() || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(POLL);
    }
    if ended {
        cloud::finished(&client, prefix);
    }
    log::info!("[mac_wine] Steam quit in {}: {ended}", prefix.display());
    changed();
}

/// Saves what a game's prefix needs of the client's registry, if that
/// changed since the last time. The lock is free and `WORK` held.
fn save_registry(client: &Client, wine: &Wine) -> Result<(), Failure> {
    let changed = |path: PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let saved = client.folder.join("saved");
    let written = [
        client.home().join("user.reg"),
        client.home().join("system.reg"),
    ];
    if client.registry(0).is_file()
        && changed(saved.clone()) >= written.into_iter().filter_map(changed).max()
    {
        return Ok(());
    }
    for (index, key) in KEYS.iter().enumerate() {
        let file = format!("Z:{}", client.registry(index).display());
        run(wine, &["reg", "export", key, &file, "/y"], COMMAND_TIMEOUT)?;
    }
    let id = value(wine, COMPUTER, "MachineGuid")
        .ok_or_else(|| Failure::Broken("no MachineGuid".into()))?;
    let failed = broken("machine-guid");
    std::fs::write(client.folder.join("machine-guid"), id).map_err(&failed)?;
    end_session(wine);
    // after the files that this very session wrote
    std::fs::write(saved, format!("{:?}", SystemTime::now())).map_err(&failed)
}

/// Makes the client and its login available in a game's prefix.
fn link(client: &Client, wine: &Wine) -> Result<(), Failure> {
    client
        .remember_linked(&wine.prefix)
        .map_err(broken("linked"))?;
    client.link_folders(&wine.prefix)?;
    let saved = std::fs::read_to_string(client.folder.join("saved")).map_err(broken("login"))?;
    let stamp = format!("{LINK_VERSION} {saved}");
    let done = wine.prefix.join(LINK_STAMP);
    if std::fs::read_to_string(&done).is_ok_and(|text| text == stamp) {
        return Ok(());
    }
    register_service(wine)?;
    for index in 0..KEYS.len() {
        let file = format!("Z:{}", client.registry(index).display());
        run(wine, &["reg", "import", &file], COMMAND_TIMEOUT)?;
    }
    // Steam ties a login to the computer, and all these prefixes are one
    let id = std::fs::read_to_string(client.folder.join("machine-guid"))
        .map_err(broken("machine-guid"))?;
    let set = [
        "reg",
        "add",
        COMPUTER,
        "/v",
        "MachineGuid",
        "/d",
        id.trim(),
        "/f",
    ];
    run(wine, &set, COMMAND_TIMEOUT)?;
    std::fs::write(done, stamp).map_err(broken("link"))
}

/// Tells the prefix about Steam's service. Wine reads its list of services
/// when a session starts, so only the service manager can add one to a session
/// that runs: importing its key isn't enough.
fn register_service(wine: &Wine) -> Result<(), Failure> {
    if run(wine, &["sc", "query", SERVICE], COMMAND_TIMEOUT).is_ok() {
        return Ok(());
    }
    let create = [
        SC,
        "create",
        SERVICE,
        "type=",
        "own",
        "start=",
        "demand",
        "displayname=",
        SERVICE,
        "binpath=",
        SERVICE_PROGRAM,
    ];
    run(wine, &create, COMMAND_TIMEOUT).map(|_| ())
}

/// Another prefix uses the client, for a game or because it is open for
/// signing in.
fn in_the_way(client: &Client, runtime: &Runtime, other: &Path) -> Result<(), SteamProblem> {
    if other == real(&client.home()) {
        // open for signing in, or left open after that
        if !signed_in(&wine_for(runtime, other)) {
            return Err(SteamProblem::SignIn);
        }
    } else if matches!(
        play::stage_of(other),
        Some(play::Stage::Prepares | play::Stage::Plays)
    ) || processes::in_prefix(&system_processes::list(), other)
        .iter()
        .any(|process| !process.system && !client.runs(process))
    {
        return Err(SteamProblem::Busy);
    }
    Ok(())
}

/// Frees the client for `prefix`: quits one that nothing uses any more.
fn free(client: &Client, runtime: &Runtime, prefix: &Path) -> Result<(), Failure> {
    let Holder::Prefix(other) = client.holder() else {
        return Ok(());
    };
    if other == real(prefix) {
        return Ok(());
    }
    free_from(client, runtime, &other)
}

/// Quits the client in `other`, where no game may run.
fn free_from(client: &Client, runtime: &Runtime, other: &Path) -> Result<(), Failure> {
    in_the_way(client, runtime, other)?;
    let wine = wine_for(runtime, other);
    log::info!("[mac_wine] Steam moves from {}", other.display());
    quit(&runtime.root, other);
    end_session(&wine);
    let deadline = Instant::now() + STOP_WAIT;
    while client.holder() != Holder::Nobody {
        if Instant::now() > deadline {
            return Err(SteamProblem::Busy.into());
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

fn sign_in_wait() -> Duration {
    std::env::var(WAIT_VARIABLE)
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .map_or(SIGN_IN_WAIT, Duration::from_secs)
}

/// The game whose start the user stopped while Steam prepared it.
static STOPPED: Mutex<Option<String>> = Mutex::new(None);

/// Gives up the start of a game that Steam hasn't started yet, and closes
/// Steam. The launch then ends as cancelled.
pub fn stop_start(key: &str) {
    log::info!("[mac_wine] the user stops the start of {key} with Steam");
    *guard(&STOPPED) = Some(key.to_string());
}

/// An earlier stop doesn't count for a new start.
pub(super) fn forget_stop(key: &str) {
    guard(&STOPPED).take_if(|stopped| stopped == key);
}

fn is_stopped(key: &str) -> bool {
    guard(&STOPPED).as_deref() == Some(key)
}

/// Starts the client in a game's prefix and waits until it is signed in. The
/// caller holds the prefix.
pub(super) fn start(runtime: &Runtime, prefix: &Path, key: &str) -> Result<(), Failure> {
    let client = Client::current().ok_or(SteamProblem::Failed)?;
    let _work = guard(&WORK);
    launcher_status::send(key, "starting_steam", None);
    client.keep_private().map_err(broken("steam-client"))?;
    let wine = wine_for(runtime, prefix);
    free(&client, runtime, prefix)?;
    if client.holder() != Holder::Nobody && signed_in(&wine) {
        return Ok(());
    }
    if client.holder() == Holder::Nobody {
        save_registry(&client, &wine_for(runtime, &client.home()))?;
        if !client.remembers_a_user() {
            return Err(SteamProblem::SignIn.into());
        }
        link(&client, &wine)?;
        // Steam doesn't start this game, so it has nothing to sync
        cloud::arrange(&client, prefix, None)?;
        clear_active_process(&wine)?;
    }
    let mut steam = spawn(&client, &wine, &["-silent"])?;
    changed();
    let deadline = Instant::now() + sign_in_wait();
    let result = loop {
        if signed_in(&wine) {
            log::info!("[mac_wine] Steam is ready in {}", prefix.display());
            break Ok(());
        }
        // 75: the client runs in this prefix already, and signs in
        match steam.try_wait() {
            Ok(Some(status)) if status.code() != Some(75) => {
                break Err(Failure::Broken(format!("Steam ended: {status}")));
            }
            _ if is_stopped(key) => break Err(SteamProblem::Cancelled.into()),
            _ if Instant::now() > deadline => break Err(SteamProblem::TooSlow.into()),
            _ => std::thread::sleep(POLL),
        }
    };
    if result.is_err() {
        launcher_status::send(key, "steam_stops", None);
        quit(&runtime.root, prefix);
        end_session(&wine);
    }
    std::thread::spawn(move || steam.wait());
    result
}

/// What the settings show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// No Wine here that can run it.
    Unavailable,
    Missing,
    Installing,
    Removing,
    SignedOut,
    /// Steam's own window is open.
    Open,
    /// A game runs with it.
    InUse,
    /// Installed, and it remembers a user.
    Ready,
    Failed(SteamProblem),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Install,
    Remove,
}

struct Job {
    task: Task,
    cancel: Arc<AtomicBool>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static LAST_FAILURE: Mutex<Option<SteamProblem>> = Mutex::new(None);
type Listener = Box<dyn Fn() + Send + Sync>;
static LISTENER: std::sync::OnceLock<Listener> = std::sync::OnceLock::new();

/// Called, on any thread, whenever `state` changed.
pub fn on_change(listener: impl Fn() + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(listener));
}

fn changed() {
    if let Some(listener) = LISTENER.get() {
        listener();
    }
}

fn usable_runtime() -> Option<Runtime> {
    Runtime::current().filter(Runtime::runs_32_bit)
}

pub fn state() -> State {
    let (Some(client), Some(_)) = (Client::current(), usable_runtime()) else {
        return State::Unavailable;
    };
    match guard(&JOB).as_ref().map(|job| job.task) {
        Some(Task::Install) => return State::Installing,
        Some(Task::Remove) => return State::Removing,
        None => {}
    }
    if !client.is_installed() {
        return guard(&LAST_FAILURE).map_or(State::Missing, State::Failed);
    }
    match client.holder() {
        Holder::Prefix(prefix) if prefix == real(&client.home()) => State::Open,
        Holder::Prefix(_) => State::InUse,
        Holder::Nobody if client.remembers_a_user() => State::Ready,
        Holder::Nobody => State::SignedOut,
    }
}

/// Whether `remove` would delete the client. A folder that `HYDRA_STEAM`
/// names isn't Hydra's to delete.
pub fn is_removable() -> bool {
    Client::current().is_some_and(|client| client.managed)
}

/// Does a task on a thread of its own, unless one runs already.
fn work_on(task: Task, run: impl FnOnce(&AtomicBool) -> Result<(), Failure> + Send + 'static) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = guard(&JOB);
        if job.is_some() {
            return;
        }
        *job = Some(Job {
            task,
            cancel: cancel.clone(),
        });
    }
    *guard(&LAST_FAILURE) = None;
    changed();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cancel)))
            .unwrap_or_else(|_| Err(Failure::Broken("it panicked".into())));
        match &result {
            Ok(()) => log::info!("[mac_wine] Steam: {task:?} is done"),
            Err(Failure::Problem(problem)) => log::warn!("[mac_wine] Steam: {problem:?}"),
            Err(Failure::Broken(error)) => log::error!("[mac_wine] Steam: {task:?}: {error}"),
        }
        let problem = match (task, result) {
            (_, Ok(()) | Err(Failure::Problem(SteamProblem::Cancelled))) => None,
            (Task::Install, Err(failure)) => Some(failure.problem()),
            (Task::Remove, Err(_)) => Some(SteamProblem::NotRemoved),
        };
        *guard(&LAST_FAILURE) = problem;
        *guard(&JOB) = None;
        changed();
    });
}

/// Installs the client without waiting for it.
pub fn install_now() {
    if hydra_core::test_mode::block("Steam install (mac_wine)") {
        return;
    }
    work_on(Task::Install, |cancel| {
        let client = Client::current().ok_or(SteamProblem::Failed)?;
        let runtime = usable_runtime().ok_or(SteamProblem::Needs32Bit)?;
        install(&client, &runtime, cancel)
    });
}

pub fn cancel() {
    if let Some(job) = guard(&JOB).as_ref() {
        job.cancel.store(true, Ordering::Relaxed);
    }
}

/// Deletes the client, its login and every game in its library, without
/// waiting for it.
pub fn remove_now() {
    if hydra_core::test_mode::block("Steam removal (mac_wine)") {
        return;
    }
    work_on(Task::Remove, |_| {
        let client = Client::current().ok_or(SteamProblem::Failed)?;
        remove(&client, usable_runtime().as_ref())
    });
}

fn remove(client: &Client, runtime: Option<&Runtime>) -> Result<(), Failure> {
    let _work = guard(&WORK);
    let failed = broken("steam-client");
    let Ok(found) = client.folder.symlink_metadata() else {
        return Ok(());
    };
    if !client.managed || !found.is_dir() {
        let folder = client.folder.display();
        return Err(Failure::Broken(format!("{folder} isn't Hydra's to delete")));
    }
    // held to the end: nothing starts the client meanwhile
    let lock = client.lock_file();
    if lock
        .as_ref()
        .is_none_or(|lock| FileExt::try_lock_exclusive(lock).is_err())
    {
        return Err(SteamProblem::Busy.into());
    }
    let home = client.home();
    if let Some(runtime) = runtime {
        // what an earlier session left behind
        end_session(&wine_for(runtime, &home));
    }
    // from here on it isn't installed, whatever happens
    std::fs::write(client.unfinished(), "").map_err(&failed)?;
    for prefix in client.linked() {
        forget(client, runtime, &prefix);
    }
    if home.exists() {
        std::fs::remove_dir_all(&home).map_err(&failed)?;
    }
    std::fs::remove_dir_all(&client.folder).map_err(&failed)
}

/// Takes the client's links and its keys, which name the account, out of a
/// game's prefix. The login itself is only in the client's folder.
fn forget(client: &Client, runtime: Option<&Runtime>, prefix: &Path) {
    if !prefix.join("drive_c").is_dir() {
        return;
    }
    let _busy = prefix::lock(prefix);
    client.unlink_folders(prefix);
    Client::delete_set_aside(prefix);
    let _ = std::fs::remove_file(prefix.join(LINK_STAMP));
    let Some(runtime) = runtime.filter(|_| prefix::is_ours(prefix)) else {
        return;
    };
    let in_use = processes::server_of(&system_processes::list(), prefix).is_some();
    let wine = wine_for(runtime, prefix);
    let mut commands = vec![vec!["sc", "delete", SERVICE]];
    commands.extend(STEAM_KEYS.map(|key| vec!["reg", "delete", key, "/f"]));
    for command in commands {
        if let Err(error) = run(&wine, &command, COMMAND_TIMEOUT) {
            log::warn!("[mac_wine] {}: {error}", prefix.display());
        }
    }
    if !in_use {
        end_session(&wine);
    }
}

/// What keeps a game from starting with Steam, as far as that is known
/// before.
pub(crate) fn check_ready() -> Result<(), Failure> {
    let client = Client::current().ok_or(SteamProblem::Failed)?;
    let runtime = usable_runtime().ok_or(SteamProblem::Needs32Bit)?;
    if !client.is_installed() {
        return Err(SteamProblem::NotInstalled.into());
    }
    match client.holder() {
        Holder::Prefix(other) => in_the_way(&client, &runtime, &other)?,
        Holder::Nobody if client.remembers_a_user() => {}
        Holder::Nobody => return Err(SteamProblem::SignIn.into()),
    }
    Ok(())
}

/// Opens Steam's own window, to sign in or out. Its login stays when the
/// user ticks "Remember me" there.
pub fn open() {
    if hydra_core::test_mode::block("Steam window (mac_wine)") {
        return;
    }
    std::thread::spawn(|| {
        if let Err(failure) = open_and_wait() {
            log::warn!("[mac_wine] Steam's window: {failure}");
        }
        changed();
    });
}

fn open_and_wait() -> Result<(), Failure> {
    let client = Client::current().filter(Client::is_installed);
    let client = client.ok_or(SteamProblem::NotInstalled)?;
    let runtime = usable_runtime().ok_or(SteamProblem::Needs32Bit)?;
    let wine = wine_for(&runtime, &client.home());
    let work = guard(&WORK);
    client.keep_private().map_err(broken("steam-client"))?;
    if client.holder() == Holder::Prefix(real(&client.home())) {
        return Ok(());
    }
    free(&client, &runtime, &client.home())?;
    // a session that lost its Steam would keep the new one from starting
    end_session(&wine);
    update_home(&runtime, &wine)?;
    cloud::arrange(&client, &wine.prefix, None)?;
    clear_active_process(&wine)?;
    let mut steam = spawn(&client, &wine, &[])?;
    drop(work);
    std::thread::sleep(POLL);
    changed();
    wait_for_window(&client, &wine, &mut steam)?;
    let _work = guard(&WORK);
    if client.holder() == Holder::Nobody {
        save_registry(&client, &wine)?;
    }
    Ok(())
}

/// Until the user quit Steam. Its service can stay behind, and would keep the
/// session, and the lock with it.
fn wait_for_window(client: &Client, wine: &Wine, steam: &mut Child) -> Result<(), Failure> {
    let home = real(&wine.prefix);
    let mut last = Instant::now();
    loop {
        if let Some(status) = steam.try_wait().map_err(broken("Steam"))? {
            log::info!("[mac_wine] Steam's window closed: {status}");
            return Ok(());
        }
        let running = processes::in_prefix(&system_processes::list(), &home)
            .iter()
            .any(|process| client.runs(process) && !is_service(process));
        if running {
            last = Instant::now();
        } else if last.elapsed() > WINDOW_GONE {
            log::info!("[mac_wine] Steam has quit, ending its session");
            end_session(wine);
            let _ = steam.wait();
            return Ok(());
        }
        std::thread::sleep(POLL * 2);
    }
}

fn is_service(process: &WineProcess) -> bool {
    is_named(process, "steamservice.exe")
}

fn is_steam_itself(process: &WineProcess) -> bool {
    is_named(process, "steam.exe")
}

fn is_named(process: &WineProcess, name: &str) -> bool {
    process
        .program
        .file_name()
        .is_some_and(|found| found.eq_ignore_ascii_case(name))
}

/// Makes the client's prefix, or updates it for another runtime. One that
/// `steam.sh` made is used as it is.
fn update_home(runtime: &Runtime, wine: &Wine) -> Result<(), Failure> {
    let _busy = prefix::lock(&wine.prefix);
    if !prefix::is_ours(&wine.prefix) {
        return Ok(());
    }
    prefix::prepare(wine, &runtime.id, || {}).map_err(|e| Failure::Broken(e.to_string()))
}

fn free_space(folder: &Path) -> Option<u64> {
    fs2::available_space(folder).ok()
}

fn download(folder: &Path) -> Result<PathBuf, Failure> {
    let offline = |error: reqwest::Error| {
        log::warn!("[mac_wine] {INSTALLER}: {error}");
        Failure::from(SteamProblem::Network)
    };
    let response = hydra_update::client()
        .get(INSTALLER)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(offline)?;
    let mut bytes = Vec::new();
    response
        .take(INSTALLER_MAX)
        .read_to_end(&mut bytes)
        .map_err(|_| SteamProblem::Network)?;
    check_installer(&bytes)?;
    let path = folder.join("SteamSetup.exe");
    std::fs::write(&path, &bytes).map_err(broken("SteamSetup.exe"))?;
    Ok(path)
}

/// Only the installer that was looked at runs.
fn check_installer(bytes: &[u8]) -> Result<(), Failure> {
    let actual: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual == INSTALLER_SHA256 {
        return Ok(());
    }
    log::error!("[mac_wine] Valve's installer has another SHA-256 now: {actual}");
    Err(SteamProblem::Changed.into())
}

/// Installs the client and lets it update itself, without a window.
fn install(client: &Client, runtime: &Runtime, cancel: &AtomicBool) -> Result<(), Failure> {
    use std::os::unix::fs::DirBuilderExt;
    let _work = guard(&WORK);
    let stopped = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::from(SteamProblem::Cancelled));
        }
        Ok(())
    };
    let (folder, home) = (&client.folder, client.home());
    let failed = broken("steam-client");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .map_err(&failed)?;
    client.keep_private().map_err(&failed)?;
    if home.exists() {
        // nobody signed in to one that never got ready
        if !client.unfinished().exists() {
            return Err(Failure::Broken(format!("{} is in the way", home.display())));
        }
        end_session(&wine_for(runtime, &home));
        std::fs::remove_dir_all(&home).map_err(&failed)?;
    }
    if free_space(folder).is_some_and(|free| free < NEEDED_SPACE) {
        return Err(SteamProblem::NoSpace(NEEDED_SPACE).into());
    }
    let setup = download(folder)?;
    stopped()?;
    std::fs::write(client.unfinished(), "").map_err(&failed)?;
    let wine = wine_for(runtime, &home);
    let result = (|| {
        update_home(runtime, &wine)?;
        stopped()?;
        // the driver is chosen when a session starts
        let hide = ["reg", "add", DRIVERS, "/v", "Graphics", "/d", "null", "/f"];
        run(&wine, &hide, COMMAND_TIMEOUT)?;
        end_session(&wine);
        let setup = format!("Z:{}", setup.display());
        run(&wine, &[&setup, "/S"], SETUP_TIMEOUT)?;
        end_session(&wine);
        stopped()?;
        let mut steam = spawn(client, &wine, &[])?;
        let updated = wait_for_update(client, &mut steam, &stopped);
        if updated.is_ok() {
            let show = ["reg", "delete", DRIVERS, "/v", "Graphics", "/f"];
            run(&wine, &show, COMMAND_TIMEOUT)?;
        }
        end_session(&wine);
        let _ = steam.wait();
        updated?;
        save_registry(client, &wine)
    })();
    let _ = std::fs::remove_file(folder.join("SteamSetup.exe"));
    if result.is_ok() {
        std::fs::remove_file(client.unfinished()).map_err(&failed)?;
    } else {
        end_session(&wine);
        let _ = std::fs::remove_dir_all(&home);
    }
    result
}

/// Until Steam shows its login window, which nobody sees yet.
fn wait_for_update(
    client: &Client,
    steam: &mut Child,
    stopped: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let logs = client.steam_folder().join("logs");
    let size = || -> u64 {
        std::fs::read_dir(&logs)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| Some(entry.metadata().ok()?.len()))
            .sum()
    };
    let (mut before, mut since) = (0, Instant::now());
    loop {
        stopped()?;
        let ready = std::fs::read(logs.join("console_log.txt"))
            .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(READY_LINE));
        if ready {
            return Ok(());
        }
        if let Ok(Some(status)) = steam.try_wait() {
            return Err(Failure::Broken(format!("Steam ended early: {status}")));
        }
        let now = size();
        if now != before {
            (before, since) = (now, Instant::now());
        } else if since.elapsed() > UPDATE_SILENCE {
            return Err(Failure::Broken("Steam's update is stuck".into()));
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
#[path = "steam_tests.rs"]
mod tests;
