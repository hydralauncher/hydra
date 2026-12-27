//! A save made on one system, restored on every other one: Windows, Linux
//! with a Wine or Proton prefix, and macOS with a Wine prefix. Local files
//! only; the three machines are folders.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::cloud_save::manifest::types::CloudSaveRuleCondition;
use crate::cloud_save::restore::resolve_restore_targets;
use crate::custom_path;

const GAME: (&str, &str) = ("steam", "900000001");

/// The rules of the made-up game, all as the save manifest writes them.
const RULES: [(&str, &str); 7] = [
    ("dir", "<winDocuments>/My Games/Jogo é"),
    ("file", "<winAppData>/Estúdio/perfil.dat"),
    ("dir", "<winLocalAppData>/Jogo/Saved"),
    ("dir", "<home>/Saved Games/Jogo"),
    ("dir", "<winPublic>/Documents/Jogo"),
    ("dir", "<winProgramData>/Jogo"),
    ("dir", "<base>/saves"),
];

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Machine {
    folder: Folder,
    platform: &'static str,
    home: String,
    executable: String,
    prefix: Option<String>,
    /// `C:` and the user's folder on it.
    drive: String,
    profile: String,
}

impl Machine {
    fn new(platform: &'static str, wine_user: &str) -> Machine {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // beside the test program: macOS's temporary folder is a protected
        // place for custom paths
        let root = std::env::current_exe().unwrap().with_file_name(format!(
            "hydra-saves-{}-{next}-{platform}",
            std::process::id()
        ));
        let at = |path: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(&path).unwrap();
            path.to_string_lossy().into_owned()
        };
        let (home, drive, prefix) = match platform {
            "windows" => (at("C/Users/Ana"), at("C"), None),
            "linux" => (at("home/ana"), at("pfx/drive_c"), Some(at("pfx"))),
            _ => (at("Users/bia"), at("pfx é/drive_c"), Some(at("pfx é"))),
        };
        let games = if platform == "windows" {
            "C/Games"
        } else {
            "Jogos do João"
        };
        let install = at(&format!("{games}/Jogo"));
        let executable = format!("{install}/Jogo.exe");
        std::fs::write(&executable, "MZ").unwrap();
        let profile = match &prefix {
            None => home.clone(),
            Some(prefix) => {
                for user in ["Public", "Default"] {
                    std::fs::create_dir_all(format!("{drive}/users/{user}")).unwrap();
                }
                let reg = format!(
                    "WINE REGISTRY Version 2\n\n[Volatile Environment] 1\n\"USERPROFILE\"=\"C:\\\\users\\\\{wine_user}\"\n"
                );
                std::fs::write(format!("{prefix}/user.reg"), reg).unwrap();
                format!("{drive}/users/{wine_user}")
            }
        };
        for folder in ["Documents", "AppData/Roaming", "AppData/Local"] {
            std::fs::create_dir_all(format!("{profile}/{folder}")).unwrap();
        }
        Machine {
            folder: Folder(root),
            platform,
            home,
            executable,
            prefix,
            drive,
            profile,
        }
    }

    fn documents(&self) -> String {
        format!("{}/Documents", self.home)
    }

    fn app_data(&self) -> String {
        match self.platform {
            "windows" => format!("{}/AppData/Roaming", self.home),
            "linux" => format!("{}/.config", self.home),
            _ => format!("{}/Library/Application Support", self.home),
        }
    }

    /// Where Windows itself, or Wine, puts what a rule names.
    fn expected(&self, raw_path: &str) -> String {
        let users = if self.prefix.is_some() {
            "users"
        } else {
            "Users"
        };
        raw_path
            .replace("<winDocuments>", &format!("{}/Documents", self.profile))
            .replace("<winAppData>", &format!("{}/AppData/Roaming", self.profile))
            .replace(
                "<winLocalAppData>",
                &format!("{}/AppData/Local", self.profile),
            )
            .replace("<winPublic>", &format!("{}/{users}/Public", self.drive))
            .replace("<winProgramData>", &format!("{}/ProgramData", self.drive))
            .replace("<home>", &self.profile)
            .replace("<base>", self.executable.strip_suffix("/Jogo.exe").unwrap())
    }

    fn resolve_input(&self, rules: Vec<CloudSaveRule>) -> ResolveSaveRulesInput {
        ResolveSaveRulesInput {
            shop: GAME.0.into(),
            object_id: GAME.1.into(),
            platform: self.platform.into(),
            home_dir: self.home.clone(),
            documents_dir: Some(self.documents()),
            app_data_dir: Some(self.app_data()),
            executable_path: Some(self.executable.clone()),
            wine_prefix_path: self.prefix.clone(),
            steam_path: None,
            rules,
        }
    }

    fn snapshot(&self, rules: &[CloudSaveRule]) -> LocalGameSnapshotWithHash {
        let run = async {
            let resolved = resolve_save_rules(self.resolve_input(rules.to_vec())).unwrap();
            let scanned = scan_resolved_save_rules(resolved).await.unwrap();
            let namespace = format!("{}:{}", GAME.0, GAME.1);
            let (variants, files, coverage) =
                collect_discovered_files(GAME.0, GAME.1, &namespace, self.platform, scanned)
                    .unwrap();
            build_local_game_snapshot(BuildLocalGameSnapshotInput {
                game_id: CloudSaveGameId {
                    shop: GAME.0.into(),
                    object_id: GAME.1.into(),
                },
                manifest_key: None,
                rule_source_revision: "test".into(),
                discovery_engine_version: DISCOVERY_ENGINE_VERSION,
                coverage,
                variants,
                files,
                hash_cache: Vec::new(),
            })
            .await
            .unwrap()
        };
        crate::block_on(run)
    }

    /// Restores a snapshot the way the restore plan asks the engine to, and
    /// returns what it wrote: raw path and relative path to target.
    fn restore(
        &self,
        snapshot: &LocalGameSnapshotWithHash,
        contents: &BTreeMap<String, Vec<u8>>,
        rules: &[CloudSaveRule],
    ) -> BTreeMap<(String, String), String> {
        let input = serde_json::from_value(serde_json::json!({
            "shop": GAME.0,
            "objectId": GAME.1,
            "platform": self.platform,
            "homeDir": self.home,
            "documentsDir": self.documents(),
            "appDataDir": self.app_data(),
            "executablePath": self.executable,
            "winePrefixPath": self.prefix,
            "approvedRules": rules,
            "variants": snapshot.variants,
            "files": snapshot.files,
        }))
        .unwrap();
        let plan = crate::block_on(resolve_restore_targets(input)).unwrap();
        for refused in plan.blocked.iter().chain(&plan.deferred) {
            panic!("{}: {}", refused.raw_path, refused.reason);
        }
        plan.actions
            .into_iter()
            .map(|action| {
                let target = PathBuf::from(&action.target_path);
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                std::fs::write(&target, &contents[&action.hash]).unwrap();
                ((action.raw_path, action.relative_path), action.target_path)
            })
            .collect()
    }

    /// The path as the machine itself writes it: with a drive on Windows.
    fn own(&self, path: &str) -> String {
        match self.platform {
            "windows" => path.replace(&self.drive, "C:"),
            _ => path.to_string(),
        }
    }

    fn custom_context(&self) -> custom_path::CustomPathContext {
        custom_path::context_from_path_context(&crate::context::PathContext {
            shop: GAME.0.into(),
            object_id: GAME.1.into(),
            platform: self.platform.into(),
            home_dir: self.own(&self.home),
            documents_dir: Some(self.own(&self.documents())),
            app_data_dir: Some(self.own(&self.app_data())),
            executable_path: Some(self.own(&self.executable)),
            wine_prefix_path: self.prefix.clone(),
            steam_path: None,
            store_user_context: Default::default(),
        })
    }
}

