use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{LazyLock, Mutex, Once};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::watcher::{Lifecycle, add_lifecycle_hook};

const LOG: &str = "achievements";
const RELEASE_TAG: &str = "813";
const DOWNLOAD_URL: &str = "https://github.com/grasmanek94/UniverseLAN/releases/download";
const VERIFIED_FILE: &str = ".sha256";
const PINNED_BUILDS: [(&str, &str); 69] = [
    (
        "1.57.0",
        "089e726680a455709e979eaf9780aedc685190b4721ab8b4a5e8206a1749fc15",
    ),
    (
        "1.60.0",
        "2b6f1f30fdb47d3f2bb0654d52b87d19f353989e29ef537291bdd244f2db7508",
    ),
    (
        "1.61.0",
        "fdc7523400abc240912c19349fd50f37aafbbce39c027c5cf81e96f3f70c20d1",
    ),
    (
        "1.64.0",
        "15d7f3e93b4093d2c2306c10023ed24a0cb8d89868eab2de87defd6c555d1fd4",
    ),
    (
        "1.66.0",
        "edde1959e2bd1d4dde077dd697577b3077fa95936c8a089d33a2a468becf2309",
    ),
    (
        "1.67.0",
        "7f340af9d173436b49991f8a9efea7f3f7ab36da1767d01945f2932fb1220d58",
    ),
    (
        "1.68.0",
        "d1d2a7a7bc936804ca2855b2a102132d399a9d648720b133738b692c062cf9ef",
    ),
    (
        "1.69.0",
        "e254fcae5c95102811465f144971ef25218643a03e188260552d23ec98f454a9",
    ),
    (
        "1.70.0",
        "f1375abf7d9ff3d52ec9dcfa9d4c7632d9f42a099692fd76d7ea2ac849c6d909",
    ),
    (
        "1.72.0",
        "7b901212be38c41d980401b280d98627d03f9e2df629d8c25c9dd029203d6fc3",
    ),
    (
        "1.73.0",
        "7dcdf6369800d30035fe320d7473c4eb8b5ce28864301a426a446fc235f99edc",
    ),
    (
        "1.74.0",
        "baab4138d596959c4d4a2be4bcf5fd77c93bff59e0f569401526a3d5ccc788ab",
    ),
    (
        "1.75.0",
        "311e376ec6ab1090db492a94b57dff515e1f23da74475e9efbda7383ca1d6fe4",
    ),
    (
        "1.76.0",
        "00f819af3bc8af2607fa5653482ee24475a0b68a8730c30c419f40f0454dfc72",
    ),
    (
        "1.77.0",
        "27ac33d5d1c95d379918500ed7874573e52c519a9c5f43569c3140f66b8d4f74",
    ),
    (
        "1.80.0",
        "5bfa290a95d8700962ed9f5c3f03e48c99038a37332c33b1c2636dc43a15ba56",
    ),
    (
        "1.87.0",
        "fde42ee6bb72a4122bf6ebd40160fbd0a8de6c334b862c2efffa803878113196",
    ),
    (
        "1.92.0",
        "9f92c6445a1eb105fc5792f4211640b82e0b67b33e5409fe0c642dc35cb9e579",
    ),
    (
        "1.95.0",
        "7dd8c2d585611793ebd90f96798dbd2cd79f6ad77fafa68efa73ccd136f72130",
    ),
    (
        "1.99.0",
        "1370d38da53fd1386989229cd8a0f7ce92795a6349159c4de9eb12d04e8f73cb",
    ),
    (
        "1.100.2",
        "1c5b16b40650ea0558d5c357edc87a71dd7ce4a9087866de30a7de9b660ddde0",
    ),
    (
        "1.104.2",
        "902ef6dda3d71d84ed50deedaa0ace072323bc627b7f600daf9abfdbd78ccde9",
    ),
    (
        "1.104.3",
        "76519c88a839faacba4f17bbe376d8d87738c3de6060eec8f4853ec938870000",
    ),
    (
        "1.104.4",
        "fa936215c56ae78af9aec023dcd9748ede8f025291f8ac36b70eb68a81bcfb42",
    ),
    (
        "1.106.0",
        "5923995d6ec845032ea94a1dadaaadb4d2d9765d6f8566e0a6b4bccbdf1739ec",
    ),
    (
        "1.109.0",
        "627c4649b02968833a1475f602fcb50ac7b554a4c7948f7a29cc96756e6e3205",
    ),
    (
        "1.112.2",
        "0df729cae89d891cee789d14f0bf1074daef03d28a939305602e80f8fcd18592",
    ),
    (
        "1.113.1",
        "6df68c26df8a9b40ae438a0db507b32caa40363d0a72ed2e7df142ebd8635d12",
    ),
    (
        "1.113.3",
        "93462035f70b1a733d4f3c6648e3709553583dde3bc6068600f932f66b12e99a",
    ),
    (
        "1.114.9",
        "ac889c5262499be731a0b8b6a211134cb3a65ab66deea561df166cb0543813ff",
    ),
    (
        "1.121.2",
        "09e49ed744d600440a67b293c031a4fb5f6913bcb89efa34ac08c697b87457b8",
    ),
    (
        "1.124.0",
        "b4f10b8a9a68a6331ae584e43c0f606403428a2422a0a15ffe5fa8c14a5d4819",
    ),
    (
        "1.125.2",
        "86c5020f1d3d07cb4bcf21e0bb19595a79e5de90e0ad07d0e090a8643bf4adb9",
    ),
    (
        "1.126.1",
        "70d1c9331de021d9056e0ecc2b2c71d6da44746220849e24466e24b77aac00bc",
    ),
    (
        "1.127.0",
        "7dd4d91e3aa69c33c9a6116d34b1b9b4072aa9fba6a81d6400660c4a3cf918ac",
    ),
    (
        "1.128.3",
        "06a542a0d033d829f9ad38a981d8cc14d99c2d5af1f0c0a5742ae5e145fd7fcf",
    ),
    (
        "1.130.0",
        "43f9e43ca50dd9e7fc0f4a2aa383c58df8efad3ff9ae50b0c4074e0680a36574",
    ),
    (
        "1.131.3",
        "4b135a398689c81a215798980b120124a1ef591bb0ea9bf37f81981e3f0b8458",
    ),
    (
        "1.132.1",
        "cf7cc3b4d4a709411f0c638432534454dfbbee44b34312456cfac01f45fe2ac1",
    ),
    (
        "1.133.0",
        "e633910453498e25ba580cfa030805503e4381649dbea7a8a6f80339282fa99b",
    ),
    (
        "1.133.6",
        "9d9b57cfd972c70b154d8100847504c06af10f07cd16848d6075dca346181294",
    ),
    (
        "1.134.8",
        "af9d61a718e5f72ae53e9e71ea5cf15ac4e7c531134033d799d429446766ea2e",
    ),
    (
        "1.134.9",
        "4b44c4b078bc089ed3e733ef84aa9c98ffc1ac9ee1c3ce4b774f8b7e9460ac86",
    ),
    (
        "1.134.10",
        "b5a51aa2be2e2941615da9f068ef9901770fac5b2659278ad499e1a21b0c087e",
    ),
    (
        "1.135.0",
        "a7651e97529c19368b334c29e6705fbe94c74b45d524b87b8db02769eb7dc3cd",
    ),
    (
        "1.138.0",
        "1857819afb412a445196811c6e182c5ffc1f1b9c64e15de23928f9fe4a70bf1b",
    ),
    (
        "1.139.2",
        "35db753b5f0420662565c52db0faf5171763aa351ee7e92eef09bf81caa0110c",
    ),
    (
        "1.139.5",
        "46369918af1e24c3cdbe2229a4165c53a9066be220a91f34c5ec4b143853fa95",
    ),
    (
        "1.139.6",
        "093e28e061c0bba258450e14398f57dcdc5fcb4e70734462a5a6149e397bc71e",
    ),
    (
        "1.139.9",
        "5af29cec8f840520bb5a44bf4f520bbb69e879d0dc904b800c538491f29883d0",
    ),
    (
        "1.140.0",
        "a8a17b472febec2026ae3d338c78be074771217ca8b223582d655f43a5bcf158",
    ),
    (
        "1.142.0",
        "296b68987d26c7712efd3b88ecbb6b5de2dac58b7aeb6641637f8980829e73b0",
    ),
    (
        "1.144.1",
        "24b5f3e4f1a79e81ce0c4f3c5d693b86e5dec198c06faab6f760bc4492f77a39",
    ),
    (
        "1.148.1",
        "d6c0136c17dca2bd8be1d7396e75b00b26ce0f41c8cb73907a461068a2e17d09",
    ),
    (
        "1.148.2",
        "9971209d9cde6d4ab65282102cc2f6e42b39ef42bfb0722590c14551f9b1aaa3",
    ),
    (
        "1.148.3",
        "42e4b4e9c82d9105fa62b19f03c86d799c8626d963ce90b02f0efb9e8479d0a8",
    ),
    (
        "1.148.5",
        "83b8666ca998b9354a599ab29ae299ac93b5ad47e80142a29b558170ec56a6b4",
    ),
    (
        "1.148.6",
        "1b147e8a7587f5f2072b334aa6643eca5f01a8a9d1e5daac137399d5abbd8b5b",
    ),
    (
        "1.148.7",
        "cadaf604e7be4639a441689325d036a9da1f616073a8640c3642473a39cee32d",
    ),
    (
        "1.148.11",
        "4ff91d81b489f70d61a3919db22567587f59b89d376917a330590ad20df30fc9",
    ),
    (
        "1.148.14",
        "e4e18a6ba53541f0c6dbd15c3ddea5f3fc671e7fe88513922e7905637e42431b",
    ),
    (
        "1.149.0",
        "169e11a0e068b96006d92dbab47c443580f24e8043313f8c97d93d3dcaae46a1",
    ),
    (
        "1.150.0",
        "e8fc4b9c807c02efba02e05c20f88702dac472e02bb6be30bb615e9e29cdbaf2",
    ),
    (
        "1.151.0",
        "2c2998ff251243ebd7990e7e80c3faab5f869625fa098483d629a8c61d9ee77e",
    ),
    (
        "1.152.1",
        "daca383b6331466d124727587b4c1ad92d83f21b8119d0bf31f3d03361cee9a1",
    ),
    (
        "1.152.2",
        "22b74552e21a8d228bbcd2c089c1267b8a03d8b26ec1223e38be3b1c500da9e9",
    ),
    (
        "1.152.6",
        "040a4fe86d67bbda035f3a9e308e348d6e8b0860be95bbd5fe7c114f1f7ea99d",
    ),
    (
        "1.152.9",
        "e3d3bec539b3a01cac59a5beabe5d08b7c47691871e07fc61775d27cde235715",
    ),
    (
        "1.152.11",
        "aedbb8fcf6f855a2fe5b93320b1e4fa0b67193cbbb502ae4c9b69c73a9ef1d66",
    ),
];
const README_URL: &str =
    "https://raw.githubusercontent.com/grasmanek94/UniverseLAN/master/README.MD";
