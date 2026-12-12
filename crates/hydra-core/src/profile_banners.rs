use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::api::{ApiError, HydraApi, Options};
use crate::artwork::{self, ArtworkItem};

pub const TOP_GAMES_COUNT: usize = 6;

pub const MAX_HERO_BYTES: u64 = 20 * 1024 * 1024;

const SIZE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 3;

const HERO_FILTERS: [(&str, &str); 5] = [
    ("dimensions", "1920x620,3840x1240"),
    ("nsfw", "false"),
    ("humor", "false"),
    ("epilepsy", "false"),
    ("limit", "5"),
];

const HERO_ATTEMPTS: [&[(&str, &str)]; 3] = [
    &[
        ("types", "animated"),
        ("styles", "alternate"),
        ("mimes", "image/webp"),
    ],
    &[("types", "static"), ("styles", "alternate")],
    &[("types", "static")],
];

const THUMBNAIL_WIDTH: u32 = 480;
const THUMBNAIL_VERSION: &str = "v1";

#[derive(Clone, Debug)]
pub struct TopGame {
    pub key: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub play_time_in_seconds: f64,
    pub hero: ArtworkItem,
    pub art_url: String,
}

#[derive(Clone, Debug)]
pub struct TopGames {
    pub games: Vec<TopGame>,
    pub complete: bool,
}

fn thumbnail_path(url: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let digest = format!("{:x}", Sha256::digest(url.as_bytes()));
    std::env::temp_dir()
        .join("hydra-banner-thumbnails")
        .join(format!("{}-{THUMBNAIL_VERSION}.webp", &digest[..32]))
}

fn build_thumbnail(url: &str) -> Option<PathBuf> {
    let target = thumbnail_path(url);
    if target.exists() {
        return Some(target);
    }
    let source = download_hero(url).ok()??;
    let result = (|| {
        let (width, height) = image::ImageReader::open(&source)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;
        let output_width = THUMBNAIL_WIDTH.min(width);
        let output_height = ((f64::from(height) * f64::from(output_width) / f64::from(width))
            .round() as u32)
            .max(1);
        let crop = crate::profile_image::Crop {
            left: 0.0,
            top: 0.0,
            width: f64::from(width),
            height: f64::from(height),
            output_width,
            output_height,
            rotation: 0,
        };
        let (cropped, _) = crate::profile_image::crop(&source, &crop, None).ok()?;
        std::fs::create_dir_all(target.parent()?).ok()?;
        let partial = target.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
        let stored = std::fs::copy(&cropped, &partial)
            .and_then(|_| std::fs::rename(&partial, &target))
            .is_ok();
        let _ = std::fs::remove_file(&cropped);
        let _ = std::fs::remove_file(&partial);
        stored.then_some(target)
    })();
    let _ = std::fs::remove_file(&source);
    result
}

fn art_url(hero: &ArtworkItem) -> String {
    if !artwork::is_video(&hero.thumb) && !hero.thumb.is_empty() {
        return hero.thumb.clone();
    }
    build_thumbnail(&hero.url)
        .map(|path| format!("local:{}", path.display()))
        .unwrap_or_default()
}

fn fits_banner_size(http: &reqwest::blocking::Client, url: &str) -> Result<bool, ()> {
    let response = http
        .head(url)
        .timeout(SIZE_CHECK_TIMEOUT)
        .send()
        .map_err(|_| ())?;
    Ok(response
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|length| length > 0 && length <= MAX_HERO_BYTES))
}

fn find_hero(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    shop: &str,
    object_id: &str,
) -> Result<Option<ArtworkItem>, ()> {
    let mut failed = false;
    for attempt in HERO_ATTEMPTS {
        let parameters: Vec<(&str, &str)> =
            HERO_FILTERS.iter().chain(attempt.iter()).copied().collect();
        let Ok(page) = artwork::fetch_page_with(api, shop, object_id, "hero", 0, &parameters)
        else {
            failed = true;
            continue;
        };
        let fits: Vec<Result<bool, ()>> = std::thread::scope(|scope| {
            let checks: Vec<_> = page
                .items
                .iter()
                .map(|hero| scope.spawn(|| fits_banner_size(http, &hero.url)))
                .collect();
            checks
                .into_iter()
                .map(|check| check.join().unwrap_or(Err(())))
                .collect()
        });
        failed |= fits.iter().any(Result::is_err);
        if let Some(hero) = page
            .items
            .into_iter()
            .zip(fits)
            .find_map(|(hero, fits)| (fits == Ok(true)).then_some(hero))
        {
            return Ok(Some(hero));
        }
    }
    if failed { Err(()) } else { Ok(None) }
}

