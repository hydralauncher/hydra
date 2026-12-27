//! On macOS a game's Wine prefix has links to Valve's Steam client, with the
//! user's login in it. None of it may go into a cloud save.
#![cfg(target_os = "macos")]

use std::path::Path;

use hydra_cloud_save::cloud_save::hashing::hash_local_save_file;
use hydra_cloud_save::cloud_save::path_resolution::{ResolvedCloudSavePath, ResolvedCloudSaveRule};
use hydra_cloud_save::cloud_save::restore::replace_restore_targets;
use hydra_cloud_save::cloud_save::save_scanner::scan_resolved_save_rules;
use hydra_cloud_save::custom_path::{canonicalize_selected, CustomPathContext};

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

async fn scan(path: &Path) -> Vec<String> {
    let rule = ResolvedCloudSaveRule {
        rule_id: "rule".into(),
        kind: "dir".into(),
        raw_path: "<winLocalAppData>".into(),
        source: "manifest".into(),
        tags: Vec::new(),
        when: Vec::new(),
        resolved_paths: vec![ResolvedCloudSavePath {
            path: text(path),
            case_sensitive: true,
            dynamic: false,
            scan_root: None,
        }],
        unresolved_tokens: Vec::new(),
    };
    let scanned = scan_resolved_save_rules(vec![rule]).await.ok().unwrap();
    let paths = scanned.into_iter().flat_map(|rule| rule.scanned_paths);
    paths
        .flat_map(|path| path.files)
        .map(|file| file.absolute_path)
        .collect()
}

#[tokio::test]
async fn steams_login_is_never_a_save() {
    // not the system's temporary folder, which holds no custom saves on a Mac
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("steam login");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    // SAFETY: the only test of this binary.
    unsafe {
        std::env::set_var("HYDRA_USER_DATA", folder.join("data"));
        std::env::remove_var("HYDRA_STEAM");
    }
    let steam = folder.join("data/mac-wine/steam-client/prefix/Local/Steam");
    let prefix = folder.join("data/wine-prefixes/1");
    let local = prefix.join("drive_c/users/ana/AppData/Local");
    std::fs::create_dir_all(&steam).unwrap();
    std::fs::create_dir_all(local.join("Game")).unwrap();
    std::fs::write(steam.join("local.vdf"), "login").unwrap();
    std::fs::write(local.join("Game/1.sav"), "save").unwrap();
    std::os::unix::fs::symlink(&steam, local.join("Steam")).unwrap();

    // everything there, the folder itself, and one file
    assert_eq!(scan(&local).await, [text(&local.join("Game/1.sav"))]);
    assert!(scan(&local.join("Steam")).await.is_empty());
    assert!(scan(&local.join("Steam/local.vdf")).await.is_empty());

    // a folder that the user picks
    let context = CustomPathContext {
        platform: "mac".into(),
        home_dir: text(&folder),
        windows_compatibility: true,
        wine_prefix_path: Some(text(&prefix)),
        wine_user_profile_path: Some(text(&prefix.join("drive_c/users/ana"))),
        ..Default::default()
    };
    let pick = |path: &Path| canonicalize_selected(&text(path), &context, "dir");
    pick(&local.join("Game")).unwrap();
    for login in [&local.join("Steam"), &steam] {
        let refused = pick(login).err().unwrap();
        assert!(refused.is("cloud_save_custom_path_symlink_ancestor"));
    }

    // and nothing is restored over it
    let staged = folder.join("staged");
    std::fs::write(&staged, "other").unwrap();
    let hash = hash_local_save_file(text(&staged)).await.ok().unwrap();
    let restore = |root: &str, name: &str| {
        std::fs::write(&staged, "other").unwrap();
        let root = local.join(root);
        serde_json::from_value(serde_json::json!({
            "variantId": "v",
            "rawPath": "<winLocalAppData>",
            "relativePath": name,
            "targetPath": root.join(name),
            "restoreRootPath": root,
            "lastModifiedAt": "2026-01-01T00:00:00Z",
            "action": "restore",
            "tempPath": staged,
            "expectedHash": hash,
        }))
        .unwrap()
    };
    let game = replace_restore_targets(vec![restore("Game", "1.sav")]).await;
    assert_eq!(game.ok().unwrap().restored_files.len(), 1);
    let login = replace_restore_targets(vec![restore("Steam", "local.vdf")]).await;
    assert!(login.map_or(true, |result| result.restored_files.is_empty()));
    let read = |path: &str| std::fs::read_to_string(local.join(path)).unwrap();
    assert_eq!(read("Game/1.sav"), "other");
    assert_eq!(read("Steam/local.vdf"), "login");
    std::fs::remove_dir_all(&folder).unwrap();
}
