//! Direct3D renderers as data. A renderer is a folder with a `renderer.json`
//! (its DLLs per API, what it needs, its environment) and a `lib/wine` laid
//! out like Wine's; a preset names the renderers a game runs with. Presets
//! come from `presets.json` here, or from one in the renderers folder, and a
//! renderer no preset names gets a preset of its own, so adding, replacing
//! or removing one takes no code.
//!
//! A launch names the chosen renderers' folders in `WINEDLLPATH_PREPEND`, which
//! Hydra's Wine searches before its own (upstream's `WINEDLLPATH` comes after
//! it), so nothing is copied into the runtime or the prefix.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::runtime::Runtime;

const BUILT_IN_PRESETS: &str = include_str!("presets.json");
const PRESETS_FILE: &str = "presets.json";
const MANIFEST_FILE: &str = "renderer.json";
/// `renderer.json`, the parts a launch reads.
#[derive(Clone, Debug, Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    apis: BTreeMap<String, Vec<String>>,
    /// Other renderer folders it can't work without (a Vulkan driver).
    #[serde(default)]
    needs: Vec<String>,
    /// The Vulkan driver's manifest, relative to the folder.
    vulkan: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Changes with the renderer's files, and with it the cache folder.
    build: Option<String>,
    /// Variables for its shader caches, and their places in the cache folder.
    #[serde(default)]
    cache: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
struct Renderer {
    folder: PathBuf,
    manifest: Manifest,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub renderers: Vec<String>,
    /// The renderers for a game that uses Direct3D 12, where the others don't
    /// do (`direct3d` tells why it can't be both).
    #[serde(default)]
    pub d3d12: Vec<String>,
    /// The Direct3D versions it covers ("9, 10, 11, 12"), filled in.
    #[serde(skip)]
    pub covers: String,
    /// All of its renderers can limit the frame rate, filled in.
    #[serde(skip)]
    pub limits_frame_rate: bool,
}

/// What a game asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wanted<'a> {
    pub preset: Option<&'a str>,
    /// The game uses Direct3D 12.
    pub d3d12: bool,
    /// The most frames in a second.
    pub frame_rate: Option<u32>,
    /// The folder of the game's shader caches.
    pub caches: Option<&'a Path>,
    /// The folder of the renderers' own logs of the game.
    pub logs: Option<&'a Path>,
}

/// What a launch adds to Wine's environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The preset; "" for Wine alone.
    pub preset: String,
    pub renderers: Vec<String>,
    pub environment: Vec<(String, String)>,
    /// The renderers with their builds, for the log.
    pub versions: Vec<String>,
    /// The driver for a game's own Vulkan, when no renderer brings one.
    pub vulkan: Option<String>,
    /// A cache folder for each renderer, still to be made.
    pub caches: Vec<PathBuf>,
}

fn read(folder: &Path) -> Option<Renderer> {
    let text = std::fs::read_to_string(folder.join(MANIFEST_FILE)).ok()?;
    match serde_json::from_str::<Manifest>(&text) {
        Ok(manifest) => Some(Renderer {
            folder: folder.to_path_buf(),
            manifest,
        }),
        Err(error) => {
            log::warn!("[mac_wine] {}: {error}", folder.display());
            None
        }
    }
}

fn installed(folder: &Path) -> BTreeMap<String, Renderer> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|entry| read(&entry.path().canonicalize().ok()?))
        .map(|renderer| (renderer.manifest.name.clone(), renderer))
        .collect()
}

/// The renderers of a preset in order, then everything they need, each once.
/// None when one is missing or can't work with this Wine.
fn layers<'a>(
    names: &[String],
    installed: &'a BTreeMap<String, Renderer>,
    vulkan: bool,
) -> Option<Vec<&'a Renderer>> {
    let mut order: Vec<&String> = names.iter().collect();
    let mut found: Vec<&Renderer> = Vec::new();
    while let Some(name) = order.get(found.len()) {
        let renderer = installed.get(*name)?;
        if renderer.manifest.vulkan.is_some() && !vulkan {
            return None;
        }
        for need in &renderer.manifest.needs {
            if !order.contains(&need) {
                order.push(need);
            }
        }
        found.push(renderer);
    }
    Some(found)
}

