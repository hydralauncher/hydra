//! The user profile page's data rules and requests: library pages, stats,
//! souvenirs and the hero color; sort, platform, tabs and play time; and
//! profile edits (presigned image uploads, then PATCH /profile).

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};

/// Games per library page.
pub const LIBRARY_PAGE_SIZE: usize = 48;
/// A library page request's timeout.
pub const LIBRARY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
/// Play time under this many minutes shows in minutes, longer in hours.
pub const MAX_MINUTES_TO_SHOW_IN_PLAYTIME: f64 = 120.0;
/// The hero's default background (RGBA).
pub const DEFAULT_BACKGROUND: [u8; 4] = [0x15, 0x15, 0x15, 0xb3];
/// Badges shown in the profile's badges box.
pub const MAX_VISIBLE_BADGES: usize = 4;
/// Friends shown in the profile's friends box.
pub const MAX_VISIBLE_FRIENDS: usize = 5;
/// Friends per page in the all-friends modal.
pub const FRIENDS_PAGE_SIZE: usize = 20;

/// The library's platform filter, saved in localStorage "profile-platform".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Platform {
    #[default]
    All,
    Pc,
    Classics,
}

impl Platform {
    /// The stored filter (all platforms when unknown).
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("pc") => Platform::Pc,
            Some("classics") => Platform::Classics,
            _ => Platform::All,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::All => "all",
            Platform::Pc => "pc",
            Platform::Classics => "classics",
        }
    }

    /// The shops the filter keeps.
    pub fn shops(self) -> &'static [&'static str] {
        match self {
            Platform::Classics => &["launchbox"],
            Platform::Pc => &["steam", "epic"],
            Platform::All => &["steam", "epic", "launchbox"],
        }
    }
}

/// The library's sort, saved in localStorage "profile-sort-by".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    Playtime,
    AchievementCount,
    #[default]
    PlayedRecently,
}

impl Sort {
    /// The stored sort (played recently when unknown).
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("playtime") => Sort::Playtime,
            Some("achievementCount") => Sort::AchievementCount,
            _ => Sort::PlayedRecently,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Sort::Playtime => "playtime",
            Sort::AchievementCount => "achievementCount",
            Sort::PlayedRecently => "playedRecently",
        }
    }

    /// The sort in effect: achievement sorting needs the profile's
    /// subscription.
    pub fn effective(self, has_active_subscription: bool) -> Self {
        if !has_active_subscription && self == Sort::AchievementCount {
            Sort::PlayedRecently
        } else {
            self
        }
    }
}

/// The souvenir sort (localStorage "profile-souvenir-sort-by").
pub fn souvenir_sort(value: Option<&str>) -> &'static str {
    match value {
        Some("oldest") => "oldest",
        Some("rare") => "rare",
        _ => "recent",
    }
}

/// `/users/{id}/library` query: take, skip, the platform's shops, sortBy.
pub fn library_query(
    skip: usize,
    platform: Platform,
    sort: Option<Sort>,
) -> Vec<(&'static str, String)> {
    let mut query = vec![
        ("take", LIBRARY_PAGE_SIZE.to_string()),
        ("skip", skip.to_string()),
    ];
    query.extend(
        platform
            .shops()
            .iter()
            .map(|shop| ("shop", shop.to_string())),
    );
    // only this route lists custom games
    if platform != Platform::Classics {
        query.push(("shop", crate::custom_games_sync::SHOP.to_string()));
    }
    if let Some(sort) = sort {
        query.push(("sortBy", sort.as_str().to_string()));
    }
    query
}

/// `/users/{id}/stats` query: the platform's shops.
pub fn stats_query(platform: Platform) -> Vec<(&'static str, String)> {
    platform
        .shops()
        .iter()
        .map(|shop| ("shop", shop.to_string()))
        .collect()
}

/// `GET /users/{id}/library` with the caller's query: the main window's
/// [`library_query`], or Big Picture's queries (which put `sortBy` before
/// the shops and send it authenticated).
pub fn get_user_library(
    api: &HydraApi,
    user_id: &str,
    query: &[(&str, String)],
    options: Options,
) -> Result<Value, ApiError> {
    api.get(&format!("/users/{user_id}/library"), query, options)
}

#[derive(Debug, Default)]
pub struct LibraryPage {
    pub library: Vec<Value>,
    pub pinned: Vec<Value>,
    /// The custom games in the whole library, which the stats' `libraryCount`
    /// leaves out.
    pub custom_games_count: f64,
}