const TABLE_HEADER: &str = "UniverseLAN Release";
const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15);
const SERVER_START_DELAY: Duration = Duration::from_millis(300);
const DATA_DIRS: [&str; 2] = ["UniverseLANData", "UniverseLANServerData"];
const SKIPPED_DATA_FILES: [&str; 2] = ["Achievements.ini", "Stats.ini"];

static SERVERS: LazyLock<Mutex<HashMap<String, Child>>> = LazyLock::new(Default::default);
static HOOK: Once = Once::new();

struct Galaxy {
    dll: PathBuf,
    is64: bool,
}

impl Galaxy {
    fn dir(&self) -> &Path {
        self.dll.parent().unwrap_or(Path::new(""))
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.dll.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        self.dll.with_file_name(name)
    }

    fn backup(&self) -> PathBuf {
        self.sibling(".BAK")
    }

    fn marker(&self) -> PathBuf {
        self.sibling(".UNIVERSELAN")
    }

    fn staged(&self) -> PathBuf {
        self.sibling(".UNIVERSELAN.new")
    }

    fn server(&self) -> PathBuf {
        self.dir().join(if self.is64 {
            "UniverseLANServer64.exe"
        } else {
            "UniverseLANServer.exe"
        })
    }

    fn deployed(&self) -> bool {
        self.backup().is_file() && self.dll.is_file() && self.server().is_file()
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| {
            e.file_name().to_string_lossy().eq_ignore_ascii_case(name)
                && e.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
}

fn find_galaxy(executable: &Path) -> Vec<Galaxy> {
    let mut found = Vec::new();
    for dir in hydra_core::achievement_game_files::collect_emulator_directories(executable) {
        for (name, is64) in [("Galaxy64.dll", true), ("Galaxy.dll", false)] {
            if let Some(dll) = find_file(&dir, name)
                && !found.iter().any(|g: &Galaxy| g.dll == dll)
            {
                found.push(Galaxy { dll, is64 });
            }
        }
    }
    found
}

fn file_version(dll: &Path) -> Option<String> {
    let bytes = std::fs::read(dll).ok()?;
    const SIGNATURE: [u8; 4] = [0xbd, 0x04, 0xef, 0xfe];
    let offset = bytes.windows(4).position(|w| w == SIGNATURE)?;
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(offset + at..offset + at + 4)?.try_into().ok()?,
        ))
    };
    let (ms, ls) = (word(8)?, word(12)?);
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xffff,
        ls >> 16,
        ls & 0xffff
    ))
}

