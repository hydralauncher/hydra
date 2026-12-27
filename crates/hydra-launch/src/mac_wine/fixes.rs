//! Fixes for single games, as data: `fixes/mac.json` is ours, and
//! `fixes/imported.json` is what `tools/mac-fixes/convert.py` made from
//! umu-protonfixes and Proton. A fix can only do what `Changes` lists, within
//! the limits that `Changes::problem` checks: nothing in a list is ever run,
//! and one that asks for more is left out.
//!
//! A fix that was tested on a Mac is on; an untested one only where the user
//! turned it on (`FIXES_FIELD` of the game's record); a harmful one never.
//! What the user chose or typed for the game always wins over a fix.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{FIXES_FIELD, Fix, FixState};

const SCHEMA: u32 = 1;
/// Ours come first: a fix in a later list with the same id is left out, so a
/// tested import moves into `mac.json` with its id.
const LISTS: [&str; 2] = [
    include_str!("fixes/mac.json"),
    include_str!("fixes/imported.json"),
];

/// The variables a fix may set. `convert.py` has the same list.
const VARIABLES: [&str; 9] = [
    "FNA3D_FORCE_DRIVER",
    "LANG",
    "LC_ALL",
    "OPENSSL_ia32cap",
    "SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS",
    "SteamDeck",
    "WINE_DBGHELP_OLD_PDB",
    "WINE_FAST_SYNC",
    // Mesa's: the maker of the graphics card that a Vulkan game is told
    "force_vk_vendor",
];
const ORDERS: [&str; 5] = ["", "n", "b", "n,b", "b,n"];
const WINDOWS_VERSIONS: [&str; 5] = ["winxp64", "win7", "win81", "win10", "win11"];
/// Parts of registry keys that start programs, or that Hydra and Wine manage.
const CLOSED_KEYS: [&str; 7] = [
    r"\classes",
    r"\currentversion\run",
    r"\image file execution options",
    r"\policies",
    r"\windows nt\currentversion\windows",
    r"\winlogon",
    r"\wine",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    name: String,
    #[serde(rename = "url")]
    _url: String,
    #[serde(rename = "commit")]
    _commit: String,
    license: String,
    credit: String,
}

#[derive(Debug, Deserialize)]
struct List {
    schema: u32,
    sources: BTreeMap<String, Source>,
    /// Read one by one: a fix this Hydra doesn't understand spoils no other.
    fixes: Vec<Value>,
}

/// The run that showed a fix to work, or to do harm.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tested {
    runtime: String,
    #[serde(rename = "date")]
    _date: String,
    #[serde(rename = "result")]
    _result: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    /// `shop:objectId`
    games: Vec<String>,
    #[serde(rename = "title")]
    _title: String,
    source: String,
    /// The script of the source it was made from.
    #[serde(rename = "file")]
    _file: String,
    reason: String,
    state: FixState,
    tested: Option<Tested>,
    /// Microsoft's components that the source installs and our Wine has its
    /// own version of. If the fix doesn't help, they may be why.
    #[serde(default, rename = "components")]
    _components: Vec<String>,
    settings: Changes,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Data {
    Number(u32),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entered {
    key: String,
    name: String,
    data: Data,
}

/// Everything a fix can change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Changes {
    environment: BTreeMap<String, String>,
    /// Which DLLs come from the game and which from Wine: `n`, `b`, `n,b`,
    /// `b,n`, or "" for none.
    dlls: BTreeMap<String, String>,
    arguments: Vec<String>,
    /// A preset of `presets.json`.
    renderer: Option<String>,
    /// The Windows version of the whole prefix.
    windows: Option<String>,
    registry: Vec<Entered>,
    /// Wine offers the usual small display sizes, in the whole prefix.
    display_sizes: bool,
    /// Programs that compute x87 instructions in 64 instead of 80 bits. The
    /// last resort: results differ, so it is never on by itself.
    fast_math: Vec<String>,
}

fn is_plain(text: &str) -> bool {
    text.bytes().all(|b| (b' '..=b'~').contains(&b))
}