/// The query a failed library request is retried with. An API older than
/// custom games answers 400 to their shop, so the retry goes without it.
fn library_retry_query(
    mut query: Vec<(&'static str, String)>,
    error: &ApiError,
) -> Vec<(&'static str, String)> {
    if matches!(error, ApiError::Status { status: 400, .. }) {
        query.retain(|(key, value)| *key != "shop" || value != crate::custom_games_sync::SHOP);
    }
    query
}

/// A library page, the request retried once when it fails.
pub fn fetch_library_page(
    api: &HydraApi,
    user_id: &str,
    skip: usize,
    platform: Platform,
    sort: Option<Sort>,
) -> Result<LibraryPage, ApiError> {
    let query = library_query(skip, platform, sort);
    let options = Options {
        needs_auth: false,
        timeout: Some(LIBRARY_TIMEOUT),
    };
    let response = get_user_library(api, user_id, &query, options).or_else(|error| {
        get_user_library(api, user_id, &library_retry_query(query, &error), options)
    })?;
    let list = |key: &str| {
        response
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    Ok(LibraryPage {
        library: list("library"),
        pinned: list("pinnedGames"),
        custom_games_count: response
            .get("customGamesCount")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    })
}

/// `GET /profile/friends` (`user_id` None: the signed-in user) or
/// `/users/{id}/friends`, authenticated: `take`, `skip`, then one `shop` per
/// entry of `shops` (the main window's friends modal sends Steam and
/// LaunchBox; Big Picture's profile none, with a growing `take`).
pub fn fetch_friends(
    api: &HydraApi,
    user_id: Option<&str>,
    take: usize,
    skip: usize,
    shops: &[&str],
) -> Result<Value, ApiError> {
    let path = match user_id {
        None => "/profile/friends".to_string(),
        Some(id) => format!("/users/{id}/friends"),
    };
    let mut query = vec![("take", take.to_string()), ("skip", skip.to_string())];
    query.extend(shops.iter().map(|shop| ("shop", shop.to_string())));
    api.get(&path, &query, Options::default())
}

/// The user id a profile's friend action goes to: `CANCEL` the relation's
/// `BId`, `ACCEPTED` / `REFUSED` its `AId` (both the profile's user),
/// anything else the profile's id.
pub fn friend_action_target(action: &str, user_id: &str, relation: &Value) -> String {
    let field = |key: &str| {
        relation
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    match action {
        "CANCEL" => field("BId"),
        "ACCEPTED" | "REFUSED" => field("AId"),
        _ => user_id.to_string(),
    }
}

/// A profile's friend actions, as both windows' profiles send them: `SEND`
/// (`POST /profile/friend-requests { friendCode }`), `UNDO_FRIENDSHIP` and
/// `CANCEL` (`DELETE /profile/friend-requests/{id}`), `BLOCK` (`POST
/// /users/{id}/block`), else `PATCH /profile/friend-requests/{id}
/// { requestState }`. Every one but `UNDO_FRIENDSHIP` and `BLOCK` refetches
/// the requests after it. Each reaches the other person: test mode refuses
/// it in the API client (`test_mode::social_write_blocked`).
pub fn friend_action(api: &HydraApi, action: &str, target: &str) -> Result<(), ApiError> {
    match action {
        "UNDO_FRIENDSHIP" | "CANCEL" => api
            .delete(
                &format!("/profile/friend-requests/{target}"),
                Options::default(),
            )
            .map(|_| ())?,
        "BLOCK" => api
            .post(
                &format!("/users/{target}/block"),
                &Value::Null,
                Options::default(),
            )
            .map(|_| ())?,
        "SEND" => api
            .post(
                "/profile/friend-requests",
                &json!({ "friendCode": target }),
                Options::default(),
            )
            .map(|_| ())?,
        _ => api
            .patch(
                &format!("/profile/friend-requests/{target}"),
                &json!({ "requestState": action }),
                Options::default(),
            )
            .map(|_| ())?,
    }
    if action != "UNDO_FRIENDSHIP" && action != "BLOCK" {
        let _ = api.get("/profile/friend-requests", &[], Options::default());
    }
    Ok(())
}

/// `GET /users/{id}/souvenirs`: `take`, `skip`, `sortBy`, Steam and
/// LaunchBox, then `language` when given (the main window sends the UI
/// language, Big Picture none); authenticated when signed in.
pub fn fetch_souvenirs(
    api: &HydraApi,
    user_id: &str,
    take: usize,
    skip: usize,
    sort_by: &str,
    language: Option<&str>,
    signed_in: bool,
) -> Result<Value, ApiError> {
    let mut query = vec![
        ("take", take.to_string()),
        ("skip", skip.to_string()),
        ("sortBy", sort_by.to_string()),
        ("shop", "steam".to_string()),
        ("shop", "epic".to_string()),
        ("shop", "launchbox".to_string()),
    ];
    if let Some(language) = language {
        query.push(("language", language.to_string()));
    }
    api.get(
        &format!(
            "/users/{}/souvenirs",
            crate::screenshots::feed::encode_component(user_id)
        ),
        &query,
        Options {
            needs_auth: signed_in,
            timeout: None,
        },
    )
}

/// The profile's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Library,
    Reviews,
    Souvenirs,
    Screenshots,
    Missions,
}

impl Tab {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "library" => Tab::Library,
            "reviews" => Tab::Reviews,
            "souvenirs" => Tab::Souvenirs,
            "screenshots" => Tab::Screenshots,
            "missions" => Tab::Missions,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Tab::Library => "library",
            Tab::Reviews => "reviews",
            Tab::Souvenirs => "souvenirs",
            Tab::Screenshots => "screenshots",
            Tab::Missions => "missions",
        }
    }
}