fn machines() -> Vec<Machine> {
    vec![
        Machine::new("windows", ""),
        Machine::new("linux", "steamuser"),
        Machine::new("linux", "ana"),
        Machine::new("mac", "bia"),
    ]
}

/// ProgramData is on the drive itself, which only a real Windows has.
fn rules_between(source: &Machine, target: &Machine) -> Vec<CloudSaveRule> {
    let windows = source.prefix.is_none() || target.prefix.is_none();
    rules()
        .into_iter()
        .filter(|rule| !windows || !rule.raw_path.contains("<winProgramData>"))
        .collect()
}

fn rules() -> Vec<CloudSaveRule> {
    RULES
        .iter()
        .map(|(kind, raw_path)| CloudSaveRule {
            rule_id: format!("rule {raw_path}"),
            kind: kind.to_string(),
            raw_path: raw_path.to_string(),
            source: "manifest".into(),
            tags: vec!["save".into()],
            when: vec![CloudSaveRuleCondition {
                os: Some("windows".into()),
                store: None,
            }],
            preferred_path: None,
        })
        .collect()
}

fn contents_of(snapshot: &LocalGameSnapshotWithHash) -> BTreeMap<String, Vec<u8>> {
    snapshot
        .source_files
        .iter()
        .map(|f| (f.hash.clone(), std::fs::read(&f.absolute_path).unwrap()))
        .collect()
}