fn text(game: &Value, key: &str) -> String {
    game.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn play_time(game: &Value) -> f64 {
    game.get("playTimeInSeconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn fetch_library_page(
    api: &HydraApi,
    user_id: &str,
    skip: usize,
) -> Result<(bool, Vec<Value>), ApiError> {
    let query = [
        ("take", TOP_GAMES_COUNT.to_string()),
        ("skip", skip.to_string()),
        ("sortBy", "playtime".to_string()),
    ];
    let response = crate::profile::get_user_library(api, user_id, &query, Options::public())?;
    let list = |key: &str| {
        response
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let library = list("library");
    let is_last_page = library.len() < TOP_GAMES_COUNT;
    let lowest = if is_last_page {
        0.0
    } else {
        library.last().map_or(0.0, play_time)
    };
    let mut games = library;
    games.extend(
        list("pinnedGames")
            .into_iter()
            .filter(|game| play_time(game) >= lowest),
    );
    games.sort_by(|a, b| play_time(b).total_cmp(&play_time(a)));
    Ok((is_last_page, games))
}

pub fn load_top_games(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    user_id: &str,
) -> Result<TopGames, ApiError> {
    let mut complete = true;
    let mut found: Vec<TopGame> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut skip = 0;
    while found.len() < TOP_GAMES_COUNT {
        let (is_last_page, games) = fetch_library_page(api, user_id, skip)?;
        let fresh: Vec<Value> = games
            .into_iter()
            .filter(|game| {
                let key = format!("{}:{}", text(game, "shop"), text(game, "objectId"));
                if seen.contains(&key) {
                    false
                } else {
                    seen.push(key);
                    true
                }
            })
            .collect();
        let heroes: Vec<Result<Option<ArtworkItem>, ()>> = std::thread::scope(|scope| {
            let searches: Vec<_> = fresh
                .iter()
                .map(|game| {
                    scope.spawn(|| {
                        let shop = text(game, "shop");
                        if shop == "custom" {
                            return Ok(None);
                        }
                        find_hero(api, http, &shop, &text(game, "objectId"))
                    })
                })
                .collect();
            searches
                .into_iter()
                .map(|search| search.join().unwrap_or(Err(())))
                .collect()
        });
        for (game, hero) in fresh.iter().zip(heroes) {
            let hero = match hero {
                Ok(Some(hero)) => hero,
                Ok(None) => continue,
                Err(()) => {
                    complete = false;
                    continue;
                }
            };
            let icon = ["customIconUrl", "iconUrl"]
                .iter()
                .map(|key| text(game, key))
                .find(|url| !url.is_empty());
            found.push(TopGame {
                key: format!("{}:{}", text(game, "shop"), text(game, "objectId")),
                title: text(game, "title"),
                icon_url: icon,
                play_time_in_seconds: play_time(game),
                hero,
                art_url: String::new(),
            });
        }
        if is_last_page {
            break;
        }
        skip += TOP_GAMES_COUNT;
    }
    found.truncate(TOP_GAMES_COUNT);
    for game in found.iter_mut() {
        game.art_url = art_url(&game.hero);
        complete &= !game.art_url.is_empty();
    }
    Ok(TopGames {
        games: found,
        complete,
    })
}

fn is_steamgriddb_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host == "steamgriddb.com" || host.ends_with(".steamgriddb.com"))
}

fn download_client() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= MAX_REDIRECTS {
                    attempt.error("Invalid SteamGridDB artwork redirect")
                } else if !is_steamgriddb_host(attempt.url()) {
                    attempt.error("Untrusted SteamGridDB artwork redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .expect("HTTP client")
    })
}

pub fn download_hero(url: &str) -> Result<Option<PathBuf>, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    if !is_steamgriddb_host(&parsed) {
        return Err("Invalid SteamGridDB artwork URL".into());
    }
    let response = download_client()
        .get(parsed)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    if response
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|length| length > MAX_HERO_BYTES)
    {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_HERO_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_HERO_BYTES {
        return Ok(None);
    }
    let extension = match crate::profile::sniff_mime(&bytes) {
        Some("image/gif") => "gif",
        Some("image/jpeg") => "jpg",
        Some("image/png") => "png",
        Some("image/webp") => "webp",
        _ => return Err("Unsupported SteamGridDB artwork type".into()),
    };
    let path = std::env::temp_dir().join(format!(
        "hydra-temp-{}-steamgriddb.{extension}",
        uuid::Uuid::new_v4()
    ));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(Some(path))
}