/// A DLL or program without a folder.
fn is_file_name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('.')
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-. ".contains(&b))
}

impl Changes {
    /// What this fix asks for that no fix may do.
    fn problem(&self) -> Option<String> {
        for (name, value) in &self.environment {
            if !VARIABLES.contains(&name.as_str()) || !is_plain(value) {
                return Some(format!("the variable {name}"));
            }
        }
        for (dll, order) in &self.dlls {
            if !is_file_name(dll) || !ORDERS.contains(&order.as_str()) {
                return Some(format!("the DLL {dll}={order}"));
            }
        }
        let is_argument = |text: &&String| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_+./=:,-".contains(&b))
        };
        if let Some(argument) = self.arguments.iter().find(|a| !is_argument(a)) {
            return Some(format!("the argument {argument}"));
        }
        if let Some(version) = &self.windows
            && !WINDOWS_VERSIONS.contains(&version.as_str())
        {
            return Some(format!("Windows {version}"));
        }
        for value in &self.registry {
            let key = value.key.to_ascii_lowercase();
            let open = [r"hkcu\software\", r"hklm\software\"]
                .iter()
                .any(|root| key.starts_with(root));
            let plain = is_plain(&value.key)
                && !value.key.contains(['[', ']'])
                && !value.name.is_empty()
                && is_plain(&value.name)
                && !matches!(&value.data, Data::Text(text) if !is_plain(text));
            if !open || !plain || CLOSED_KEYS.iter().any(|closed| key.contains(closed)) {
                return Some(format!("the registry value {} {}", value.key, value.name));
            }
        }
        let program = |name: &&String| !is_file_name(name) || !name.ends_with(".exe");
        self.fast_math
            .iter()
            .find(program)
            .map(|name| format!("the program {name}"))
    }
}

#[derive(Debug)]
struct Known {
    entry: Entry,
    source: String,
}

fn read(lists: &[&str]) -> Vec<Known> {
    let mut found: Vec<Known> = Vec::new();
    for text in lists {
        let list: List = match serde_json::from_str(text) {
            Ok(list) => list,
            Err(error) => {
                log::error!("[mac_wine] a list of fixes: {error}");
                continue;
            }
        };
        if list.schema != SCHEMA {
            log::error!("[mac_wine] a list of fixes has schema {}", list.schema);
            continue;
        }
        for value in list.fixes {
            let id = value["id"].as_str().unwrap_or_default().to_string();
            match accept(value, &list.sources) {
                Ok(known) if found.iter().any(|f| f.entry.id == known.entry.id) => {}
                Ok(known) => found.push(known),
                Err(error) => log::warn!("[mac_wine] the fix {id:?} is left out: {error}"),
            }
        }
    }
    found
}

fn accept(value: Value, sources: &BTreeMap<String, Source>) -> Result<Known, String> {
    let entry: Entry = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if entry.id.is_empty() || entry.settings == Changes::default() {
        return Err("it does nothing".into());
    }
    if let Some(problem) = entry.settings.problem() {
        return Err(format!("it asks for {problem}"));
    }
    let untested = entry.state == FixState::Untested;
    if untested == entry.tested.as_ref().is_some_and(|t| !t.runtime.is_empty()) {
        return Err("its state and its test don't match".into());
    }
    if entry.state == FixState::Tested && !entry.settings.fast_math.is_empty() {
        return Err("fast math is only ever the user's choice".into());
    }
    let source = sources.get(&entry.source).ok_or("its source is unknown")?;
    let source = format!("{} ({}, {})", source.name, source.license, source.credit);
    Ok(Known { entry, source })
}

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| read(&LISTS));

/// Whether the fix is on for the game with this record.
fn is_on(entry: &Entry, chosen: Option<&Map<String, Value>>) -> bool {
    match entry.state {
        FixState::Harmful => false,
        FixState::Tested | FixState::Untested => chosen
            .and_then(|fixes| fixes.get(&entry.id)?.as_bool())
            .unwrap_or(entry.state == FixState::Tested),
    }
}