/// "9, 10, 11" from the APIs' names (`d3d9`, `d3d11`).
fn covers(layers: &[&Renderer]) -> String {
    let mut versions: Vec<u32> = layers
        .iter()
        .flat_map(|r| r.manifest.apis.keys())
        .filter_map(|api| api.strip_prefix("d3d")?.parse().ok())
        .collect();
    versions.sort_unstable();
    versions.dedup();
    let versions: Vec<String> = versions.iter().map(u32::to_string).collect();
    versions.join(", ")
}

/// How each renderer takes the most frames in a second. One that isn't here
/// can't limit them.
fn frame_limit(renderer: &str, rate: u32) -> Option<(&'static str, String)> {
    Some(match renderer {
        "mtld3d" => ("MTLD3D_CONFIG_PRESENT_MAXFPS", rate.to_string()),
        "d9mt" => ("D9MT_FPS_CAP", rate.to_string()),
        "dxmt" => (
            "DXMT_CONFIG",
            format!("d3d11.preferredMaxFrameRate={rate};d3d12.preferredMaxFrameRate={rate};"),
        ),
        "dxvk" => ("DXVK_CONFIG", format!("dxvk.maxFrameRate = {rate}")),
        "vkd3d-proton" => ("VKD3D_FRAME_RATE", rate.to_string()),
        _ => return None,
    })
}

/// What keeps a renderer from writing its log beside the game. mtld3d always
/// writes one, and makes the folder; the others then only write to Wine's log.
fn log_place(renderer: &str, logs: &Path) -> Option<(&'static str, String)> {
    Some(match renderer {
        // a Windows path: a program of the prefix opens it
        "mtld3d" => ("MTLD3D_CONFIG_LOG_DIR", format!("Z:{}", logs.display())),
        "dxmt" => ("DXMT_LOG_PATH", "none".into()),
        // D9MT has DXVK's logger
        "dxvk" | "d9mt" => ("DXVK_LOG_PATH", "none".into()),
        _ => return None,
    })
}

fn limits_frame_rate(layers: &[&Renderer]) -> bool {
    layers
        .iter()
        .filter(|layer| !layer.manifest.apis.is_empty())
        .all(|layer| frame_limit(&layer.manifest.name, 60).is_some())
}

/// The folder of one build of a renderer in a game's cache folder. None when
/// it has no cache, or names a place outside of that folder.
fn cache_folder(manifest: &Manifest, caches: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let plain = |text: &str| {
        !text.is_empty()
            && Path::new(text)
                .components()
                .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
    };
    let build = manifest.build.as_deref()?;
    let usable = !manifest.cache.is_empty()
        && plain(build)
        && plain(&manifest.name)
        && manifest.cache.values().all(|place| plain(place));
    usable.then(|| caches.join(format!("{}-{build}", manifest.name)))
}

/// The cache folders that the installed renderers use in a game's folder.
pub fn cache_names(runtime: &Runtime) -> BTreeSet<OsString> {
    installed(&runtime.renderers)
        .values()
        .filter_map(|renderer| cache_folder(&renderer.manifest, Path::new("")))
        .map(PathBuf::into_os_string)
        .collect()
}

/// Deletes the caches of a game that no installed renderer reads: those of
/// other builds, and of renderers that are gone. Only while the game doesn't
/// run.
pub fn remove_old_caches(kept: &BTreeSet<OsString>, caches: &Path) {
    for entry in std::fs::read_dir(caches).into_iter().flatten().flatten() {
        if kept.contains(&entry.file_name()) {
            continue;
        }
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        match is_folder.then(|| std::fs::remove_dir_all(entry.path())) {
            Some(Ok(())) => log::info!("[mac_wine] deleted {}", entry.path().display()),
            Some(Err(error)) => log::warn!("[mac_wine] {}: {error}", entry.path().display()),
            None => {}
        }
    }
}