/// The tab a profile opens on, from `?tab=`, `?screenshot=` and what is
/// enabled.
pub fn requested_tab(
    requested: Option<&str>,
    has_requested_screenshot: bool,
    screenshots_enabled: bool,
    can_show_missions: bool,
) -> Tab {
    if requested == Some("souvenirs") {
        return Tab::Souvenirs;
    }
    if requested == Some("reviews") {
        return Tab::Reviews;
    }
    if screenshots_enabled && (requested == Some("screenshots") || has_requested_screenshot) {
        return Tab::Screenshots;
    }
    if requested == Some("missions") && can_show_missions {
        return Tab::Missions;
    }
    Tab::Library
}

/// The profile is locked for others: PRIVATE, or FRIENDS without a friendship.
pub fn is_locked(profile: &Value, is_me: bool) -> bool {
    if is_me {
        return false;
    }
    let visibility = profile
        .get("profileVisibility")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let friends = profile
        .get("relation")
        .and_then(|r| r.get("status"))
        .and_then(Value::as_str)
        == Some("ACCEPTED");
    visibility == "PRIVATE" || (visibility == "FRIENDS" && !friends)
}

/// Which buttons the hero panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// The signed-in user's own profile: edit, sign out.
    Me,
    /// No relation: add friend, block.
    None,
    /// Friends: undo friendship, block.
    Friends,
    /// A request the signed-in user sent: cancel.
    Sent,
    /// A request the signed-in user received: accept, ignore.
    Received,
}

pub fn relation(profile: &Value, is_me: bool) -> Relation {
    if is_me {
        return Relation::Me;
    }
    let Some(relation) = profile.get("relation").filter(|r| !r.is_null()) else {
        return Relation::None;
    };
    if relation.get("status").and_then(Value::as_str) == Some("ACCEPTED") {
        return Relation::Friends;
    }
    let id = profile.get("id").and_then(Value::as_str);
    if relation.get("BId").and_then(Value::as_str) == id {
        Relation::Sent
    } else {
        Relation::Received
    }
}

/// The play time line: minutes under two hours, else hours. `format_number`
/// writes a whole number in the UI language. Returns the i18n key and the
/// amount.
pub fn play_time(
    seconds: f64,
    short: bool,
    format_number: impl Fn(f64) -> String,
) -> (&'static str, String) {
    let minutes = seconds / 60.0;
    if minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME {
        let key = if short {
            "amount_minutes_short"
        } else {
            "amount_minutes"
        };
        return (key, to_fixed(minutes, 0));
    }
    let hours = minutes / 60.0;
    if short {
        ("amount_hours_short", (hours.floor() as i64).to_string())
    } else {
        ("amount_hours", format_number(hours.round()))
    }
}

/// `value` rounded to `digits` decimals, all of them written.
pub fn to_fixed(value: f64, digits: usize) -> String {
    let factor = 10f64.powi(digits as i32);
    let rounded = (value * factor).round() / factor;
    format!("{rounded:.digits$}")
}

/// Achievement points: in full under 100,000, else in K or M with one
/// decimal.
pub fn achievement_points(points: f64, format_number: impl Fn(f64) -> String) -> String {
    if points < 100_000.0 {
        return format_number(points.round());
    }
    if points < 1_000_000.0 {
        return format!("{}K", to_fixed(points / 1000.0, 1));
    }
    format!("{}M", to_fixed(points / 1_000_000.0, 1))
}

/// Every achievement unlocked.
pub fn is_completed(achievements: i64, unlocked: i64) -> bool {
    achievements > 0 && unlocked >= achievements
}