/// `shop:objectId` of a record.
fn key_of(game: &Map<String, Value>) -> Option<String> {
    Some(format!(
        "{}:{}",
        crate::text(Some(game), "shop")?,
        crate::text(Some(game), "objectId")?
    ))
}

/// The keys that fixes can name the game by: its own, and Steam's number of
/// a game that was added by hand from a folder that Steam or steamcmd filled.
fn keys_of(game: &Map<String, Value>) -> Vec<String> {
    let own = key_of(game);
    let of_steam = own.as_ref().is_some_and(|key| key.starts_with("steam:"));
    let by_hand = crate::text(Some(game), "executablePath")
        .filter(|_| !of_steam)
        .and_then(|executable| super::steam::play::find(Path::new(executable)))
        .map(|installed| format!("steam:{}", installed.app));
    own.into_iter().chain(by_hand).collect()
}

fn of_game<'a>(known: &'a [Known], game: &Map<String, Value>) -> Vec<(&'a Known, bool)> {
    let keys = keys_of(game);
    let chosen = game.get(FIXES_FIELD).and_then(Value::as_object);
    known
        .iter()
        .filter(|known| known.entry.games.iter().any(|g| keys.contains(g)))
        .map(|known| (known, is_on(&known.entry, chosen)))
        .collect()
}

/// The fixes known for a game, for its settings page.
pub fn list(game: &Map<String, Value>) -> Vec<Fix> {
    of_game(&KNOWN, game)
        .into_iter()
        .map(|(known, on)| Fix {
            id: known.entry.id.clone(),
            changes: known.entry.settings.summary(),
            reason: known.entry.reason.clone(),
            source: known.source.clone(),
            state: known.entry.state,
            on,
        })
        .collect()
}

/// A registry value that a prefix has to have. `data` is as in a .reg file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryValue {
    pub key: String,
    pub name: String,
    pub data: String,
}

/// Text in quotes, as .reg files and Wine's own registry files have it.
pub(super) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The fixes that are on for a game, as one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Active {
    pub ids: Vec<String>,
    changes: Changes,
}

impl Active {
    pub fn of(game: &Map<String, Value>) -> Active {
        Active::from(of_game(&KNOWN, game))
    }

    /// The first fix that sets something wins, so ours come before imports.
    fn from(fixes: Vec<(&Known, bool)>) -> Active {
        let mut active = Active::default();
        let all = &mut active.changes;
        for (known, _) in fixes.into_iter().filter(|(_, on)| *on) {
            active.ids.push(known.entry.id.clone());
            let new = known.entry.settings.clone();
            for (name, value) in new.environment {
                all.environment.entry(name).or_insert(value);
            }
            for (dll, order) in new.dlls {
                all.dlls.entry(dll).or_insert(order);
            }
            if !new.arguments.iter().all(|a| all.arguments.contains(a)) {
                all.arguments.extend(new.arguments);
            }
            all.renderer = all.renderer.take().or(new.renderer);
            all.windows = all.windows.take().or(new.windows);
            for value in new.registry {
                let same = |v: &Entered| {
                    v.key.eq_ignore_ascii_case(&value.key)
                        && v.name.eq_ignore_ascii_case(&value.name)
                };
                if !all.registry.iter().any(same) {
                    all.registry.push(value);
                }
            }
            all.display_sizes |= new.display_sizes;
            all.fast_math.extend(new.fast_math);
        }
        active
    }

    /// What stays for an installer, which isn't the game: the settings of
    /// the whole prefix.
    pub fn of_the_prefix(&self) -> Active {
        let all = &self.changes;
        Active {
            ids: self.ids.clone(),
            changes: Changes {
                windows: all.windows.clone(),
                registry: all.registry.clone(),
                display_sizes: all.display_sizes,
                ..Changes::default()
            },
        }
    }

    pub fn renderer(&self) -> Option<&str> {
        self.changes.renderer.as_deref()
    }

