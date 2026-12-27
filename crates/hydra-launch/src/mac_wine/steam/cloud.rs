//! Keeps Steam's record of a game's cloud saves with the prefix it is about.
//!
//! All prefixes share the client's folder, and in it
//! `userdata/<user>/<app>/remotecache.vdf`. It says which saves are on this
//! computer and in step with Steam's cloud. After a run that didn't finish
//! its sync, Steam looks for new and deleted files first. In a prefix without
//! the files it then deletes them in the cloud. Without a record it sees a new
//! computer, and only downloads.
//!
//! So each prefix has records of its own, and only the one of the game that
//! starts is in Steam's folder. In the client's folder, shared with
//! `tools/wine/steam.sh`:
//!
//! - `cloud/now`: the prefix that Steam started in last, whose records are in
//!   Steam's folder: its number, its path, and the game's app;
//! - `cloud/kept/<number>/<user>/<app>`: the records of the other prefixes;
//! - `cloud/unfinished/<number>-<app>`: Steam didn't quit by itself after this
//!   game, so its record may name files that never arrived. Without an app
//!   when Hydra started the game itself;
//! - `cloud/aside/<n>/<user>/<app>`: records that Steam doesn't get again.
//!
//! A game that uses Steam's own folder for its saves has them in `remote`,
//! next to the record. Those are there for every prefix, so both stay.

use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use super::{Client, Failure, broken, real};

/// In the folder of a prefix's user: the prefix's number, and the file's own.
/// A copy or a backup of a prefix is another file, and so another prefix.
const IDENTITY: &str = "AppData/Local/hydra-steam-cloud.txt";
const RECORD: &str = "remotecache.vdf";
const REMOTE: &str = "remote";
/// What moves with a prefix, the record last.
const BOTH: [&str; 2] = [REMOTE, RECORD];
/// Where saves can be, in the folder of a prefix's user.
const PLACES: [&str; 6] = [
    "Documents",
    "Saved Games",
    "AppData/Local",
    "AppData/LocalLow",
    "AppData/Roaming",
    "",
];

/// The game that Steam is going to start.
#[derive(Clone, Copy)]
pub(super) struct Game<'a> {
    pub app: &'a str,
    pub folder: &'a Path,
}

/// A file in a record.
#[derive(Debug, Default, PartialEq, Eq)]
struct Entry {
    name: String,
    /// It is in `remote`, not in the prefix or the game's folder.
    in_remote: bool,
    /// Steam believes that it is on the disk.
    present: bool,
}

/// Quoted words and braces. None when it is something else.
fn tokens(text: &str) -> Option<Vec<Option<String>>> {
    // a word is Some, a brace is None after a marker word
    let mut found = Vec::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                let mut word = String::new();
                loop {
                    match letters.next()? {
                        '"' => break,
                        '\\' => word.push(letters.next()?),
                        other => word.push(other),
                    }
                }
                found.push(Some(word));
            }
            '{' | '}' => {
                found.push(None);
                found.push(Some(letter.to_string()));
            }
            other if other.is_whitespace() => {}
            _ => return None,
        }
    }
    Some(found)
}

/// The files that a record lists. None when it can't be read.
fn entries(text: &str) -> Option<Vec<Entry>> {
    let mut tokens = tokens(text)?.into_iter().peekable();
    let mut depth = 0;
    let mut files = Vec::new();
    let mut open: Option<Entry> = None;
    let brace = |word: Option<Option<String>>| match word {
        Some(Some(brace)) => Some(brace),
        _ => None,
    };
    tokens.next()??;
    while let Some(token) = tokens.next() {
        match token {
            None if brace(tokens.next())? == "{" => depth += 1,
            None => {
                files.extend(open.take());
                depth -= 1;
            }
            Some(name) if tokens.peek()?.is_none() => {
                // only files, in the one block
                if depth != 1 {
                    return None;
                }
                open = Some(Entry {
                    name,
                    in_remote: false,
                    present: true,
                });
            }
            Some(name) => {
                let value = tokens.next()??;
                match (&mut open, name.as_str()) {
                    (Some(entry), "root") => entry.in_remote = value == "0",
                    (Some(entry), "persiststate") => entry.present = value == "0",
                    _ => {}
                }
            }
        }
    }
    (depth == 0).then_some(files)
}

fn read(record: &Path) -> Option<Vec<Entry>> {
    entries(&String::from_utf8_lossy(&std::fs::read(record).ok()?))
}

