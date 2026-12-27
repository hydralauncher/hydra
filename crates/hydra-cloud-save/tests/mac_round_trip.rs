//! A save that a Windows game makes in its Wine prefix on a Mac, up to the
//! cloud and down to another Mac, and both changed at once. The cloud is a
//! small server in this file that answers like the Hydra API.
#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use hydra_cloud_save::ctx::Ctx;
use hydra_cloud_save::launch::{before_launch_prepared, prepare_prefix_for_cloud_save, PreLaunch};
use hydra_cloud_save::model::{ConflictResolution, GameId, SyncAction, SyncTrigger};
use hydra_cloud_save::sync::{resolve_conflict, sync_game};
use hydra_core::api::HydraApi;
use hydra_db::{keys, Db};
use serde_json::{json, Value};

const GAME: &str = "900000001";
const SAVES: &str = "AppData/Local/Jogo é/Saved";

#[derive(Default)]
struct Cloud {
    /// What `prepare-snapshot` was sent, and its version.
    active: Option<(Value, u64)>,
    prepared: Option<Value>,
    blobs: HashMap<String, Vec<u8>>,
    /// Another device commits this right after the next prepare.
    overtake: Option<Value>,
}

type Answer = (u16, Vec<u8>);

fn answer(cloud: &mut Cloud, base: &str, method: &str, target: &str, body: Vec<u8>) -> Answer {
    let path = target.split('?').next().unwrap();
    let ok = |value: Value| (200, value.to_string().into_bytes());
    let stale = || {
        let error = json!({"code": "game/cloud-save-version-conflict", "message": "stale"});
        (409, error.to_string().into_bytes())
    };
    let files = |snapshot: &Value| snapshot["files"].as_array().unwrap().clone();
    let size = |snapshot: &Value| -> u64 {
        let files = snapshot["files"].as_array().unwrap();
        files.iter().map(|f| f["sizeBytes"].as_u64().unwrap()).sum()
    };
    if let Some(hash) = path.strip_prefix("/blob/") {
        if method == "PUT" {
            cloud.blobs.insert(hash.into(), body);
            return (200, Vec::new());
        }
        return (200, cloud.blobs[hash].clone());
    }
    match path.strip_prefix("/profile/cloud-saves/") {
        None if path.ends_with("/save-rules") => ok(json!({
            "formatVersion": 1,
            "shop": "steam",
            "objectId": GAME,
            "revision": "1",
            "installDirs": ["Jogo"],
            "executables": ["jogo.exe"],
            "files": [{
                "path": "<winLocalAppData>/Jogo é/Saved",
                "tags": ["save"],
                "when": [{"os": "windows"}],
            }],
        })),
        Some("snapshots") => ok(match &cloud.active {
            None => json!([]),
            Some((snapshot, version)) => json!([{
                "id": "snapshot",
                "version": version,
                "createdAt": "2026-01-01T00:00:00Z",
                "updatedAt": "2026-01-01T00:00:00Z",
                "fileCount": files(snapshot).len(),
                "totalSizeBytes": size(snapshot),
                "aggregateHash": snapshot["snapshotHash"],
            }]),
        }),
        Some("snapshot-restore-manifest") => {
            let (snapshot, version) = cloud.active.as_ref().unwrap();
            ok(json!({
                "snapshot": {
                    "id": "snapshot",
                    "version": version,
                    "shop": "steam",
                    "objectId": GAME,
                },
                "customPathRawPaths": snapshot["customPathRawPaths"],
                "variants": snapshot["variants"],
                "files": snapshot["files"],
            }))
        }
        Some("snapshot-download-urls") => {
            let mut files = files(&cloud.active.as_ref().unwrap().0);
            for file in &mut files {
                let hash = file["hash"].as_str().unwrap();
                file["downloadUrl"] = json!(format!("{base}/blob/{hash}"));
            }
            ok(json!(files))
        }
        Some("prepare-snapshot") => {
            let proposal: Value = serde_json::from_slice(&body).unwrap();
            let version = cloud.active.as_ref().map_or(0, |(_, version)| *version);
            if proposal["baseVersion"] != version {
                return stale();
            }
            let uploads = files(&proposal).into_iter().map(|file| {
                let hash = file["hash"].as_str().unwrap();
                let bytes: Vec<u8> = (0..hash.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hash[at..at + 2], 16).unwrap())
                    .collect();
                json!({
                    "variantId": file["variantId"],
                    "rawPath": file["rawPath"],
                    "relativePath": file["relativePath"],
                    "status": "upload",
                    "uploadUrl": format!("{base}/blob/{hash}"),
                    "requiredHeaders": {
                        "Content-Length": file["sizeBytes"].to_string(),
                        "x-amz-checksum-sha256":
                            base64::engine::general_purpose::STANDARD.encode(bytes),
                    },
                })
            });
            let answer = json!({
                "pendingSnapshotId": "pending",
                "snapshotHash": proposal["snapshotHash"],
                "files": uploads.collect::<Vec<_>>(),
            });
            cloud.prepared = Some(proposal);
            if let Some(snapshot) = cloud.overtake.take() {
                cloud.active = Some((snapshot, version + 1));
            }
            ok(answer)
        }
        Some("commit-snapshot") => {
            let snapshot = cloud.prepared.take().unwrap();
            let version = cloud.active.as_ref().map_or(0, |(_, version)| *version);
            if snapshot["baseVersion"] != version {
                return stale();
            }
            let answer = json!({
                "snapshotId": "snapshot",
                "version": version + 1,
                "fileCount": files(&snapshot).len(),
                "totalSizeBytes": size(&snapshot),
                "aggregateHash": snapshot["snapshotHash"],
            });
            cloud.active = Some((snapshot, version + 1));
            ok(answer)
        }
        _ => (404, b"{}".to_vec()),
    }
}