    pub fn arguments(&self) -> &[String] {
        &self.changes.arguments
    }

    pub fn environment(&self) -> impl Iterator<Item = (String, String)> + '_ {
        let variables = self.changes.environment.iter();
        variables.map(|(name, value)| (name.clone(), value.clone()))
    }

    /// `WINEDLLOVERRIDES` with the base, the fixes and the user's own. Wine
    /// takes either of two entries for a DLL, so the user's replace a fix's.
    pub fn dll_overrides(&self, base: &str, user: Option<&str>) -> String {
        let named: BTreeSet<String> = user
            .into_iter()
            .flat_map(|text| text.split(';'))
            .filter_map(|entry| Some(entry.split_once('=')?.0))
            .flat_map(|dlls| dlls.split(','))
            .map(|dll| {
                let dll = dll.trim().trim_start_matches('*').to_ascii_lowercase();
                dll.strip_suffix(".dll").map(str::to_string).unwrap_or(dll)
            })
            .collect();
        let fixes = self.changes.dlls.iter();
        let mut entries = vec![base.to_string()];
        entries.extend(
            fixes
                .filter(|(dll, _)| !named.contains(dll.trim_end_matches(".dll")))
                .map(|(dll, order)| format!("{dll}={order}")),
        );
        entries.extend(user.map(str::to_string));
        entries.join(";")
    }

    /// What the prefix's registry has to have while these fixes are on.
    pub fn registry(&self) -> Vec<RegistryValue> {
        let value = |key: &str, name: &str, data: String| RegistryValue {
            key: key.into(),
            name: name.into(),
            data,
        };
        let changes = &self.changes;
        let mut values = Vec::new();
        if changes.display_sizes {
            // only for the whole prefix: set for one program it does nothing
            let key = r"HKCU\Software\Wine\X11 Driver";
            values.push(value(key, "EmulateModeset", quoted("Y")));
        }
        if let Some(version) = &changes.windows {
            values.push(value(r"HKCU\Software\Wine", "Version", quoted(version)));
        }
        values.extend(changes.registry.iter().map(|entered| {
            let data = match &entered.data {
                Data::Number(number) => format!("dword:{number:08x}"),
                Data::Text(text) => quoted(text),
            };
            value(&entered.key, &entered.name, data)
        }));
        values
    }

    /// Writes FEX's settings for the programs that compute faster into the
    /// folder. The variable that names it, or nothing when there are none.
    pub fn fast_math(&self, folder: &Path) -> std::io::Result<Option<(String, String)>> {
        if self.changes.fast_math.is_empty() {
            return Ok(None);
        }
        let programs = folder.join("AppConfig");
        std::fs::create_dir_all(&programs)?;
        for program in &self.changes.fast_math {
            std::fs::write(
                programs.join(format!("{program}.json")),
                r#"{"Config":{"X87ReducedPrecision":"1"}}"#,
            )?;
        }
        // FEX runs inside Wine and joins the name to it
        let place = format!("Z:{}/", folder.display());
        Ok(Some(("FEX_APP_CONFIG_LOCATION".into(), place)))
    }
}

impl Changes {
    /// The changes in one line, for somebody who decides whether to try them.
    fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(self.arguments.iter().cloned());
        parts.extend(self.environment.iter().map(|(n, v)| format!("{n}={v}")));
        parts.extend(
            self.dlls
                .iter()
                .map(|(dll, order)| format!("{dll}={order}")),
        );
        parts.extend(self.renderer.iter().map(|r| format!("renderer {r}")));
        parts.extend(self.windows.iter().map(|w| format!("Windows version {w}")));
        parts.extend(
            self.registry
                .iter()
                .map(|v| format!("{} {}", v.key, v.name)),
        );
        parts.extend(self.display_sizes.then(|| "EmulateModeset".to_string()));
        parts.extend(
            self.fast_math
                .iter()
                .map(|p| format!("fast x87 math in {p}")),
        );
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::runtime::tests::Folder;
    use super::*;