fn version_parts(text: &str) -> Vec<u32> {
    let mut parts: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    parts.truncate(4);
    parts
}

fn same_version(a: &str, b: &str) -> bool {
    version_parts(a) == version_parts(b)
}

fn parse_table(readme: &str) -> Vec<(String, Vec<String>)> {
    let mut rows = Vec::new();
    let mut inside = false;
    for line in readme.lines() {
        let trimmed = line.trim();
        if !inside {
            inside = trimmed.starts_with('|') && trimmed.contains(TABLE_HEADER);
            continue;
        }
        if !trimmed.starts_with('|') {
            break;
        }
        let cells: Vec<&str> = trimmed.trim_matches('|').split('|').collect();
        if cells.len() < 2 || cells[0].contains(":-") {
            continue;
        }
        let release = cells[0].trim().to_string();
        let versions = cells[1]
            .split("<br>")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        if !release.is_empty() && release != "-" {
            rows.push((release, versions));
        }
    }
    rows
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())
}

fn compatibility_table(cache: &Path) -> Vec<(String, Vec<String>)> {
    let cached = cache.join("compatibility.json");
    let fetched = http().ok().and_then(|client| {
        client
            .get(README_URL)
            .timeout(Duration::from_secs(10))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.text())
            .ok()
    });
    if let Some(readme) = fetched {
        let rows = parse_table(&readme);
        if !rows.is_empty() {
            if let Ok(text) = serde_json::to_string(&rows) {
                let _ = std::fs::create_dir_all(cache);
                let _ = std::fs::write(&cached, text);
            }
            return rows;
        }
    }
    std::fs::read(&cached)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn release_for(sdk: &str, table: &[(String, Vec<String>)]) -> String {
    table
        .iter()
        .find(|(_, versions)| versions.iter().any(|v| same_version(v, sdk)))
        .map_or_else(|| sdk.to_string(), |(release, _)| release.clone())
}

