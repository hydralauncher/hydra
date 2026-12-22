use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use reqwest::StatusCode;
use reqwest::blocking::Client;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::manifest::{FileInfo, UpdateInfo};
use crate::{Release, download, releases, stage};

const REPOSITORY: &str = "hydralauncher/hydra";
const PULLS_URL: &str = "https://api.github.com/repos/hydralauncher/hydra/pulls?state=open&sort=updated&direction=desc&per_page=100";
const BUILDS_URL: &str = "https://builds.hydralauncher.gg";
const PARALLEL_READS: usize = 16;
const SHORT_COMMIT_LENGTH: usize = 9;
const WINDOWS_PROGRAM: &str = "Hydra Neo.exe";
const READY_FILE: &str = ".ready";

#[derive(Deserialize)]
struct Pull {
    number: u32,
    title: String,
    user: Option<Author>,
    head: Head,
}

#[derive(Deserialize)]
struct Author {
    login: String,
    avatar_url: String,
}

#[derive(Deserialize)]
struct Head {
    repo: Option<Repository>,
}

#[derive(Deserialize)]
struct Repository {
    full_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    commit: String,
    created_at: String,
    files: Vec<Package>,
}

#[derive(Clone, Debug, Deserialize)]
struct Package {
    platform: String,
    arch: String,
    kind: String,
    url: String,
    sha512: String,
    size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Main,
    Pull(u32),
}

impl Source {
    pub fn id(self) -> String {
        match self {
            Source::Main => "main".into(),
            Source::Pull(number) => number.to_string(),
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "main" => Some(Source::Main),
            number => number.parse().ok().map(Source::Pull),
        }
    }

    fn index(self) -> String {
        match self {
            Source::Main => "neo-main.json".into(),
            Source::Pull(number) => format!("neo-pr-{number}.json"),
        }
    }
}

#[derive(Default)]
pub struct Builds {
    pub main: Option<PrBuild>,
    pub pulls: Vec<PrBuild>,
    pub failed: bool,
}

#[derive(Clone, Debug)]
pub struct PrBuild {
    pub source: Source,
    pub title: String,
    pub author: String,
    pub avatar_url: String,
    pub commit: String,
    pub created_at: String,
    package: Package,
}

impl PrBuild {
    pub fn size(&self) -> u64 {
        self.package.size
    }

    pub fn short_commit(&self) -> &str {
        &self.commit[..self.commit.len().min(SHORT_COMMIT_LENGTH)]
    }

    fn folder(&self) -> String {
        format!("{}-{}", self.source.id(), self.short_commit())
    }

    pub fn is_ready(&self, dir: &Path) -> bool {
        program(&dir.join(self.folder())).is_some()
    }

    pub fn is_running(&self, dir: &Path) -> bool {
        crate::running_program().is_some_and(|exe| exe.starts_with(dir.join(self.folder())))
    }
}

fn builds_url() -> String {
    crate::configured("HYDRA_PR_BUILDS_URL", BUILDS_URL)
        .unwrap_or_else(|| BUILDS_URL.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn read<T: DeserializeOwned>(client: &Client, url: &str) -> Result<Option<T>, String> {
    let response = client
        .get(url)
        .header("Cache-Control", "no-cache")
        .send()
        .map_err(|e| format!("{url}: {e}"))?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("{url}: HTTP {}", response.status().as_u16()));
    }
    let text = response.text().map_err(|e| format!("{url}: {e}"))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{url}: {e}"))
}

fn build(
    client: &Client,
    base: &str,
    source: Source,
    title: &str,
    author: Option<&Author>,
) -> Result<Option<PrBuild>, String> {
    let Some(index) = read::<Index>(client, &format!("{base}/{}", source.index()))? else {
        return Ok(None);
    };
    if index.commit.is_empty() || !index.commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid {}", source.index()));
    }
    let kind = if cfg!(windows) { "zip" } else { "appimage" };
    let package = index.files.into_iter().find(|f| {
        f.platform == releases::platform()
            && f.arch == releases::arch()
            && f.kind == kind
            && f.url.starts_with(&format!("{base}/"))
    });
    Ok(package.map(|package| PrBuild {
        source,
        title: title.to_string(),
        author: author.map(|user| user.login.clone()).unwrap_or_default(),
        avatar_url: author
            .map(|user| user.avatar_url.clone())
            .unwrap_or_default(),
        commit: index.commit,
        created_at: index.created_at,
        package,
    }))
}