    fn fix(id: &str, state: &str, settings: Value) -> Value {
        let mut fix = json!({
            "id": id, "games": ["steam:1"], "title": "A Game", "source": "s", "file": "",
            "reason": "", "state": state, "settings": settings,
        });
        if state != "untested" {
            fix["tested"] = json!({ "runtime": "1.4.0", "date": "", "result": "" });
        }
        fix
    }

    fn known(fixes: Value) -> Vec<Known> {
        let source = json!({ "name": "S", "url": "", "commit": "", "license": "", "credit": "" });
        let list = json!({ "schema": 1, "sources": { "s": source }, "fixes": fixes });
        read(&[&list.to_string()])
    }

    fn game(fixes: Value) -> Map<String, Value> {
        let record = json!({ "shop": "steam", "objectId": "1", FIXES_FIELD: fixes });
        record.as_object().unwrap().clone()
    }

    #[test]
    fn every_fix_we_ship_is_understood() {
        for text in LISTS {
            let list: List = serde_json::from_str(text).unwrap();
            assert_eq!(list.schema, SCHEMA);
            for value in list.fixes {
                let shown = value.to_string();
                accept(value, &list.sources).unwrap_or_else(|error| panic!("{shown}: {error}"));
            }
        }
        // nothing that nobody tried on a Mac is on by itself
        let imported: List = serde_json::from_str(LISTS[1]).unwrap();
        for value in imported.fixes {
            assert_eq!(value["state"], "untested");
        }
    }

    #[test]
    fn a_fix_can_not_do_more_than_the_list_allows() {
        for settings in [
            json!({}),
            json!({ "script": "x" }),
            json!({ "environment": { "PATH": "/tmp" } }),
            json!({ "environment": { "DYLD_INSERT_LIBRARIES": "/tmp/a" } }),
            json!({ "environment": { "WINEDLLPATH_PREPEND": "/tmp" } }),
            json!({ "dlls": { "../a": "n" } }),
            json!({ "dlls": { "a;b": "n" } }),
            json!({ "dlls": { "a": "n;c=n" } }),
            json!({ "arguments": ["a b"] }),
            json!({ "arguments": ["%command%"] }),
            json!({ "windows": "win10\"" }),
            json!({ "fast_math": ["../a.exe"] }),
            json!({ "registry": [{ "key": r"HKLM\System\A", "name": "a", "data": 1 }] }),
            json!({ "registry": [{ "key": r"HKCU\Software\Wine\DllOverrides", "name": "a", "data": "n" }] }),
            json!({ "registry": [{
                "key": r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run", "name": "a", "data": "b"
            }] }),
            json!({ "registry": [{ "key": "HKCU\\Software\\A]\n[B", "name": "a", "data": "b" }] }),
        ] {
            let shown = settings.to_string();
            assert!(
                known(json!([fix("x", "tested", settings)])).is_empty(),
                "{shown}"
            );
        }
        // the others of the list stay
        let list = json!([
            fix("bad", "tested", json!({ "script": "x" })),
            fix("good", "tested", json!({ "arguments": ["-a"] })),
        ]);
        assert_eq!(known(list).len(), 1);
    }

    #[test]
    fn only_tested_fixes_are_on_by_themselves() {
        let settings = |a: &str| json!({ "arguments": [a] });
        let known = known(json!([
            fix("new", "untested", settings("-new")),
            fix("good", "tested", settings("-good")),
            fix("bad", "harmful", settings("-bad")),
        ]));
        let on = |chosen: Value| Active::from(of_game(&known, &game(chosen))).ids;
        assert_eq!(on(Value::Null), ["good"]);
        assert_eq!(
            on(json!({ "new": true, "good": false, "bad": true })),
            ["new"]
        );
        let mut other = game(Value::Null);
        other.insert("objectId".into(), "2".into());
        assert!(of_game(&known, &other).is_empty());
    }

    #[test]
    fn a_state_needs_its_test() {
        let mut claimed = fix("x", "tested", json!({ "arguments": ["-a"] }));
        claimed.as_object_mut().unwrap().remove("tested");
        assert!(known(json!([claimed])).is_empty());
    }