/// An image's average color: every 10th pixel of the RGBA data, the sums
/// divided by length / 40.
pub fn average_color(rgba: &[u8]) -> [u8; 3] {
    if rgba.len() < 4 {
        return [0, 0, 0];
    }
    let step = 4 * 10;
    let count = rgba.len() as f64 / step as f64;
    let (mut r, mut g, mut b) = (0f64, 0f64, 0f64);
    let mut i = 0;
    while i + 2 < rgba.len() {
        r += rgba[i] as f64;
        g += rgba[i + 1] as f64;
        b += rgba[i + 2] as f64;
        i += step;
    }
    let channel = |sum: f64| (sum / count).round().clamp(0.0, 255.0) as u8;
    [channel(r), channel(g), channel(b)]
}

/// Darkens a color: HSL lightness times (1 - amount), back to RGB.
pub fn darken(rgb: [u8; 3], amount: f64) -> [u8; 3] {
    let (h, s, l) = rgb_to_hsl(rgb);
    // The HSL values are rounded to one decimal.
    let one = |v: f64| (v * 10.0).round() / 10.0;
    hsl_to_rgb(one(h), one(s), one(l - l * amount))
}

/// The hero's 135deg gradient: the average color darkened by 0.5, then by
/// 0.6 at 50% alpha.
pub fn hero_gradient(average: [u8; 3]) -> ([u8; 4], [u8; 4]) {
    let [r1, g1, b1] = darken(average, 0.5);
    let [r2, g2, b2] = darken(average, 0.6);
    ([r1, g1, b1, 255], [r2, g2, b2, 128])
}

// RGB to HSL and back (h in degrees, s and l in percent).
fn rgb_to_hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let min = r.min(g).min(b);
    let max = r.max(g).max(b);
    let delta = max - min;
    let mut h = if max == min {
        0.0
    } else if r == max {
        (g - b) / delta
    } else if g == max {
        2.0 + (b - r) / delta
    } else {
        4.0 + (r - g) / delta
    };
    h = (h * 60.0).min(360.0);
    if h < 0.0 {
        h += 360.0;
    }
    let l = (min + max) / 2.0;
    let s = if max == min {
        0.0
    } else if l <= 0.5 {
        delta / (max + min)
    } else {
        delta / (2.0 - max - min)
    };
    (h, s * 100.0, l * 100.0)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    let (h, s, l) = (h / 360.0, s / 100.0, l / 100.0);
    if s == 0.0 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return [v, v, v];
    }
    let t2 = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let t1 = 2.0 * l - t2;
    let mut rgb = [0u8; 3];
    for (i, channel) in rgb.iter_mut().enumerate() {
        let mut t3 = h + 1.0 / 3.0 * -(i as f64 - 1.0);
        if t3 < 0.0 {
            t3 += 1.0;
        }
        if t3 > 1.0 {
            t3 -= 1.0;
        }
        let value = if 6.0 * t3 < 1.0 {
            t1 + (t2 - t1) * 6.0 * t3
        } else if 2.0 * t3 < 1.0 {
            t2
        } else if 3.0 * t3 < 2.0 {
            t1 + (t2 - t1) * (2.0 / 3.0 - t3) * 6.0
        } else {
            t1
        };
        *channel = (value * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    rgb
}

/// The friend code field: trimmed, at most 8 characters.
pub fn friend_code(input: &str) -> String {
    input.trim().chars().take(8).collect()
}

/// The edit profile modal's display name check: the i18n key of the error
/// (or None when valid).
pub fn display_name_error(name: &str) -> Option<&'static str> {
    let length = name.chars().count();
    if name.is_empty() {
        Some("required_field")
    } else if length < 3 {
        Some("displayname_min_length")
    } else if length > 50 {
        Some("displayname_max_length")
    } else {
        None
    }
}

/// The longest description a profile report takes.
pub const MAX_REPORT_DESCRIPTION_LENGTH: usize = 255;

pub const MAX_PROFILE_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_BACKGROUND_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// A profile image in an update: unchanged, removed, or a new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageChange {
    Keep,
    Remove,
    Upload(std::path::PathBuf),
}

/// The file's image MIME type, from its first bytes.
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        // An animated PNG (an acTL chunk before IDAT) is APNG.
        return Some(
            if crate::profile_image::png_is_animated(bytes) == Some(true) {
                "image/apng"
            } else {
                "image/png"
            },
        );
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