/// Whether a file of a record is in one of the folders.
fn is_in(places: &[PathBuf], name: &str) -> bool {
    // some records name the folder in front, as %WinAppDataLocal%
    let name = match name.strip_prefix('%').and_then(|rest| rest.split_once('%')) {
        Some((_, rest)) => rest,
        None => name,
    };
    let name = name.replace('\\', "/");
    let name = Path::new(name.trim_start_matches('/'));
    name.components()
        .all(|part| matches!(part, Component::Normal(_)))
        && places.iter().any(|place| place.join(name).is_file())
}

/// The folders in `folder` that have a number for a name.
fn numbered(folder: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let list = match std::fs::read_dir(folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        list => list?,
    };
    let mut found = Vec::new();
    for entry in list {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.bytes().all(|byte| byte.is_ascii_digit()) && entry.path().is_dir() {
            found.push((name, entry.path()));
        }
    }
    Ok(found)
}

fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// The number of a prefix. A new one when it has none, or came from a copy.
fn identity(user_folder: &Path) -> std::io::Result<String> {
    let file = user_folder.join(IDENTITY);
    if let (Ok(text), Ok(about)) = (std::fs::read_to_string(&file), file.symlink_metadata())
        && let Some((id, own)) = text.trim().split_once(' ')
        && own.parse() == Ok(about.ino())
        && uuid::Uuid::parse_str(id).is_ok()
    {
        return Ok(id.to_string());
    }
    let id = uuid::Uuid::new_v4().to_string();
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if is_there(&file) {
        std::fs::remove_file(&file)?;
    }
    std::fs::write(&file, "")?;
    std::fs::write(&file, format!("{id} {}\n", file.metadata()?.ino()))?;
    Ok(id)
}

fn move_files(from: &Path, to: &Path, names: &[&str]) -> std::io::Result<()> {
    for name in names {
        if is_there(&from.join(name)) {
            std::fs::rename(from.join(name), to.join(name))?;
        }
    }
    Ok(())
}

struct Records<'a> {
    client: &'a Client,
}

