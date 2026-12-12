use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::gamification;

pub const ERROR_UNAVAILABLE: &str = "gamification/frame-unavailable";
pub const ERROR_INSUFFICIENT_COINS: &str = "gamification/insufficient-coins";
pub const ERROR_NOT_FOUND: &str = "gamification/frame-not-found";
pub const ERROR_NOT_OWNED: &str = "gamification/frame-not-owned";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetType {
    #[default]
    #[serde(rename = "IMAGE")]
    Image,
    #[serde(rename = "VIDEO")]
    Video,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FrameAsset {
    pub asset_url: String,
    pub asset_type: AssetType,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EquippedFrame {
    pub key: String,
    pub asset_url: String,
    pub asset_type: AssetType,
}

impl EquippedFrame {
    pub fn asset(&self) -> FrameAsset {
        FrameAsset {
            asset_url: self.asset_url.clone(),
            asset_type: self.asset_type,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnedFrame {
    pub key: String,
    pub name: String,
    pub asset_url: String,
    pub asset_type: AssetType,
    pub collection_slug: String,
    pub acquired_at: String,
}

impl OwnedFrame {
    pub fn asset(&self) -> FrameAsset {
        FrameAsset {
            asset_url: self.asset_url.clone(),
            asset_type: self.asset_type,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnedFrames {
    pub equipped_frame_key: Option<String>,
    pub frames: Vec<OwnedFrame>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopFrame {
    pub key: String,
    pub name: String,
    pub asset_url: String,
    pub asset_type: AssetType,
    pub price: i64,
    pub released_at: String,
    pub is_owned: bool,
    pub is_equipped: bool,
}

impl ShopFrame {
    pub fn asset(&self) -> FrameAsset {
        FrameAsset {
            asset_url: self.asset_url.clone(),
            asset_type: self.asset_type,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Author {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopCollection {
    pub slug: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub icon_name: Option<String>,
    pub author: Author,
    pub released_at: Option<String>,
    pub updated_at: Option<String>,
    pub frames: Vec<ShopFrame>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopFrames {
    pub collections: Vec<ShopCollection>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Purchase {
    pub was_purchased: bool,
    pub key: String,
    pub coins: i64,
}

#[derive(Clone, Debug)]
pub enum FrameError {
    Unavailable,
    InsufficientCoins {
        balance: Option<i64>,
        price: Option<i64>,
    },
    NotFound,
    NotOwned,
    Api(ApiError),
}

impl FrameError {
    pub fn from_api(error: ApiError) -> Self {
        let code = match &error {
            ApiError::Status { body, .. } => crate::api::response_code(body.as_ref()),
            _ => None,
        };
        match code.as_deref() {
            Some(ERROR_UNAVAILABLE) => FrameError::Unavailable,
            Some(ERROR_NOT_FOUND) => FrameError::NotFound,
            Some(ERROR_NOT_OWNED) => FrameError::NotOwned,
            Some(ERROR_INSUFFICIENT_COINS) => {
                let field = |name: &str| match &error {
                    ApiError::Status {
                        body: Some(body), ..
                    } => body.get(name).and_then(Value::as_i64),
                    _ => None,
                };
                FrameError::InsufficientCoins {
                    balance: field("balance"),
                    price: field("price"),
                }
            }
            _ => FrameError::Api(error),
        }
    }
}

impl From<ApiError> for FrameError {
    fn from(error: ApiError) -> Self {
        FrameError::from_api(error)
    }
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::Unavailable => f.write_str(ERROR_UNAVAILABLE),
            FrameError::InsufficientCoins { .. } => f.write_str(ERROR_INSUFFICIENT_COINS),
            FrameError::NotFound => f.write_str(ERROR_NOT_FOUND),
            FrameError::NotOwned => f.write_str(ERROR_NOT_OWNED),
            FrameError::Api(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FrameError {}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, FrameError> {
    serde_json::from_value(value).map_err(|e| FrameError::Api(ApiError::Network(e.to_string())))
}

fn locale_query(locale: &str) -> Vec<(&'static str, String)> {
    if locale.is_empty() {
        Vec::new()
    } else {
        vec![("locale", locale.to_string())]
    }
}

fn request(
    api: &HydraApi,
    method: &'static str,
    path: &str,
    query: &[(&'static str, String)],
    body: &Value,
) -> Result<Value, ApiError> {
    if gamification::mocked() {
        if let Some(ms) = std::env::var("HYDRA_GAMIFICATION_MOCK_LATENCY_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
        {
            std::thread::sleep(Duration::from_millis(ms));
        }
        let full = crate::api::path_with_query(path, query)?;
        let now = chrono::Utc::now().timestamp_millis();
        return gamification::mock_request(method, &full, body, now).unwrap_or(Err(
            ApiError::Status {
                status: STATUS_NOT_FOUND,
                body: None,
            },
        ));
    }
    let options = Options::default();
    match method {
        "post" => api.post(path, body, options),
        "put" => api.put(path, body, options),
        _ => api.get(path, query, options),
    }
}

pub fn fetch_shop(api: &HydraApi, locale: &str) -> Result<ShopFrames, FrameError> {
    if gamification::mocked() && mock_fetch_fails() {
        return Err(FrameError::Api(ApiError::Status {
            status: 500,
            body: None,
        }));
    }
    let answer = request(
        api,
        "get",
        "/shop/frames",
        &locale_query(locale),
        &Value::Null,
    )?;
    decode(answer)
}

fn mock_fetch_fails() -> bool {
    static FETCHES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let failing = std::env::var("HYDRA_GAMIFICATION_MOCK_SHOP_FAILS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    FETCHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < failing
}

pub fn purchase(api: &HydraApi, key: &str) -> Result<Purchase, FrameError> {
    let path = format!(
        "/shop/frames/{}/purchase",
        crate::screenshots::feed::encode_component(key)
    );
    decode(request(api, "post", &path, &[], &Value::Null)?)
}

pub fn fetch_owned(api: &HydraApi, locale: &str) -> Result<OwnedFrames, FrameError> {
    let answer = request(
        api,
        "get",
        "/profile/frames",
        &locale_query(locale),
        &Value::Null,
    )?;
    decode(answer)
}

pub fn equip(api: &HydraApi, key: Option<&str>) -> Result<Option<String>, FrameError> {
    let body = json!({ "frameKey": key });
    let answer = request(api, "put", "/profile/frame", &[], &body)?;
    Ok(answer
        .get("equippedFrameKey")
        .and_then(Value::as_str)
        .map(str::to_string))
}

pub fn equipped(profile: &Value) -> Option<EquippedFrame> {
    let frame = profile.get("equippedFrame").filter(|f| f.is_object())?;
    serde_json::from_value::<EquippedFrame>(frame.clone())
        .ok()
        .filter(|f| !f.asset_url.is_empty())
}

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const STATUS_NOT_FOUND: u16 = 404;
const STATUS_CONFLICT: u16 = 409;
const STATUS_SERVER_ERROR: u16 = 500;
const OWNED_SPACING_DAYS: i64 = 3;
const RELEASE_SPACING_DAYS: i64 = 17;
const RELEASE_OFFSET_DAYS: i64 = 2;
const DEFAULT_COINS: i64 = 85;

struct MockCollection {
    slug: &'static str,
    icon: Option<&'static str>,
    en: &'static str,
    pt: &'static str,
    hired: bool,
    video: bool,
    frames: &'static [(&'static str, i64, &'static str, &'static str)],
}

const CATALOGUE: &[MockCollection] = &[
    MockCollection {
        slug: "metallic",
        icon: Some("diamond"),
        en: "Metallic",
        pt: "Metálico",
        hired: false,
        video: false,
        frames: &[
            ("metal-gold", 1000, "Gold", "Ouro"),
            ("metal-platinum", 1000, "Platinum", "Platina"),
            ("metal-silver", 1000, "Silver", "Prata"),
            ("metal-bronze", 1000, "Bronze", "Bronze"),
            ("metal-carbon", 1000, "Carbon", "Carbono"),
        ],
    },
    MockCollection {
        slug: "orbit",
        icon: Some("globe"),
        en: "Orbit",
        pt: "Órbita",
        hired: false,
        video: true,
        frames: &[
            ("orbit-duo", 2000, "Comet pair", "Par de cometas"),
            ("orbit-helix", 2000, "Helix", "Hélice"),
            ("orbit-collide", 1000, "Collision", "Colisão"),
            ("orbit-trio", 1000, "Trio", "Trio"),
            ("orbit-pixie", 2000, "Pixie", "Fada"),
            ("orbit-ringed", 2000, "Ringed", "Anéis"),
        ],
    },
    MockCollection {
        slug: "neon",
        icon: Some("sparkle-fill"),
        en: "Neon",
        pt: "Neon",
        hired: false,
        video: true,
        frames: &[
            ("pulse-purple", 1000, "Pulse", "Pulso"),
            ("pulse-rgb", 2000, "RGB", "RGB"),
            ("neon-sign", 1000, "Sign", "Letreiro"),
            ("neon-hazard", 2000, "Neon district", "Distrito neon"),
            ("neon-runner", 2000, "Grid runner", "Corrida na grade"),
            ("neon-wave", 2000, "Waveform", "Forma de onda"),
        ],
    },
    MockCollection {
        slug: "lightning",
        icon: Some("zap"),
        en: "Lightning",
        pt: "Relâmpago",
        hired: false,
        video: true,
        frames: &[
            ("bolt-yellow", 2000, "Crawl", "Faísca"),
            ("bolt-strike", 2000, "Thunderstrike", "Trovão"),
            ("bolt-tesla", 2000, "Tesla", "Tesla"),
            ("bolt-storm", 2000, "Storm", "Tempestade"),
            ("bolt-plasma", 1000, "Plasma", "Plasma"),
            ("bolt-static", 1000, "Static", "Estática"),
        ],
    },
    MockCollection {
        slug: "retro",
        icon: Some("cpu"),
        en: "Retro",
        pt: "Retrô",
        hired: false,
        video: false,
        frames: &[
            ("pixel-arcade", 2000, "Arcade", "Fliperama"),
            ("pixel-snake", 2000, "Snake", "Cobrinha"),
            ("glitch", 1000, "Glitch", "Glitch"),
            ("retro-crt", 1000, "Terminal", "Terminal"),
            ("retro-vhs", 2000, "VHS", "VHS"),
        ],
    },
    MockCollection {
        slug: "operating-systems",
        icon: Some("device-desktop"),
        en: "Operating Systems",
        pt: "Sistemas Operacionais",
        hired: false,
        video: false,
        frames: &[
            ("os-classic", 1000, "Classic", "Clássico"),
            ("os-candy", 1000, "Candy", "Bala"),
            ("os-glass", 1000, "Glass", "Vidro"),
            ("os-online", 1000, "Online", "Online"),
            ("os-traffic", 1000, "Traffic lights", "Semáforo"),
        ],
    },
    MockCollection {
        slug: "nature",
        icon: Some("sun"),
        en: "Nature",
        pt: "Natureza",
        hired: false,
        video: true,
        frames: &[
            ("sakura-pink", 2000, "Sakura", "Sakura"),
            ("season-fireflies", 2000, "Fireflies", "Vaga-lumes"),
            ("rays-sun", 2000, "Morning rays", "Raios da manhã"),
            ("rays-sky", 2000, "Sky rays", "Raios do céu"),
            ("aurora-north", 2000, "Aurora", "Aurora"),
        ],
    },
    MockCollection {
        slug: "tactical",
        icon: Some("shield"),
        en: "Tactical",
        pt: "Tático",
        hired: false,
        video: false,
        frames: &[
            ("tactical-desert", 2000, "Tactical", "Tático"),
            ("tac-radar", 2000, "Radar", "Radar"),
            ("tac-nvg", 1000, "Night vision", "Visão noturna"),
            ("tac-lock", 2000, "Target lock", "Mira travada"),
            ("banknote-green", 2000, "Banknote", "Cédula"),
        ],
    },
    MockCollection {
        slug: "hollow-knight",
        icon: None,
        en: "Hollow Knight",
        pt: "Hollow Knight",
        hired: true,
        video: true,
        frames: &[
            ("hk-knight", 3000, "Knight", "Cavaleiro"),
            ("hk-hornet", 3000, "Hornet", "Hornet"),
            ("hk-ghost", 3000, "Ghost", "Fantasma"),
            ("hk-grubs", 3000, "Grubs", "Larvas"),
            (
                "hk-hornet-knight",
                3000,
                "Hornet & Knight",
                "Hornet e Cavaleiro",
            ),
        ],
    },
    MockCollection {
        slug: "mewgenics",
        icon: None,
        en: "Mewgenics",
        pt: "Mewgenics",
        hired: true,
        video: false,
        frames: &[
            ("mew-big-mouth", 3000, "Big Mouth", "Bocão"),
            (
                "mew-pyrophina-zaratana",
                3000,
                "Pyrophina & Zaratana",
                "Pyrophina e Zaratana",
            ),
            ("mew-steven", 3000, "Steven", "Steven"),
            ("mew-tumors", 3000, "Tumors", "Tumores"),
            ("mew-yin-yang", 3000, "Yin-Yang Cats", "Gatos Yin-Yang"),
        ],
    },
    MockCollection {
        slug: "fnaf",
        icon: None,
        en: "Five Nights at Freddy's",
        pt: "Five Nights at Freddy's",
        hired: true,
        video: true,
        frames: &[
            ("fnaf-wires", 3000, "Wires", "Fios"),
            ("fnaf-paper-pals", 3000, "Paper Pals", "Paper Pals"),
            ("fnaf-puppet", 3000, "Puppet", "Marionete"),
            ("fnaf-band", 3000, "The Band", "A Banda"),
            ("fnaf-ball-pit", 3000, "Ball Pit", "Piscina de Bolinhas"),
        ],
    },
    MockCollection {
        slug: "red-dead-redemption-2",
        icon: None,
        en: "Red Dead Redemption 2",
        pt: "Red Dead Redemption 2",
        hired: true,
        video: false,
        frames: &[
            ("rdr2-stag", 3000, "Stag", "Cervo"),
            ("rdr2-good-honor", 3000, "Good Honor", "Honra Alta"),
            ("rdr2-bad-honor", 3000, "Bad Honor", "Honra Baixa"),
            ("rdr2-revolver", 3000, "Revolver", "Revólver"),
            ("rdr2-gunshot", 3000, "Gunshot", "Tiro"),
        ],
    },
];

struct MockState {
    owned: Vec<(String, i64)>,
    equipped: Option<String>,
    spent: i64,
}

static STATE: Mutex<Option<MockState>> = Mutex::new(None);

fn assets_base() -> Option<String> {
    std::env::var("HYDRA_GAMIFICATION_MOCK_FRAMES")
        .ok()
        .map(|v| v.trim().trim_end_matches(['/', '\\']).to_string())
        .filter(|v| !v.is_empty())
}

fn asset_of(collection: &MockCollection, key: &str) -> (String, AssetType) {
    let base = assets_base();
    let on_disk = |extension: &str| {
        base.as_ref().is_some_and(|base| {
            std::path::Path::new(&format!("{base}/{key}.{extension}")).is_file()
        })
    };
    let video = if on_disk("webm") {
        true
    } else if on_disk("webp") {
        false
    } else {
        collection.video
    };
    let (extension, kind) = if video {
        ("webm", AssetType::Video)
    } else {
        ("webp", AssetType::Image)
    };
    let url = base.map_or_else(String::new, |base| format!("{base}/{key}.{extension}"));
    (url, kind)
}

fn find(key: &str) -> Option<(&'static MockCollection, usize)> {
    CATALOGUE.iter().find_map(|collection| {
        collection
            .frames
            .iter()
            .position(|f| f.0 == key)
            .map(|index| (collection, index))
    })
}

fn listed_in(variable: &str, slug: &str) -> bool {
    std::env::var(variable).is_ok_and(|slugs| slugs.split(',').any(|listed| listed.trim() == slug))
}

fn in_shop(slug: &str) -> bool {
    !listed_in("HYDRA_GAMIFICATION_MOCK_OFF_SHOP", slug)
}

fn in_inventory(slug: &str) -> bool {
    !listed_in("HYDRA_GAMIFICATION_MOCK_OFF_INVENTORY", slug)
}

fn equipped_in_inventory(key: &str) -> bool {
    find(key).is_some_and(|(collection, _)| in_inventory(collection.slug))
}

fn start_coins() -> i64 {
    std::env::var("HYDRA_GAMIFICATION_MOCK_COINS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(DEFAULT_COINS)
}

pub fn mock_spent() -> i64 {
    STATE
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| s.spent))
        .unwrap_or(0)
}

fn with_state<T>(now_ms: i64, work: impl FnOnce(&mut MockState) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(|| {
        let requested = std::env::var("HYDRA_GAMIFICATION_MOCK_EQUIPPED").ok();
        let equipped = match requested.as_deref() {
            Some("none") => None,
            Some(key) if find(key).is_some() => Some(key.to_string()),
            _ => Some("orbit-duo".to_string()),
        };
        let all = std::env::var_os("HYDRA_GAMIFICATION_MOCK_OWNED_ALL").is_some_and(|v| v == "1");
        let keys: Vec<&str> = if all {
            CATALOGUE
                .iter()
                .flat_map(|collection| collection.frames.iter().map(|frame| frame.0))
                .collect()
        } else {
            vec![
                "metal-gold",
                "orbit-duo",
                "pulse-purple",
                "neon-sign",
                "bolt-yellow",
                "sakura-pink",
            ]
        };
        let mut owned: Vec<(String, i64)> = keys
            .iter()
            .enumerate()
            .map(|(i, key)| {
                (
                    key.to_string(),
                    now_ms - (i as i64 + 1) * OWNED_SPACING_DAYS * DAY_MS,
                )
            })
            .collect();
        if let Some(key) = &equipped
            && !owned.iter().any(|(k, _)| k == key)
        {
            owned.push((key.clone(), now_ms - DAY_MS));
        }
        MockState {
            owned,
            equipped,
            spent: 0,
        }
    });
    work(state)
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn error(status: u16, code: &str, extra: Value) -> Result<Value, ApiError> {
    let mut body = json!({ "message": code });
    if let (Some(map), Some(more)) = (body.as_object_mut(), extra.as_object()) {
        map.extend(more.clone());
    }
    Err(ApiError::Status {
        status,
        body: Some(body),
    })
}

fn query_locale(query: &str) -> &str {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("locale="))
        .unwrap_or("en")
}

fn shop_forgets_owned() -> bool {
    std::env::var_os("HYDRA_GAMIFICATION_MOCK_SHOP_FORGETS_OWNED").is_some_and(|v| v == "1")
}

fn mock_shop(locale: &str, now_ms: i64) -> Value {
    let pt = locale.to_ascii_lowercase().starts_with("pt");
    with_state(now_ms, |state| {
        let collections: Vec<ShopCollection> = CATALOGUE
            .iter()
            .enumerate()
            .filter(|(_, collection)| in_shop(collection.slug))
            .map(|(index, collection)| {
                let released =
                    iso(now_ms
                        - (index as i64 * RELEASE_SPACING_DAYS + RELEASE_OFFSET_DAYS) * DAY_MS);
                ShopCollection {
                    slug: collection.slug.into(),
                    title: if pt { collection.pt } else { collection.en }.into(),
                    icon_url: None,
                    icon_name: collection.icon.map(str::to_string),
                    author: if collection.hired {
                        Author {
                            name: "artist".into(),
                            url: None,
                        }
                    } else {
                        Author {
                            name: "hydra".into(),
                            url: Some("https://hydralauncher.gg".into()),
                        }
                    },
                    released_at: Some(released.clone()),
                    updated_at: Some(released.clone()),
                    frames: collection
                        .frames
                        .iter()
                        .map(|&(key, price, en, pt_name)| {
                            let (asset_url, asset_type) = asset_of(collection, key);
                            ShopFrame {
                                key: key.into(),
                                name: if pt { pt_name } else { en }.into(),
                                asset_url,
                                asset_type,
                                price,
                                released_at: released.clone(),
                                is_owned: !shop_forgets_owned()
                                    && state.owned.iter().any(|(k, _)| k == key),
                                is_equipped: state.equipped.as_deref() == Some(key),
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        json!(ShopFrames { collections })
    })
}

fn mock_owned(locale: &str, now_ms: i64) -> Value {
    let pt = locale.to_ascii_lowercase().starts_with("pt");
    with_state(now_ms, |state| {
        let mut owned: Vec<&(String, i64)> = state.owned.iter().collect();
        owned.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        let frames = owned
            .into_iter()
            .filter_map(|(key, at)| {
                let (collection, index) = find(key)?;
                if !in_inventory(collection.slug) {
                    return None;
                }
                let (asset_url, asset_type) = asset_of(collection, key);
                let names = collection.frames[index];
                Some(OwnedFrame {
                    key: key.clone(),
                    name: if pt { names.3 } else { names.2 }.into(),
                    asset_url,
                    asset_type,
                    collection_slug: collection.slug.into(),
                    acquired_at: iso(*at),
                })
            })
            .collect();
        json!(OwnedFrames {
            equipped_frame_key: state
                .equipped
                .clone()
                .filter(|key| equipped_in_inventory(key)),
            frames,
        })
    })
}

fn mock_purchase(key: &str, now_ms: i64) -> Result<Value, ApiError> {
    let Some((collection, index)) = find(key) else {
        return error(STATUS_NOT_FOUND, ERROR_NOT_FOUND, json!({}));
    };
    let price = collection.frames[index].1;
    let balance = (start_coins() - mock_spent()).max(0);
    with_state(now_ms, |state| {
        let was_purchased = !state.owned.iter().any(|(k, _)| k == key);
        if was_purchased {
            if !in_shop(collection.slug) {
                return error(STATUS_CONFLICT, ERROR_UNAVAILABLE, json!({}));
            }
            if balance < price {
                return error(
                    STATUS_CONFLICT,
                    ERROR_INSUFFICIENT_COINS,
                    json!({ "balance": balance, "price": price }),
                );
            }
            state.spent += price;
            state.owned.push((key.to_string(), now_ms));
        }
        Ok(json!(Purchase {
            was_purchased,
            key: key.to_string(),
            coins: (start_coins() - state.spent).max(0),
        }))
    })
}

fn mock_equip(body: &Value, now_ms: i64) -> Result<Value, ApiError> {
    if std::env::var_os("HYDRA_GAMIFICATION_MOCK_EQUIP_ERROR").is_some_and(|v| v == "1") {
        return error(STATUS_CONFLICT, ERROR_UNAVAILABLE, json!({}));
    }
    let key = body.get("frameKey").and_then(Value::as_str);
    if let Some(key) = key {
        if find(key).is_none() {
            return error(STATUS_NOT_FOUND, ERROR_NOT_FOUND, json!({}));
        }
        let owned = with_state(now_ms, |s| s.owned.iter().any(|(k, _)| k == key));
        if !owned {
            return error(STATUS_CONFLICT, ERROR_NOT_OWNED, json!({}));
        }
        if !equipped_in_inventory(key) {
            return error(STATUS_CONFLICT, ERROR_UNAVAILABLE, json!({}));
        }
    }
    with_state(now_ms, |state| {
        state.equipped = key.map(str::to_string);
    });
    Ok(json!({ "equippedFrameKey": key }))
}

pub fn mock_answer(
    method: &str,
    path: &str,
    body: &Value,
    now_ms: i64,
) -> Option<Result<Value, ApiError>> {
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    match (method, route) {
        ("get", "/shop/frames") => Some(Ok(mock_shop(query_locale(query), now_ms))),
        ("get", "/profile/frames") => {
            if std::env::var_os("HYDRA_GAMIFICATION_MOCK_OWNED_ERROR").is_some_and(|v| v == "1") {
                return Some(Err(ApiError::Status {
                    status: STATUS_SERVER_ERROR,
                    body: None,
                }));
            }
            Some(Ok(mock_owned(query_locale(query), now_ms)))
        }
        ("put", "/profile/frame") => Some(mock_equip(body, now_ms)),
        ("post", route) => {
            let key = route
                .strip_prefix("/shop/frames/")?
                .strip_suffix("/purchase")?;
            Some(mock_purchase(key, now_ms))
        }
        _ => None,
    }
}

pub fn mock_profile(profile: &mut Value, is_me: bool) {
    if !gamification::mocked() || !is_me {
        return;
    }
    let now = chrono::Utc::now().timestamp_millis();
    let frame = with_state(now, |state| state.equipped.clone()).and_then(|key| {
        let (collection, _) = find(&key)?;
        if !in_inventory(collection.slug) {
            return None;
        }
        let (asset_url, asset_type) = asset_of(collection, &key);
        (!asset_url.is_empty()).then_some(EquippedFrame {
            key,
            asset_url,
            asset_type,
        })
    });
    if let Some(map) = profile.as_object_mut() {
        map.insert("equippedFrame".into(), json!(frame));
    }
}