fn pinned_build(release: &str) -> Option<(&'static str, &'static str)> {
    PINNED_BUILDS
        .iter()
        .copied()
        .find(|(version, _)| same_version(version, release))
}

fn asset_name(version: &str) -> String {
    format!("UniverseLAN-{version}-Build-{RELEASE_TAG}-x64_x86")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn cached_build(cache: &Path, release: &str) -> Option<PathBuf> {
    let (version, digest) = pinned_build(release)?;
    let build = cache.join(asset_name(version));
    let verified = std::fs::read_to_string(build.join(VERIFIED_FILE))
        .is_ok_and(|recorded| recorded.trim() == digest);
    (verified
        && build.join("Galaxy64.dll").is_file()
        && build.join("UniverseLANServer64.exe").is_file())
    .then_some(build)
}

fn extract(bytes: &[u8], target: &Path) -> Result<(), String> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let staging = target.with_extension("partial");
    let _ = std::fs::remove_dir_all(&staging);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let path = staging.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_dir_all(target);
    std::fs::rename(&staging, target).map_err(|e| e.to_string())
}

fn download_build(cache: &Path, release: &str) -> Result<PathBuf, String> {
    let (version, digest) = pinned_build(release)
        .ok_or_else(|| format!("no pinned UniverseLAN build for {release}"))?;
    let name = asset_name(version);
    let url = format!("{DOWNLOAD_URL}/{RELEASE_TAG}/{name}.zip");
    log::info!(target: LOG, "Downloading {name}.zip");
    let response = http()?
        .get(&url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .take(MAX_ARCHIVE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let actual = sha256_hex(&bytes);
    if actual != digest {
        return Err(format!(
            "{name}.zip has SHA-256 {actual}, expected {digest}: not used"
        ));
    }
    let target = cache.join(&name);
    extract(&bytes, &target)?;
    std::fs::write(target.join(VERIFIED_FILE), digest).map_err(|e| e.to_string())?;
    Ok(target)
}

struct GogIds {
    root: Option<String>,
    dlcs: Vec<String>,
}

fn gog_ids(executable: &Path) -> GogIds {
    let mut root = None;
    let mut games = Vec::new();
    for dir in hydra_core::achievement_game_files::collect_emulator_directories(executable) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !(name.starts_with("goggame-") && name.ends_with(".info")) {
                continue;
            }
            let Some(info) = std::fs::read(entry.path())
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let id = |key: &str| match info.get(key) {
                Some(Value::String(text)) => Some(text.trim().to_string()),
                Some(Value::Number(number)) => Some(number.to_string()),
                _ => None,
            };
            let (game, game_root) = (id("gameId"), id("rootGameId"));
            if let Some(game) = game.clone()
                && !games.contains(&game)
            {
                games.push(game);
            }
            if (game.is_some() && game == game_root) || root.is_none() {
                root = game_root;
            }
        }
    }
    let dlcs = games
        .into_iter()
        .filter(|g| Some(g) != root.as_ref())
        .collect();
    GogIds { root, dlcs }
}