/// Mesa's own limit of 1 GB is less than the shaders of one large game, and
/// what doesn't fit is compiled again at every start.
const LARGEST_CACHE: u64 = 8 << 30;
const SMALLEST_CACHE: u64 = 256 << 20;
/// Space on the disk that a cache doesn't take.
const KEPT_FREE: u64 = 10 << 30;

/// How large a cache that holds `held` bytes now may get.
fn cache_limit(held: u64, free: u64) -> u64 {
    (held + free.saturating_sub(KEPT_FREE)).clamp(SMALLEST_CACHE, LARGEST_CACHE)
}

/// The variable for the size of Mesa's cache, when the game uses one.
pub fn mesa_cache_limit(selection: &Selection, free: u64) -> Option<(String, String)> {
    let (_, folder) = selection
        .environment
        .iter()
        .find(|(name, _)| name == "MESA_SHADER_CACHE_DIR")?;
    let limit = cache_limit(size_of(Path::new(folder)), free);
    // in megabytes: Mesa takes a number without a letter for gigabytes
    let value = format!("{}M", limit >> 20);
    Some(("MESA_SHADER_CACHE_MAX_SIZE".into(), value))
}

/// The bytes that a folder takes on the disk. Links aren't followed.
pub fn size_of(folder: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
        .map(|(path, about)| match about.is_dir() {
            true => size_of(&path),
            false => about.blocks() * 512,
        })
        .sum()
}

/// The presets that work with this runtime, the default one first.
pub fn presets(runtime: &Runtime) -> Vec<Preset> {
    let installed = installed(&runtime.renderers);
    let vulkan = runtime.has_vulkan();
    let own = std::fs::read_to_string(runtime.renderers.join(PRESETS_FILE)).ok();
    let mut presets: Vec<Preset> = own
        .as_deref()
        .and_then(|text| {
            serde_json::from_str(text)
                .map_err(|e| log::error!("[mac_wine] {PRESETS_FILE}: {e}"))
                .ok()
        })
        .unwrap_or_else(|| serde_json::from_str(BUILT_IN_PRESETS).expect("presets.json"));
    for (name, renderer) in &installed {
        let named = presets
            .iter()
            .any(|p| p.renderers.contains(name) || p.d3d12.contains(name));
        if !named && !renderer.manifest.apis.is_empty() {
            presets.push(Preset {
                id: name.clone(),
                name: name.clone(),
                renderers: vec![name.clone()],
                ..Preset::default()
            });
        }
    }
    presets
        .into_iter()
        .filter_map(|preset| {
            let mut all = layers(&preset.renderers, &installed, vulkan)?;
            if !preset.d3d12.is_empty() {
                all.extend(layers(&preset.d3d12, &installed, vulkan).unwrap_or_default());
            }
            Some(Preset {
                covers: covers(&all),
                limits_frame_rate: limits_frame_rate(&all),
                ..preset
            })
        })
        .collect()
}

/// The chosen preset, else the default one; Wine alone when no renderer is
/// installed.
pub fn select(runtime: &Runtime, wanted: &Wanted<'_>) -> Selection {
    let presets = presets(runtime);
    let preset = wanted
        .preset
        .and_then(|id| {
            let found = presets.iter().find(|p| p.id == id);
            if found.is_none() {
                log::warn!("[mac_wine] renderer preset {id} is not available, using the default");
            }
            found
        })
        .or(presets.first());
    let installed = installed(&runtime.renderers);
    let Some((preset, layers)) = preset.and_then(|preset| {
        let layers = |names| layers(names, &installed, runtime.has_vulkan());
        let for_12 = (wanted.d3d12 && !preset.d3d12.is_empty())
            .then(|| layers(&preset.d3d12))
            .flatten();
        Some((preset, for_12.or_else(|| layers(&preset.renderers))?))
    }) else {
        return Selection::default();
    };
    let mut environment = environment(&layers);
    let mut caches = Vec::new();
    // a game that draws with Vulkan finds no driver otherwise
    let driver = layers
        .iter()
        .all(|layer| layer.manifest.vulkan.is_none())
        .then(|| vulkan_driver(&installed, runtime.has_vulkan()))
        .flatten();
    environment.extend(driver.and_then(driver_file));
    for layer in layers.iter().copied().chain(driver) {
        let manifest = &layer.manifest;
        if let Some(rate) = wanted.frame_rate
            && let Some((name, value)) = frame_limit(&manifest.name, rate)
        {
            environment.push((name.into(), value));
        }
        environment.extend(
            (wanted.logs)
                .and_then(|logs| log_place(&manifest.name, logs))
                .map(|(name, value)| (name.to_string(), value)),
        );
        let folder = wanted.caches.and_then(|c| cache_folder(manifest, c));
        if let Some(folder) = folder {
            for (name, place) in &manifest.cache {
                // `.` is the folder itself
                let place: PathBuf = folder.join(place).components().collect();
                environment.push((name.clone(), place.to_string_lossy().into_owned()));
            }
            caches.push(folder);
        }
    }
    Selection {
        preset: preset.id.clone(),
        renderers: layers.iter().map(|l| l.manifest.name.clone()).collect(),
        versions: layers.iter().copied().chain(driver).map(version).collect(),
        vulkan: driver.map(version),
        environment,
        caches,
    }
}