#[test]
fn a_save_moves_between_windows_linux_and_macos_in_every_direction() {
    for source_index in 0..machines().len() {
        for target_index in 0..machines().len() {
            let source = machines().swap_remove(source_index);
            let target = machines().swap_remove(target_index);
            let direction = format!("{} to {}", source.profile, target.profile);
            let rules = rules_between(&source, &target);
            let count = rules.len() * 2 - 1;
            for rule in &rules {
                let raw_path = &rule.raw_path;
                let place = PathBuf::from(source.expected(raw_path));
                let files = match rule.kind.as_str() {
                    "dir" => vec![place.join("slot 1.sav"), place.join("Perfil/Opções.ini")],
                    _ => vec![place],
                };
                for (n, file) in files.iter().enumerate() {
                    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                    std::fs::write(file, format!("{raw_path} {n}")).unwrap();
                }
            }
            let snapshot = source.snapshot(&rules);
            assert_eq!(snapshot.files.len(), count, "{direction}");

            let restored = target.restore(&snapshot, &contents_of(&snapshot), &rules);
            assert_eq!(restored.len(), count, "{direction}");
            for ((raw_path, relative_path), path) in &restored {
                let mut wanted = target.expected(raw_path);
                if raw_path != "<winAppData>/Estúdio/perfil.dat" {
                    wanted = format!("{wanted}/{relative_path}");
                }
                assert_eq!(path, &wanted, "{direction}");
                assert!(std::path::Path::new(path).starts_with(&target.folder.0));
            }

            // the target now holds the same save, under the same names
            let again = target.snapshot(&rules);
            assert_eq!(again.aggregate_hash, snapshot.aggregate_hash, "{direction}");
        }
    }
}

#[test]
fn a_changed_save_replaces_the_file_it_came_from() {
    let rules = rules();
    let (windows, mac) = (Machine::new("windows", ""), Machine::new("mac", "bia"));
    let save = "<winDocuments>/My Games/Jogo é";
    for (machine, text) in [(&windows, "novo"), (&mac, "velho")] {
        let folder = machine.expected(save);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(format!("{folder}/slot 1.sav"), text).unwrap();
    }
    let snapshot = windows.snapshot(&rules);
    let restored = mac.restore(&snapshot, &contents_of(&snapshot), &rules);
    let file = format!("{}/slot 1.sav", mac.expected(save));
    assert_eq!(restored.values().collect::<Vec<_>>(), [&file]);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "novo");
    assert_eq!(std::fs::read_dir(mac.expected(save)).unwrap().count(), 1);
}

/// A native Mac game keeps its own rules: a Windows save isn't its save.
#[test]
fn a_native_mac_game_ignores_the_windows_rules() {
    let mut mac = Machine::new("mac", "bia");
    let folder = mac.expected("<winDocuments>/My Games/Jogo é");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(format!("{folder}/slot 1.sav"), "x").unwrap();
    mac.executable = format!("{}/Jogo.app", mac.home);
    assert_eq!(mac.snapshot(&rules()).files.len(), 0);
}

#[test]
fn a_folder_chosen_by_hand_moves_in_every_direction() {
    for source in machines() {
        for target in machines() {
            for folder in [
                "<winDocuments>/Jogo é",
                "<winAppData>/Jogo",
                "<winLocalAppData>/Jogo",
                "<home>/Saves",
                "<base>/saves",
            ] {
                let place = source.expected(folder);
                let chosen = custom_path::encode(&source.own(&place), &source.custom_context())
                    .unwrap_or_else(|e| panic!("{} {folder}: {}", source.platform, e.message));
                assert_eq!(chosen.raw_path, format!("<custom><windows>{folder}"));
                assert_eq!(chosen.platform, "windows");
                let there = custom_path::decode(&chosen.raw_path, &target.custom_context())
                    .unwrap_or_else(|e| panic!("{} {folder}: {}", target.platform, e.message));
                assert_eq!(there.path, target.own(&target.expected(folder)));

                // and the engine scans and restores there
                if source.prefix.is_none() || target.prefix.is_none() {
                    continue; // needs a real C:
                }
                let rule = crate::custom_path_store::to_rule;
                std::fs::create_dir_all(&place).unwrap();
                std::fs::write(format!("{place}/a.sav"), folder).unwrap();
                let snapshot = source.snapshot(&[rule(&chosen)]);
                assert_eq!(snapshot.files.len(), 1);
                let restored = target.restore(&snapshot, &contents_of(&snapshot), &[rule(&there)]);
                let wanted = format!("{}/a.sav", target.expected(folder));
                assert_eq!(restored.values().collect::<Vec<_>>(), [&wanted]);
            }
        }
    }
}

/// A folder in the prefix that Windows has no name for can't move, and a Mac
/// folder outside the prefix stays a Mac folder.
#[test]
fn places_that_cannot_move_are_refused_or_stay_local() {
    let mac = Machine::new("mac", "bia");
    let context = mac.custom_context();
    let odd = format!("{}/Jogo", mac.drive);
    let error = custom_path::encode(&odd, &context).unwrap_err();
    assert_eq!(error.message, "cloud_save_custom_path_non_portable");
    let local = custom_path::encode(&format!("{}/Saves", mac.home), &context).unwrap();
    assert_eq!(local.raw_path, "<custom><mac><home>/Saves");
    for other in machines().into_iter().filter(|m| m.platform != "mac") {
        let error = custom_path::decode(&local.raw_path, &other.custom_context()).unwrap_err();
        assert_eq!(error.message, "cloud_save_custom_path_foreign_platform");
    }
}