fn random_key() -> String {
    use base64::Engine;
    let bytes: Vec<u8> = (0..4)
        .flat_map(|_| *uuid::Uuid::new_v4().as_bytes())
        .collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn replace_value(text: &str, key: &str, value: &str) -> String {
    text.lines()
        .map(|line| {
            let matches = line
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                && !line.trim_start().starts_with(';');
            if matches {
                format!("{key} = {value}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn copy_missing(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)?.flatten() {
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_missing(&from, &to)?;
        } else if !to.exists()
            && !SKIPPED_DATA_FILES
                .iter()
                .any(|s| entry.file_name().to_string_lossy().eq_ignore_ascii_case(s))
        {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn write_configs(build: &Path, ids: &GogIds, local_app_data: &Path) -> Result<(), String> {
    let local = local_app_data.join("UniverseLAN");
    std::fs::create_dir_all(&local).map_err(|e| e.to_string())?;
    let ini = local.join("UniverseLAN.ini");
    if !ini.exists() {
        let template =
            std::fs::read_to_string(build.join("UniverseLAN.ini")).map_err(|e| e.to_string())?;
        std::fs::write(&ini, replace_value(&template, "Key", &random_key()))
            .map_err(|e| e.to_string())?;
    }
    let Some(root) = &ids.root else {
        return Err("no goggame-*.info with a game id".into());
    };
    let game = local.join(root);
    let server_config = game.join("UniverseLANServerData").join("Config.ini");
    let new_server_config = !server_config.exists();
    for dir in DATA_DIRS {
        copy_missing(&build.join(dir), &game.join(dir)).map_err(|e| e.to_string())?;
    }
    if new_server_config && let Ok(text) = std::fs::read_to_string(&server_config) {
        let _ = std::fs::write(
            &server_config,
            replace_value(&text, "BindAddress", "127.0.0.1"),
        );
    }
    let dlc = game.join("UniverseLANData").join("DLC.ini");
    if let Ok(text) = std::fs::read_to_string(&dlc) {
        let missing: Vec<&String> = ids
            .dlcs
            .iter()
            .filter(|id| {
                !text.lines().any(|l| {
                    l.split_once('=')
                        .is_some_and(|(k, _)| k.trim() == id.as_str())
                })
            })
            .collect();
        if !missing.is_empty() {
            let mut text = text.trim_end().to_string();
            for id in missing {
                text.push_str(&format!("\r\n{id} = 1"));
            }
            text.push_str("\r\n");
            let _ = std::fs::write(&dlc, text);
        }
    }
    Ok(())
}

fn file_hash(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| sha256_hex(&bytes))
}

enum Ownership {
    Ours,
    Replaced,
    Unknown,
}

fn ownership(galaxy: &Galaxy, cache: &Path) -> Ownership {
    let Some(current) = file_hash(&galaxy.dll) else {
        return Ownership::Unknown;
    };
    match std::fs::read_to_string(galaxy.marker()) {
        Ok(recorded) if recorded.trim() == current => Ownership::Ours,
        Ok(_) => Ownership::Replaced,
        Err(_) if is_universelan_dll(&galaxy.dll, cache) => Ownership::Ours,
        Err(_) => Ownership::Unknown,
    }
}

fn deploy(galaxy: &Galaxy, build: &Path) -> Result<(), String> {
    let result = install(galaxy, build);
    let _ = std::fs::remove_file(galaxy.staged());
    result
}

fn install(galaxy: &Galaxy, build: &Path) -> Result<(), String> {
    let (dll, server) = if galaxy.is64 {
        ("Galaxy64.dll", "UniverseLANServer64.exe")
    } else {
        ("Galaxy.dll", "UniverseLANServer.exe")
    };
    let staged = galaxy.staged();
    std::fs::copy(build.join(dll), &staged).map_err(|e| e.to_string())?;
    let hash = file_hash(&staged).ok_or("the UniverseLAN DLL is unreadable")?;
    let undo_server = || {
        let _ = std::fs::remove_file(galaxy.server());
        let _ = std::fs::remove_file(galaxy.marker());
    };
    if let Err(error) = std::fs::copy(build.join(server), galaxy.server())
        .and_then(|_| std::fs::write(galaxy.marker(), &hash))
    {
        undo_server();
        return Err(error.to_string());
    }
    let backup = galaxy.backup();
    let new_backup = !backup.exists();
    if new_backup && let Err(error) = std::fs::rename(&galaxy.dll, &backup) {
        undo_server();
        return Err(error.to_string());
    }
    if let Err(error) = std::fs::rename(&staged, &galaxy.dll) {
        if new_backup {
            let _ = std::fs::rename(&backup, &galaxy.dll);
        }
        undo_server();
        return Err(error.to_string());
    }
    Ok(())
}

pub fn prepare(executable: &Path, cache: &Path, local_app_data: &Path) {
    if hydra_core::test_mode::block("UniverseLAN setup") {
        return;
    }
    let galaxies = find_galaxy(executable);
    if galaxies.is_empty() {
        return;
    }
    let ids = gog_ids(executable);
    let mut table = None;
    for galaxy in galaxies {
        if galaxy.deployed() {
            continue;
        }
        let Some(sdk) = file_version(&galaxy.dll) else {
            log::warn!(target: LOG, "No version in {}", galaxy.dll.display());
            continue;
        };
        let table = table.get_or_insert_with(|| compatibility_table(cache));
        let release = release_for(&sdk, table);
        let build = match cached_build(cache, &release) {
            Some(build) => Ok(build),
            None => download_build(cache, &release),
        };
        let result = build.and_then(|build| {
            write_configs(&build, &ids, local_app_data)?;
            deploy(&galaxy, &build)
        });
        match result {
            Ok(()) => log::info!(
                target: LOG,
                "UniverseLAN {release} set up for Galaxy SDK {sdk} at {}",
                galaxy.dll.display()
            ),
            Err(error) => log::error!(
                target: LOG,
                "UniverseLAN setup failed for {} (Galaxy SDK {sdk}): {error}",
                galaxy.dll.display()
            ),
        }
    }
    hide_console(&ids, local_app_data);
}

fn is_universelan_dll(dll: &Path, cache: &Path) -> bool {
    let (Some(name), Ok(current)) = (dll.file_name(), std::fs::read(dll)) else {
        return false;
    };
    std::fs::read_dir(cache)
        .map(|read| {
            read.flatten()
                .map(|e| e.path().join(name))
                .any(|candidate| std::fs::read(candidate).is_ok_and(|b| b == current))
        })
        .unwrap_or(false)
}

pub fn restore(executable: &Path, cache: &Path) {
    for galaxy in find_galaxy(executable) {
        if !galaxy.deployed() {
            continue;
        }
        let result = match ownership(&galaxy, cache) {
            Ownership::Ours => std::fs::rename(galaxy.backup(), &galaxy.dll),
            Ownership::Replaced => std::fs::remove_file(galaxy.backup()),
            Ownership::Unknown => {
                log::warn!(
                    target: LOG,
                    "Kept {} and its backup: Hydra cannot tell whether it installed it",
                    galaxy.dll.display()
                );
                Ok(())
            }
        }
        .and_then(|_| std::fs::remove_file(galaxy.server()));
        let _ = std::fs::remove_file(galaxy.marker());
        match result {
            Ok(()) => log::info!(
                target: LOG,
                "Restored the original Galaxy SDK at {}",
                galaxy.dll.display()
            ),
            Err(error) => log::error!(
                target: LOG,
                "Could not restore the Galaxy SDK at {}: {error}",
                galaxy.dll.display()
            ),
        }
    }
}

fn hide_console(ids: &GogIds, local_app_data: &Path) {
    let Some(root) = &ids.root else {
        return;
    };
    let config = local_app_data
        .join("UniverseLAN")
        .join(root)
        .join("UniverseLANData")
        .join("Config.ini");
    let Ok(text) = std::fs::read_to_string(&config) else {
        return;
    };
    let hidden = replace_value(&text, "EnableConsole", "0");
    if hidden.lines().ne(text.lines())
        && let Err(error) = std::fs::write(&config, hidden)
    {
        log::warn!(target: LOG, "Could not hide the UniverseLAN console: {error}");
    }
}

fn stop_server(key: &str) {
    let child = SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(key);
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
        log::info!(target: LOG, "Stopped the UniverseLAN server of {key}");
    }
}

pub fn deployed_server(executable: &Path) -> Option<PathBuf> {
    find_galaxy(executable)
        .into_iter()
        .find(Galaxy::deployed)
        .map(|galaxy| galaxy.server())
}

pub fn start_server(key: &str, executable: &Path) {
    if !cfg!(windows) {
        return;
    }
    let Some(galaxy) = find_galaxy(executable).into_iter().find(Galaxy::deployed) else {
        return;
    };
    HOOK.call_once(|| {
        add_lifecycle_hook(|event, key, _| {
            if event == Lifecycle::Closed {
                stop_server(key);
            }
        });
    });
    let mut servers = SERVERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(child) = servers.get_mut(key)
        && matches!(child.try_wait(), Ok(None))
    {
        return;
    }
    let mut command = hydra_core::process::command(galaxy.server());
    command.current_dir(galaxy.dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    match command.spawn() {
        Ok(child) => {
            log::info!(target: LOG, "Started the UniverseLAN server of {key} (pid {})", child.id());
            servers.insert(key.to_string(), child);
            drop(servers);
            std::thread::sleep(SERVER_START_DELAY);
        }
        Err(error) => log::error!(target: LOG, "Could not start the UniverseLAN server: {error}"),
    }
}