impl Records<'_> {
    fn folder(&self) -> PathBuf {
        self.client.folder.join("cloud")
    }

    fn kept(&self, id: &str) -> PathBuf {
        self.folder().join("kept").join(id)
    }

    fn userdata(&self) -> PathBuf {
        self.client.steam_folder().join("userdata")
    }

    /// The prefix's number, its path and the game, as in `now`.
    fn last(&self) -> Option<(String, PathBuf, String)> {
        let now = std::fs::read_to_string(self.folder().join("now")).ok()?;
        let mut lines = now.lines();
        let id = lines
            .next()
            .filter(|id| uuid::Uuid::parse_str(id).is_ok())?;
        let path = real(Path::new(lines.next()?));
        let app = lines.next().unwrap_or_default().to_string();
        Some((id.to_string(), path, app))
    }

    fn unfinished(&self, id: &str, app: &str) -> PathBuf {
        self.folder().join("unfinished").join(format!("{id}-{app}"))
    }

    /// Whose records are in Steam's folder. None when somebody else started
    /// Steam since, who doesn't know about this.
    fn owner(&self) -> Option<String> {
        let (id, path, _) = self.last()?;
        let running = std::fs::read_to_string(self.client.folder.join("running")).ok()?;
        (path == real(Path::new(running.trim_end()))).then_some(id)
    }

    fn set_aside(&self, user: &str, app: &str, from: &Path, what: &[&str]) -> std::io::Result<()> {
        let aside = self.folder().join("aside");
        let place = (1..)
            .map(|number: u32| aside.join(number.to_string()).join(user).join(app))
            .find(|place| !is_there(place));
        let place = place.unwrap_or(aside);
        std::fs::create_dir_all(&place)?;
        move_files(from, &place, what)
    }

    /// Moves a record and the files next to it. What is in the way goes aside.
    fn move_record(&self, user: &str, app: &str, from: &Path, to: &Path) -> std::io::Result<()> {
        if is_there(&to.join(RECORD))
            || (is_there(&from.join(REMOTE)) && is_there(&to.join(REMOTE)))
        {
            self.set_aside(user, app, to, &BOTH)?;
        }
        std::fs::create_dir_all(to)?;
        move_files(from, to, &BOTH)
    }

    fn arrange(&self, prefix: &Path, game: Option<Game<'_>>) -> std::io::Result<()> {
        let user_folder = hydra_core::wine::own_user_folder(prefix)
            .map(|user| prefix.join("drive_c/users").join(user))
            .ok_or_else(|| std::io::Error::other("the prefix has no user"))?;
        let id = identity(&user_folder)?;
        let owner = self.owner();
        // Steam was cut off while a game ran that it hadn't started: any may be
        let any = owner.as_ref().map(|owner| self.unfinished(owner, ""));
        let any = any.filter(|mark| is_there(mark));
        for (user, folder) in numbered(&self.userdata())? {
            for (app, folder) in numbered(&folder)? {
                let record = folder.join(RECORD);
                if !is_there(&record) {
                    continue;
                }
                let files = read(&record);
                if files.is_some_and(|files| files.iter().all(|file| file.in_remote)) {
                    let unfinished = match &owner {
                        Some(owner) => any.is_some() || is_there(&self.unfinished(owner, &app)),
                        None => true,
                    };
                    self.check(&user, &app, &folder, &[], unfinished)?;
                    continue;
                }
                if let (Some(_), Some(owner)) = (&any, &owner) {
                    std::fs::write(self.unfinished(owner, &app), "")?;
                }
                if owner.as_ref() != Some(&id) || game.is_none_or(|game| game.app != app) {
                    match &owner {
                        Some(owner) => {
                            let kept = self.kept(owner).join(&user).join(&app);
                            self.move_record(&user, &app, &folder, &kept)?;
                        }
                        None => {
                            log::info!(
                                "[mac_wine] Steam Cloud: set aside the record of {app}, nobody knows its prefix"
                            );
                            self.set_aside(&user, &app, &folder, &BOTH)?;
                        }
                    }
                }
            }
        }
        if let Some(mark) = any {
            std::fs::remove_file(mark)?;
        }
        std::fs::create_dir_all(self.folder().join("unfinished"))?;
        let app = game.map(|game| game.app).unwrap_or_default();
        let now = format!("{id}\n{}\n{app}\n", prefix.display());
        std::fs::write(self.folder().join("now"), now)?;
        let Some(game) = game else {
            return std::fs::write(self.unfinished(&id, ""), "");
        };
        for (user, folder) in numbered(&self.kept(&id))? {
            let kept = folder.join(game.app);
            let place = self.userdata().join(&user).join(game.app);
            // one that is in place already is newer
            if is_there(&kept.join(RECORD)) && !is_there(&place.join(RECORD)) {
                self.move_record(&user, game.app, &kept, &place)?;
            }
        }
        let mut places = PLACES.map(|place| user_folder.join(place)).to_vec();
        places.push(prefix.join("drive_c/ProgramData"));
        places.push(game.folder.to_path_buf());
        let mark = self.unfinished(&id, game.app);
        for (user, folder) in numbered(&self.userdata())? {
            let folder = folder.join(game.app);
            self.check(&user, game.app, &folder, &places, is_there(&mark))?;
        }
        std::fs::write(mark, "")
    }

    /// Steam never gets a record of files when none of them is there. When
    /// some are, the user deleted the others in the game, unless Steam was cut
    /// off in the last run: then they may never have arrived. Only the record
    /// goes. Files that are here stay, and Steam compares them.
    fn check(
        &self,
        user: &str,
        app: &str,
        folder: &Path,
        places: &[PathBuf],
        unfinished: bool,
    ) -> std::io::Result<()> {
        if !is_there(&folder.join(RECORD)) {
            return Ok(());
        }
        let remote = [folder.join(REMOTE)];
        let listed = read(&folder.join(RECORD)).map(|mut files| {
            files.retain(|file| file.present);
            files
        });
        let found = |file: &Entry| match file.in_remote {
            true => is_in(&remote, &file.name),
            false => is_in(places, &file.name),
        };
        if let Some(files) = listed {
            let here = files.iter().filter(|file| found(file)).count();
            if here == files.len() || (here > 0 && !unfinished) {
                return Ok(());
            }
            log::warn!(
                "[mac_wine] Steam Cloud: the record of {app} lists {} files, and {here} are here. \
                 It is set aside, so that Steam downloads the others instead of deleting them",
                files.len()
            );
        } else {
            log::warn!("[mac_wine] Steam Cloud: set aside a record of {app} that can't be read");
        }
        self.set_aside(user, app, folder, &[RECORD])
    }
}

/// Before the client starts in a prefix, while nobody runs it: leaves only
/// records in Steam's folder that are true in this prefix. Steam must not
/// start when this fails.
pub(super) fn arrange(
    client: &Client,
    prefix: &Path,
    game: Option<Game<'_>>,
) -> Result<(), Failure> {
    Records { client }
        .arrange(prefix, game)
        .map_err(broken("the records of Steam's cloud"))
}

/// Steam quit by itself in a prefix, after its last sync.
pub(super) fn finished(client: &Client, prefix: &Path) {
    let records = Records { client };
    if let Some((id, path, app)) = records.last()
        && path == real(prefix)
    {
        let _ = std::fs::remove_file(records.unfinished(&id, &app));
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