/// The first of these drivers that is there.
const VULKAN_DRIVERS: [&str; 2] = ["kosmickrisp", "moltenvk"];

fn vulkan_driver(installed: &BTreeMap<String, Renderer>, vulkan: bool) -> Option<&Renderer> {
    VULKAN_DRIVERS
        .iter()
        .filter_map(|name| installed.get(*name))
        .find(|renderer| vulkan && renderer.manifest.vulkan.is_some())
}

fn driver_file(layer: &Renderer) -> Option<(String, String)> {
    let driver = layer.folder.join(layer.manifest.vulkan.as_ref()?);
    Some((
        "VK_DRIVER_FILES".into(),
        driver.to_string_lossy().into_owned(),
    ))
}

fn version(layer: &Renderer) -> String {
    let build = layer
        .manifest
        .build
        .as_deref()
        .unwrap_or("of an unknown build");
    format!("{} {build}", layer.manifest.name)
}

/// The contract is in the README of `tools/wine`: every `lib/wine` in order,
/// every `env`, and the Vulkan driver's manifest.
fn environment(layers: &[&Renderer]) -> Vec<(String, String)> {
    let folders: Vec<String> = layers
        .iter()
        .map(|layer| layer.folder.join("lib/wine"))
        .filter(|folder| folder.is_dir())
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    let mut environment = vec![("WINEDLLPATH_PREPEND".to_string(), folders.join(":"))];
    for layer in layers {
        environment.extend(layer.manifest.env.clone());
        environment.extend(driver_file(layer));
    }
    environment
}

#[cfg(test)]
mod tests {
    use super::super::runtime::tests::{Folder, fake, open};
    use super::*;

    fn renderer(folder: &Path, name: &str, manifest: &str, dlls: &[&str]) {
        let windows = folder.join(name).join("lib/wine/aarch64-windows");
        std::fs::create_dir_all(&windows).unwrap();
        std::fs::write(folder.join(name).join(MANIFEST_FILE), manifest).unwrap();
        for dll in dlls {
            std::fs::write(windows.join(dll), format!("{name}:{dll}")).unwrap();
        }
    }

    fn setup() -> (Folder, Runtime) {
        let folder = Folder::new();
        let root = folder.0.join("wine");
        fake(&root, "name=test");
        let runtime = open(&root);
        (folder, runtime)
    }