fn open_pulls(client: &Client) -> Result<Vec<Pull>, String> {
    let pulls: Vec<Pull> = read(client, PULLS_URL)?.unwrap_or_default();
    Ok(pulls
        .into_iter()
        .filter(|pull| {
            pull.head
                .repo
                .as_ref()
                .is_some_and(|repo| repo.full_name == REPOSITORY)
        })
        .collect())
}

pub fn list(client: &Client) -> Builds {
    let base = builds_url();
    let mut builds = Builds::default();
    match build(client, &base, Source::Main, "main", None) {
        Ok(main) => builds.main = main,
        Err(error) => {
            log::warn!("PR builds: {error}");
            builds.failed = true;
        }
    }
    let pulls = open_pulls(client).unwrap_or_else(|error| {
        log::warn!("PR builds: {error}");
        builds.failed = true;
        Vec::new()
    });
    for group in pulls.chunks(PARALLEL_READS) {
        let results: Vec<_> = std::thread::scope(|scope| {
            let reads: Vec<_> = group
                .iter()
                .map(|pull| {
                    let source = Source::Pull(pull.number);
                    let base = &base;
                    scope
                        .spawn(move || build(client, base, source, &pull.title, pull.user.as_ref()))
                })
                .collect();
            reads.into_iter().filter_map(|r| r.join().ok()).collect()
        });
        for result in results {
            match result {
                Ok(found) => builds.pulls.extend(found),
                Err(error) => {
                    log::warn!("PR builds: {error}");
                    builds.failed = true;
                }
            }
        }
    }
    builds.pulls.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    builds
}

pub fn pull_url(number: u32) -> String {
    format!("https://github.com/{REPOSITORY}/pull/{number}")
}

pub fn running_commit(dir: &Path) -> Option<String> {
    let exe = crate::running_program()?;
    let folder = exe.strip_prefix(dir).ok()?.components().next()?;
    let name = folder.as_os_str().to_str()?;
    name.rsplit_once('-').map(|(_, commit)| commit.to_string())
}

fn program(folder: &Path) -> Option<PathBuf> {
    if !folder.join(READY_FILE).is_file() {
        return None;
    }
    if cfg!(windows) {
        stage::app_root(&folder.join("app"), WINDOWS_PROGRAM).map(|root| root.join(WINDOWS_PROGRAM))
    } else {
        Some(folder.join("Hydra.AppImage")).filter(|path| path.is_file())
    }
}

fn remove_others(dir: &Path, keep: &str) {
    let running = crate::running_program();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let used = running.as_ref().is_some_and(|exe| exe.starts_with(&path));
        if path.is_dir()
            && entry.file_name() != keep
            && !used
            && let Err(error) = std::fs::remove_dir_all(&path)
        {
            log::warn!("PR builds: {}: {error}", path.display());
        }
    }
}

pub fn prepare(
    client: &Client,
    build: &PrBuild,
    dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let folder = dir.join(build.folder());
    if let Some(program) = program(&folder) {
        return Ok(program);
    }
    let file = FileInfo {
        url: build.package.url.clone(),
        sha512: build.package.sha512.clone(),
        size: Some(build.package.size),
    };
    let release = Release {
        info: UpdateInfo {
            version: build.folder(),
            files: vec![file.clone()],
            ..Default::default()
        },
        url: file.url.clone(),
        file,
        file_name: if cfg!(windows) {
            "build.zip".into()
        } else {
            "build.AppImage".into()
        },
    };
    let downloaded = download::download(client, &release, dir, progress, cancel)?;
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(failed)?;
    }
    std::fs::create_dir_all(&folder).map_err(failed)?;
    if cfg!(windows) {
        stage::unzip(&downloaded, &folder.join("app"))?;
    } else {
        let image = folder.join("Hydra.AppImage");
        std::fs::rename(&downloaded, &image).map_err(failed)?;
        stage::make_executable(&image)?;
    }
    std::fs::write(folder.join(READY_FILE), b"").map_err(failed)?;
    let found = program(&folder).ok_or_else(|| format!("the build has no {WINDOWS_PROGRAM}"))?;
    remove_others(dir, &build.folder());
    Ok(found)
}