    #[test]
    fn the_users_dll_overrides_replace_those_of_a_fix() {
        let settings = json!({ "dlls": { "ddraw": "n,b", "winmm": "n,b", "dcomp": "" } });
        let known = known(json!([fix("x", "tested", settings)]));
        let active = Active::from(of_game(&known, &game(Value::Null)));
        assert_eq!(
            active.dll_overrides("a=d", None),
            "a=d;dcomp=;ddraw=n,b;winmm=n,b"
        );
        assert_eq!(
            active.dll_overrides("a=d", Some("DDraw.dll,winmm=b")),
            "a=d;dcomp=;DDraw.dll,winmm=b"
        );
        assert_eq!(
            Active::default().dll_overrides("a=d", Some("b=n")),
            "a=d;b=n"
        );
    }

    #[test]
    fn the_first_fix_wins_where_two_differ() {
        let known = known(json!([
            fix(
                "ours",
                "tested",
                json!({ "windows": "win7", "environment": { "LANG": "a" } })
            ),
            fix(
                "other",
                "tested",
                json!({ "windows": "win10", "environment": { "LANG": "b" } })
            ),
        ]));
        let active = Active::from(of_game(&known, &game(Value::Null)));
        assert_eq!(
            active.environment().collect::<Vec<_>>(),
            [("LANG".into(), "a".into())]
        );
        assert_eq!(active.registry()[0].data, "\"win7\"");
    }

    #[test]
    fn san_andreas_gets_the_small_display_sizes() {
        let record = json!({ "shop": "steam", "objectId": "12120" });
        let active = Active::of(record.as_object().unwrap());
        assert_eq!(
            active.registry(),
            [RegistryValue {
                key: r"HKCU\Software\Wine\X11 Driver".into(),
                name: "EmulateModeset".into(),
                data: "\"Y\"".into(),
            }]
        );
    }

    #[test]
    fn a_game_added_by_hand_gets_the_fixes_of_its_steam_number() {
        let folder = super::super::runtime::tests::Folder::new();
        let program = folder.0.join("game.exe");
        std::fs::write(&program, "").unwrap();
        let game = json!({ "shop": "custom", "objectId": "x", "executablePath": program });
        let vendor = || {
            let active = Active::of(game.as_object().unwrap());
            let all = active.environment();
            all.into_iter().find(|(name, _)| name == "force_vk_vendor")
        };
        assert_eq!(vendor(), None);
        std::fs::create_dir(folder.0.join("steamapps")).unwrap();
        let about = "\"AppState\"\n{\n\t\"appid\"\t\t\"782330\"\n\t\"StateFlags\"\t\t\"4\"\n\
                     \t\"installdir\"\t\t\"DOOMEternal\"\n}\n";
        std::fs::write(folder.0.join("steamapps/appmanifest_782330.acf"), about).unwrap();
        assert_eq!(vendor().unwrap().1, "0x1002");
    }

    #[test]
    fn fast_math_is_for_the_named_programs() {
        let folder = Folder::new();
        assert_eq!(Active::default().fast_math(&folder.0).unwrap(), None);
        assert!(!folder.0.join("AppConfig").exists());
        let settings = json!({ "fast_math": ["game.exe"] });
        assert!(known(json!([fix("x", "tested", settings.clone())])).is_empty());
        let known = known(json!([fix("x", "untested", settings)]));
        assert!(
            Active::from(of_game(&known, &game(Value::Null)))
                .ids
                .is_empty()
        );
        let active = Active::from(of_game(&known, &game(json!({ "x": true }))));
        let (name, value) = active.fast_math(&folder.0).unwrap().unwrap();
        assert_eq!(name, "FEX_APP_CONFIG_LOCATION");
        assert_eq!(value, format!("Z:{}/", folder.0.display()));
        assert!(folder.0.join("AppConfig/game.exe.json").is_file());
    }
}