    fn wanted(preset: &str) -> Wanted<'_> {
        Wanted {
            preset: Some(preset),
            ..Wanted::default()
        }
    }

    /// The renderers of the built-in presets, without their files.
    fn built_in(folder: &Path, runtime: &Runtime) -> PathBuf {
        let renderers = folder.join("renderers");
        std::fs::write(runtime.root.join("lib/wine/aarch64-unix/winevulkan.so"), "").unwrap();
        for (name, more) in [
            (
                "mtld3d",
                r#""apis": {"d3d8": [], "d3d9": []}, "cache": {"M": "."}"#,
            ),
            (
                "dxmt",
                r#""apis": {"d3d10": [], "d3d11": [], "d3d12": []}, "cache": {"X": "."}"#,
            ),
            (
                "d9mt",
                r#""apis": {"d3d9": []}, "cache": {"AIR": "air.sqlite3", "PSO": "pso"}"#,
            ),
            (
                "dxvk",
                r#""apis": {"d3d8": [], "d3d9": [], "d3d10": [], "d3d11": []}, "needs": ["kosmickrisp"], "cache": {"V": "."}"#,
            ),
            (
                "vkd3d-proton",
                r#""apis": {"d3d12": []}, "needs": ["kosmickrisp", "dxvk"], "cache": {"K": "."}"#,
            ),
            (
                "kosmickrisp",
                r#""vulkan": "icd.json", "cache": {"MESA": "."}"#,
            ),
        ] {
            let manifest = format!(r#"{{"name": "{name}", "build": "b1", {more}}}"#);
            renderer(&renderers, name, &manifest, &[]);
        }
        renderers
    }

    #[test]
    fn a_direct3d_12_game_gets_its_own_renderers() {
        let (folder, runtime) = setup();
        let renderers = built_in(&folder.0, &runtime);
        let chosen = |preset: Option<&str>, d3d12| {
            let wanted = Wanted {
                preset,
                d3d12,
                ..Wanted::default()
            };
            select(&runtime, &wanted).renderers
        };
        assert_eq!(chosen(None, false), ["mtld3d", "dxmt"]);
        let for_12 = ["mtld3d", "vkd3d-proton", "dxvk", "kosmickrisp"];
        assert_eq!(chosen(None, true), for_12);
        let vulkan = ["dxvk", "vkd3d-proton", "kosmickrisp"];
        assert_eq!(chosen(Some("vulkan"), true), vulkan);
        assert_eq!(chosen(Some("metal4"), true), ["d9mt", "dxmt"]);
        assert_eq!(presets(&runtime)[0].covers, "8, 9, 10, 11, 12");
        // better DXMT's than none
        std::fs::remove_dir_all(renderers.join("vkd3d-proton")).unwrap();
        assert_eq!(chosen(None, true), ["mtld3d", "dxmt"]);
    }

    /// A Vulkan game's launcher can draw with Direct3D 11, and would hang on
    /// Wine's own (DOOM Eternal), so what was found out about a game never
    /// takes a renderer away.
    #[test]
    fn every_game_gets_renderers_for_everything() {
        let (folder, runtime) = setup();
        let renderers = built_in(&folder.0, &runtime);
        let installed = installed(&renderers);
        for preset in [None, Some("metal"), Some("vulkan")] {
            for d3d12 in [false, true] {
                let wanted = Wanted {
                    preset,
                    d3d12,
                    ..Wanted::default()
                };
                let selection = select(&runtime, &wanted);
                let covered: BTreeSet<&str> = (selection.renderers.iter())
                    .flat_map(|name| installed[name].manifest.apis.keys())
                    .map(String::as_str)
                    .collect();
                let all = ["d3d10", "d3d11", "d3d12", "d3d8", "d3d9"];
                assert!(covered.iter().eq(&all), "{preset:?} {d3d12}: {covered:?}");
                let vulkan = |(name, _): &&(String, String)| name == "VK_DRIVER_FILES";
                assert_eq!(selection.environment.iter().filter(vulkan).count(), 1);
            }
        }
    }

    #[test]
    fn every_renderer_gets_a_cache_of_its_build() {
        let (folder, runtime) = setup();
        let renderers = built_in(&folder.0, &runtime);
        let caches = folder.0.join("caches/steam_1-ab");
        let selected = |preset| {
            let wanted = Wanted {
                preset: Some(preset),
                caches: Some(&caches),
                ..Wanted::default()
            };
            select(&runtime, &wanted)
        };
        let value = |selection: &Selection, name: &str| {
            let found = selection.environment.iter().find(|(n, _)| n == name);
            PathBuf::from(&found.unwrap().1)
        };
        let vulkan = selected("vulkan");
        assert_eq!(value(&vulkan, "V"), caches.join("dxvk-b1"));
        assert_eq!(value(&vulkan, "K"), caches.join("vkd3d-proton-b1"));
        assert_eq!(value(&vulkan, "MESA"), caches.join("kosmickrisp-b1"));
        assert_eq!(vulkan.caches.len(), 3);
        let text = value(&vulkan, "V").to_string_lossy().into_owned();
        assert!(!text.ends_with("/."), "{text}");
        let metal4 = selected("metal4");
        assert_eq!(value(&metal4, "AIR"), caches.join("d9mt-b1/air.sqlite3"));
        assert_eq!(value(&metal4, "PSO"), caches.join("d9mt-b1/pso"));

        // another build: a new folder, and the old one goes, also when the
        // game no longer uses that renderer
        for cache in vulkan.caches.iter().chain(&metal4.caches) {
            std::fs::create_dir_all(cache).unwrap();
        }
        let newer = r#"{"name": "dxvk", "build": "b2", "apis": {"d3d9": []}, "needs": ["kosmickrisp"], "cache": {"V": "."}}"#;
        renderer(&renderers, "dxvk", newer, &[]);
        let vulkan = selected("vulkan");
        assert_eq!(value(&vulkan, "V"), caches.join("dxvk-b2"));
        std::fs::create_dir_all(caches.join("d9mt-b0/pso")).unwrap();
        std::fs::create_dir_all(caches.join("gone-b1")).unwrap();
        remove_old_caches(&cache_names(&runtime), &caches);
        let mut left: Vec<String> = std::fs::read_dir(&caches)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let kept = ["d9mt-b1", "dxmt-b1", "kosmickrisp-b1", "vkd3d-proton-b1"];
        assert_eq!(left, kept);
    }

    #[test]
    fn mesas_cache_is_large_but_leaves_room_on_the_disk() {
        const GB: u64 = 1 << 30;
        assert_eq!(cache_limit(0, 100 * GB), 8 * GB);
        assert_eq!(cache_limit(0, 13 * GB), 3 * GB);
        // what it holds already isn't taken away as long as there is room
        assert_eq!(cache_limit(6 * GB, 11 * GB), 7 * GB);
        assert_eq!(cache_limit(0, GB), SMALLEST_CACHE);

        let folder = Folder::new();
        std::fs::write(folder.0.join("a"), vec![1; 5000]).unwrap();
        std::fs::create_dir(folder.0.join("b")).unwrap();
        std::fs::write(folder.0.join("b/c"), vec![1; 5000]).unwrap();
        assert!(size_of(&folder.0) >= 10_000);
        let mut selection = Selection::default();
        assert_eq!(mesa_cache_limit(&selection, 100 * GB), None);
        let place = folder.0.to_string_lossy().into_owned();
        selection
            .environment
            .push(("MESA_SHADER_CACHE_DIR".into(), place));
        let (name, value) = mesa_cache_limit(&selection, 100 * GB).unwrap();
        assert_eq!(
            (name.as_str(), value.as_str()),
            ("MESA_SHADER_CACHE_MAX_SIZE", "8192M")
        );
    }

    #[test]
    fn no_renderer_logs_beside_the_game() {
        let (folder, runtime) = setup();
        built_in(&folder.0, &runtime);
        let logs = |preset| {
            let wanted = Wanted {
                preset: Some(preset),
                logs: Some(Path::new("/h/logs of a game")),
                ..Wanted::default()
            };
            let mut found = select(&runtime, &wanted).environment;
            found.retain(|(name, _)| name.contains("LOG"));
            found
        };
        let pair = |name: &str, value: &str| (name.to_string(), value.to_string());
        let dxmt = pair("DXMT_LOG_PATH", "none");
        let dxvk = pair("DXVK_LOG_PATH", "none");
        let mtld3d = pair("MTLD3D_CONFIG_LOG_DIR", "Z:/h/logs of a game");
        assert_eq!(logs("metal"), [mtld3d, dxmt.clone()]);
        assert_eq!(logs("metal4"), [dxvk.clone(), dxmt]);
        assert_eq!(logs("vulkan"), [dxvk]);
    }

    #[test]
    fn a_cache_stays_in_its_folder() {
        let folder = |build: &str, place: &str| {
            let manifest = serde_json::json!({"name": "a", "build": build, "cache": {"C": place}});
            cache_folder(&serde_json::from_value(manifest).unwrap(), Path::new("/c"))
        };
        assert_eq!(folder("1", "pso/x"), Some("/c/a-1".into()));
        for (build, place) in [("1", "../x"), ("1", "/x"), ("../1", "."), ("1", "")] {
            assert_eq!(folder(build, place), None, "{build} {place}");
        }
    }

    #[test]
    fn limits_the_frame_rate_of_every_renderer() {
        let (folder, runtime) = setup();
        let renderers = built_in(&folder.0, &runtime);
        let limits = |preset, d3d12| {
            let with = Wanted {
                preset: Some(preset),
                d3d12,
                frame_rate: Some(60),
                ..Wanted::default()
            };
            let without = Wanted {
                frame_rate: None,
                ..with
            };
            let before = select(&runtime, &without).environment;
            let mut added = select(&runtime, &with).environment;
            added.retain(|entry| !before.contains(entry));
            added
        };
        let pair = |name: &str, value: &str| (name.to_string(), value.to_string());
        let dxmt = "d3d11.preferredMaxFrameRate=60;d3d12.preferredMaxFrameRate=60;";
        let mtld3d = pair("MTLD3D_CONFIG_PRESENT_MAXFPS", "60");
        let vkd3d = pair("VKD3D_FRAME_RATE", "60");
        let dxvk = pair("DXVK_CONFIG", "dxvk.maxFrameRate = 60");
        assert_eq!(
            limits("metal", false),
            [mtld3d.clone(), pair("DXMT_CONFIG", dxmt)]
        );
        assert_eq!(limits("metal", true), [mtld3d, vkd3d, dxvk]);
        let d9mt = pair("D9MT_FPS_CAP", "60");
        assert_eq!(limits("metal4", false), [d9mt, pair("DXMT_CONFIG", dxmt)]);
        assert!(presets(&runtime).iter().all(|p| p.limits_frame_rate));
        let new = r#"{"name": "new", "apis": {"d3d11": []}}"#;
        renderer(&renderers, "new", new, &[]);
        let presets = presets(&runtime);
        assert!(!presets.last().unwrap().limits_frame_rate);
    }

    #[test]
    fn the_built_in_presets_are_valid() {
        let presets: Vec<Preset> = serde_json::from_str(BUILT_IN_PRESETS).unwrap();
        assert_eq!(presets[0].id, "metal");
    }

    #[test]
    fn runs_wine_alone_without_renderers() {
        let (_folder, runtime) = setup();
        assert!(presets(&runtime).is_empty());
        assert_eq!(select(&runtime, &wanted("metal")), Selection::default());
    }

    #[test]
    fn a_renderer_no_preset_names_gets_its_own() {
        let (folder, runtime) = setup();
        let renderers = folder.0.join("renderers");
        let manifest =
            r#"{"name": "other", "apis": {"d3d11": ["d3d11.dll"], "d3d9": []}, "env": {"A": "b"}}"#;
        renderer(&renderers, "other", manifest, &["d3d11.dll"]);
        let presets = presets(&runtime);
        assert_eq!(presets.len(), 1);
        assert_eq!(
            (presets[0].id.as_str(), presets[0].covers.as_str()),
            ("other", "9, 11")
        );
        let folder = renderers.canonicalize().unwrap().join("other/lib/wine");
        let selection = select(&runtime, &wanted("a preset that is gone"));
        assert_eq!(selection.preset, "other");
        assert_eq!(
            selection.environment,
            [
                (
                    "WINEDLLPATH_PREPEND".to_string(),
                    folder.to_string_lossy().into_owned()
                ),
                ("A".to_string(), "b".to_string()),
            ]
        );
    }

    #[test]
    fn the_chosen_renderers_come_before_what_they_need() {
        let (folder, runtime) = setup();
        let renderers = folder.0.join("renderers");
        std::fs::write(runtime.root.join("lib/wine/aarch64-unix/winevulkan.so"), "").unwrap();
        for (name, manifest) in [
            (
                "b",
                r#"{"name": "b", "needs": ["driver", "a"], "apis": {"d3d12": []}}"#,
            ),
            (
                "a",
                r#"{"name": "a", "needs": ["driver"], "apis": {"d3d11": []}}"#,
            ),
            ("driver", r#"{"name": "driver", "vulkan": "icd.json"}"#),
        ] {
            renderer(&renderers, name, manifest, &["x.dll"]);
        }
        let presets = r#"[{"id": "v", "name": "V", "renderers": ["b"]}]"#;
        std::fs::write(renderers.join(PRESETS_FILE), presets).unwrap();
        let environment: BTreeMap<_, _> = select(&runtime, &wanted("v"))
            .environment
            .into_iter()
            .collect();
        assert!(environment["VK_DRIVER_FILES"].ends_with("/renderers/driver/icd.json"));
        let folders: Vec<&str> = environment["WINEDLLPATH_PREPEND"].split(':').collect();
        for (folder, name) in folders.iter().zip(["b", "driver", "a"]) {
            assert!(folder.ends_with(&format!("/renderers/{name}/lib/wine")));
        }
        assert_eq!(folders.len(), 3);
    }

    #[test]
    fn offers_only_presets_that_can_work() {
        let (folder, runtime) = setup();
        let renderers = folder.0.join("renderers");
        renderer(
            &renderers,
            "dxvk",
            r#"{"name": "dxvk", "needs": ["driver"], "apis": {"d3d11": []}}"#,
            &[],
        );
        assert!(presets(&runtime).is_empty(), "the driver is missing");
        renderer(
            &renderers,
            "driver",
            r#"{"name": "driver", "vulkan": "icd.json"}"#,
            &[],
        );
        std::fs::write(
            renderers.join(PRESETS_FILE),
            r#"[{"id": "v", "name": "V", "renderers": ["dxvk"]}]"#,
        )
        .unwrap();
        assert!(presets(&runtime).is_empty(), "Wine has no Vulkan");
        std::fs::write(runtime.root.join("lib/wine/aarch64-unix/winevulkan.so"), "").unwrap();
        let presets = presets(&runtime);
        assert_eq!(presets.len(), 1);
        assert_eq!(presets[0].id, "v");
    }

    /// The same environment as `tools/wine/with-renderer.sh`, the contract's
    /// reference, on the real renderers:
    /// `HYDRA_MAC_WINE=<runtime> HYDRA_WITH_RENDERER=<with-renderer.sh>`.
    #[test]
    #[ignore = "needs a Wine runtime and tools/wine"]
    fn agrees_with_the_reference_script() {
        let script = std::env::var_os("HYDRA_WITH_RENDERER").expect("HYDRA_WITH_RENDERER");
        let runtime = Runtime::current().expect("a runtime");
        let presets = presets(&runtime);
        assert!(!presets.is_empty());
        for preset in presets {
            let output = std::process::Command::new("/bin/bash")
                .arg(&script)
                .args([&preset.renderers.join(","), "/usr/bin/env"])
                .output()
                .unwrap();
            assert!(output.status.success());
            let output = String::from_utf8(output.stdout).unwrap();
            let reference: BTreeMap<&str, String> = output
                .lines()
                .filter_map(|line| line.split_once('='))
                .filter(|(name, _)| !std::env::vars().any(|(n, _)| n == *name))
                .filter(|(name, _)| *name != "_" && *name != "SHLVL")
                .map(|(name, value)| {
                    let real = |path: &str| match Path::new(path).canonicalize() {
                        Ok(path) => path.to_string_lossy().into_owned(),
                        Err(_) => path.to_string(),
                    };
                    let value: Vec<String> = value.split(':').map(real).collect();
                    (name, value.join(":"))
                })
                .collect();
            let ours = select(&runtime, &wanted(&preset.id)).environment;
            for (name, value) in &ours {
                assert_eq!(reference.get(name.as_str()), Some(value), "{}", preset.id);
            }
            let names: Vec<&String> = ours.iter().map(|(name, _)| name).collect();
            println!(
                "{}: {names:?}, reference sets {:?}",
                preset.id,
                reference.keys()
            );
        }
    }
}