fn serve(stream: TcpStream, cloud: &Mutex<Cloud>, base: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let mut words = first.split(' ');
    let (method, target) = (words.next().unwrap(), words.next().unwrap_or_default());
    let (status, body) = answer(&mut cloud.lock().unwrap(), base, method, target, body);
    let mut stream = reader.into_inner();
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

/// A Mac with the game installed and started once.
struct Mac {
    ctx: Ctx,
    executable: String,
    prefix: PathBuf,
    saves: PathBuf,
    running: Arc<AtomicBool>,
}

fn game() -> GameId {
    GameId::new("steam", GAME)
}

fn make_prefix(prefix: &Path) {
    let profile = prefix.join("drive_c/users/steamuser");
    std::fs::create_dir_all(prefix.join("dosdevices")).unwrap();
    for folder in ["Documents", "AppData/Roaming", "AppData/Local"] {
        std::fs::create_dir_all(profile.join(folder)).unwrap();
    }
    for file in ["system.reg", "userdef.reg"] {
        std::fs::write(prefix.join(file), "WINE REGISTRY Version 2\n").unwrap();
    }
    let user = "WINE REGISTRY Version 2\n\n[Volatile Environment] 1\n\"USERPROFILE\"=\"C:\\\\users\\\\steamuser\"\n";
    std::fs::write(prefix.join("user.reg"), user).unwrap();
}

impl Mac {
    fn new(root: &Path, name: &str) -> Mac {
        let data = root.join(name).join("data");
        let prefix = data.join("wine-prefixes").join(GAME);
        make_prefix(&prefix);
        let executable = root.join(name).join("Games/Jogo/Jogo.exe");
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        std::fs::write(&executable, "MZ").unwrap();

        let db = Arc::new(Db::open(data.join("db")).unwrap());
        let record = json!({
            "shop": "steam",
            "objectId": GAME,
            "title": "Jogo",
            "executablePath": executable,
            "winePrefixPath": prefix,
        });
        db.put_in(keys::GAMES, &game().level_key(), &record)
            .unwrap();
        let user = json!({"id": "ana", "subscription": {"expiresAt": "2099-01-01T00:00:00Z"}});
        db.put(keys::USER, &user).unwrap();
        let session = json!({
            "accessToken": "made-up",
            "refreshToken": "made-up",
            "tokenExpirationTimestamp": 4_000_000_000_000_i64,
        });
        db.put(keys::AUTH, &session).unwrap();
        let client = reqwest::blocking::Client::builder().no_proxy().build();
        let running = Arc::new(AtomicBool::new(false));
        let runs = running.clone();
        Mac {
            ctx: Ctx {
                api: Arc::new(HydraApi::new(db.clone(), client.unwrap())),
                db,
                temp_dir: data.join("temp"),
                user_data: data,
                is_game_running: Box::new(move |_| runs.load(Ordering::SeqCst)),
                emit: Box::new(|_| {}),
            },
            executable: executable.to_string_lossy().into_owned(),
            saves: prefix.join("drive_c/users/steamuser").join(SAVES),
            prefix,
            running,
        }
    }

    fn play(&self, text: &str) {
        std::fs::create_dir_all(self.saves.join("Perfil 1")).unwrap();
        std::fs::write(self.saves.join("Perfil 1/jogo.sav"), text).unwrap();
    }

    fn save(&self) -> String {
        std::fs::read_to_string(self.saves.join("Perfil 1/jogo.sav")).unwrap()
    }

    fn sync(&self, trigger: SyncTrigger) -> SyncAction {
        let result = sync_game(&self.ctx, &game(), trigger, None, None, None);
        result.map_err(|error| error.message).unwrap().action
    }

    /// What "Play" does before the game starts.
    fn before_play(&self) -> PreLaunch {
        let prefix = self.prefix.to_string_lossy();
        let make = |prefix: &str| {
            make_prefix(Path::new(prefix));
            Ok(())
        };
        let same = |prefix: &str| prefix.to_string();
        let prepared = prepare_prefix_for_cloud_save(&self.ctx, Some(&prefix), make, same);
        before_launch_prepared(&self.ctx, &game(), &self.executable, &prepared)
    }

    fn resolve(&self, resolution: ConflictResolution) -> SyncAction {
        let result = resolve_conflict(&self.ctx, &game(), resolution, None);
        result.map_err(|error| error.message).unwrap().action
    }
}

#[test]
fn a_save_in_a_prefix_goes_up_and_comes_down_and_never_overwrites_a_newer_one() {
    // not the system's temporary folder, a protected place for saves
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("round trip é");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("home")).unwrap();
    let root = root.canonicalize().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let _ = rustls::crypto::ring::default_provider().install_default();
    // SAFETY: the only test of this binary, before its first thread.
    unsafe {
        std::env::set_var("HOME", root.join("home"));
        std::env::set_var("HYDRA_STEAM_PATH", root.join("home/no steam"));
        std::env::set_var("MAIN_VITE_API_URL", &base);
        std::env::set_var("NO_PROXY", "127.0.0.1");
        std::env::remove_var("HYDRA_CLOUD_SAVE_DRY_RUN");
        std::env::remove_var("HYDRA_TEST_MODE");
    }
    let cloud = Arc::new(Mutex::new(Cloud::default()));
    let server = cloud.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = serve(stream, &server, &base);
        }
    });
    // the save in the cloud, and its version
    let stored = || {
        let cloud = cloud.lock().unwrap();
        let (snapshot, version) = cloud.active.as_ref().unwrap();
        let hash = snapshot["files"][0]["hash"].as_str().unwrap();
        let text = String::from_utf8(cloud.blobs[hash].clone()).unwrap();
        (text, *version)
    };
    let is = |text: &str, version: u64| (text.to_string(), version);
    // which rules a game has is asked with the app's own context
    hydra_cloud_save::ctx::init(Mac::new(&root, "app").ctx);
    let (one, two) = (Mac::new(&root, "one"), Mac::new(&root, "two"));

    // up from the first Mac when the game ends, down on the second before it starts
    one.play("level 1");
    assert_eq!(one.sync(SyncTrigger::PostExit), SyncAction::Upload);
    assert_eq!(stored(), is("level 1", 1));
    assert_eq!(two.sync(SyncTrigger::PreLaunch), SyncAction::Restore);
    assert_eq!(two.save(), "level 1");
    // and back
    two.play("level 2");
    assert_eq!(two.sync(SyncTrigger::PostExit), SyncAction::Upload);
    assert_eq!(one.sync(SyncTrigger::PreLaunch), SyncAction::Restore);
    assert_eq!(one.save(), "level 2");
    assert_eq!(one.sync(SyncTrigger::PreLaunch), SyncAction::None);

    // both played: neither the cloud nor the Mac changes until the user chooses
    let both_play = |on_two: &str, on_one: &str| {
        two.play(on_two);
        assert_eq!(two.sync(SyncTrigger::PostExit), SyncAction::Upload);
        one.play(on_one);
        let newest = stored();
        assert_eq!(newest.0, on_two);
        for trigger in [
            SyncTrigger::PostExit,
            SyncTrigger::PreLaunch,
            SyncTrigger::GamePageOpen,
            SyncTrigger::Manual,
        ] {
            assert_eq!(one.sync(trigger), SyncAction::Conflict, "{trigger:?}");
            assert_eq!(one.save(), on_one);
            assert_eq!(stored(), newest);
        }
    };
    both_play("level 9 on two", "level 3 on one");
    one.resolve(ConflictResolution::KeepRemote);
    assert_eq!(one.save(), "level 9 on two");
    assert_eq!(stored(), is("level 9 on two", 3));
    both_play("level 10 on two", "level 11 on one");
    let other = cloud.lock().unwrap().active.clone().unwrap().0;
    one.resolve(ConflictResolution::KeepLocal);
    assert_eq!(one.save(), "level 11 on one");
    assert_eq!(stored(), is("level 11 on one", 5));
    assert_eq!(two.sync(SyncTrigger::PreLaunch), SyncAction::Restore);
    assert_eq!(two.save(), "level 11 on one");

    // a Mac that already has a save of its own when it first syncs
    let three = Mac::new(&root, "three");
    three.play("an old game");
    for trigger in [SyncTrigger::PreLaunch, SyncTrigger::PostExit] {
        assert_eq!(three.sync(trigger), SyncAction::Conflict, "{trigger:?}");
        assert_eq!(three.save(), "an old game");
        assert_eq!(stored(), is("level 11 on one", 5));
    }
    // "Play" asks first
    let ask = PreLaunch::Blocked(Some("openCloudSaveConflict"));
    assert_eq!(three.before_play(), ask);
    assert_eq!(three.save(), "an old game");

    // the first "Play" on a Mac where the game has no prefix yet
    let four = Mac::new(&root, "four");
    std::fs::remove_dir_all(&four.prefix).unwrap();
    assert_eq!(four.before_play(), PreLaunch::Proceed);
    assert_eq!(four.save(), "level 11 on one");

    // another device is faster while this one uploads
    one.play("level 12");
    cloud.lock().unwrap().overtake = Some(other);
    assert_eq!(one.sync(SyncTrigger::PostExit), SyncAction::Conflict);
    assert_eq!(one.save(), "level 12");
    assert_eq!(stored(), is("level 10 on two", 6));

    // nothing moves while the game runs
    let before = stored();
    one.play("level 13");
    one.running.store(true, Ordering::SeqCst);
    let error = sync_game(&one.ctx, &game(), SyncTrigger::Manual, None, None, None).err();
    assert!(error.unwrap().is("cloud_save_game_running"));
    assert_eq!((one.save(), stored()), ("level 13".into(), before));
    std::fs::remove_dir_all(&root).unwrap();
}