/// Uploads an image: POST /presigned-urls/{type} with the extension and
/// size, PUT the bytes there, and return the stored URL.
fn upload_image(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    kind: &str,
    path: &Path,
) -> Result<String, ApiError> {
    let bytes = std::fs::read(path).map_err(|e| ApiError::Network(e.to_string()))?;
    let limit = if kind == "background-image" {
        MAX_BACKGROUND_IMAGE_BYTES
    } else {
        MAX_PROFILE_IMAGE_BYTES
    };
    if bytes.len() as u64 > limit {
        return Err(ApiError::Network("image too large".into()));
    }
    let mime = sniff_mime(&bytes);
    let extension = match mime {
        Some("image/webp") => "webp".to_string(),
        Some("image/gif") => "gif".to_string(),
        Some("image/png" | "image/apng") => "png".to_string(),
        Some("image/jpeg") => "jpeg".to_string(),
        _ => path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_string(),
    };
    let length = bytes.len();
    let response = api.post(
        &format!("/presigned-urls/{kind}"),
        &json!({ "imageExt": extension, "imageLength": length }),
        Options::default(),
    )?;
    let presigned = response
        .get("presignedUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::Network("missing presignedUrl".into()))?;
    let mut request = http.put(presigned).body(bytes);
    if let Some(mime) = mime {
        let mime = if mime == "image/apng" {
            "image/png"
        } else {
            mime
        };
        request = request.header("Content-Type", mime);
    }
    let status = request
        .send()
        .map_err(|e| ApiError::Network(e.to_string()))?
        .status();
    if !status.is_success() {
        return Err(ApiError::Status {
            status: status.as_u16(),
            body: None,
        });
    }
    let field = if kind == "background-image" {
        "backgroundImageUrl"
    } else {
        "profileImageUrl"
    };
    response
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| ApiError::Network(format!("missing {field}")))
}

/// Updates the profile: the other fields as given, images uploaded first (a
/// failed upload fails the update), then PATCH /profile. Returns the updated
/// profile.
pub fn update_profile(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    fields: Map<String, Value>,
    profile_image: ImageChange,
    background_image: ImageChange,
) -> Result<Value, ApiError> {
    let mut payload = fields;
    for (change, kind, field) in [
        (profile_image, "profile-image", "profileImageUrl"),
        (background_image, "background-image", "backgroundImageUrl"),
    ] {
        match change {
            ImageChange::Keep => {}
            ImageChange::Remove => {
                payload.insert(field.into(), Value::Null);
            }
            ImageChange::Upload(path) => {
                let url = upload_image(api, http, kind, &path)?;
                payload.insert(field.into(), Value::String(url));
            }
        }
    }
    api.patch("/profile", &Value::Object(payload), Options::default())
}

/// The cached user details after an update: they keep the fields
/// PATCH /profile doesn't return.
pub fn merge_user_details(previous: Option<&Value>, response: &Value) -> Value {
    let mut user = response.clone();
    let field = |key: &str| previous.and_then(|p| p.get(key)).cloned();
    if let Some(map) = user.as_object_mut() {
        map.insert(
            "username".into(),
            field("username").unwrap_or_else(|| Value::String(String::new())),
        );
        map.insert(
            "subscription".into(),
            field("subscription").unwrap_or(Value::Null),
        );
        map.insert(
            "workwondersJwt".into(),
            field("workwondersJwt").unwrap_or_else(|| Value::String(String::new())),
        );
        map.insert(
            "karma".into(),
            field("karma").unwrap_or_else(|| Value::from(0)),
        );
        let gifts = response
            .get("allowCloudGifts")
            .filter(|v| !v.is_null())
            .cloned()
            .or_else(|| field("allowCloudGifts").filter(|v| !v.is_null()))
            .unwrap_or(Value::Bool(true));
        map.insert("allowCloudGifts".into(), gifts);
    }
    user
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shops(query: &[(&'static str, String)]) -> Vec<String> {
        query
            .iter()
            .filter(|(key, _)| *key == "shop")
            .map(|(_, value)| value.clone())
            .collect()
    }

    #[test]
    fn a_rejected_library_request_is_retried_without_custom_games() {
        let query = library_query(48, Platform::All, Some(Sort::Playtime));
        let custom = crate::custom_games_sync::SHOP.to_string();
        assert!(shops(&query).contains(&custom));

        let status = |status| ApiError::Status { status, body: None };
        let retry = library_retry_query(query.clone(), &status(400));
        assert!(!shops(&retry).contains(&custom));
        assert_eq!(retry.len(), query.len() - 1);

        for error in [status(500), ApiError::Network("timeout".into())] {
            assert_eq!(library_retry_query(query.clone(), &error), query);
        }
    }
}
