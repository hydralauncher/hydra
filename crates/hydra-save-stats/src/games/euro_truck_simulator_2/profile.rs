//! Profile-wide files: `profile.sii`, the photo album and the Driving Academy.

use serde::Serialize;

use super::{MAX_FILE_BYTES, percent, tables, unix_seconds};
use crate::SaveFile;
use crate::formats::scs_sii::{self, Document, Unit, Value};

const MAX_MODS: usize = 1024;
const MAX_TRUCK_MODELS: usize = 1024;
const MAX_LANDMARKS: usize = 1024;
const MAX_SCENARIOS: usize = 1024;
const MAX_BOOKS: usize = 64;
const MAX_HINTS: usize = 4096;

/// `profile.sii`: what the game's profile list shows.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Profile data format version (6 in every corpus profile).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub version: Option<u32>,
    /// The profile's name as the player typed it (`profile_name`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// The company's name as the player typed it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub company_name: Option<String>,
    /// Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub created_at: Option<i64>,
    /// Unix seconds of the last save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub saved_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub male: Option<bool>,
    /// Driver portrait index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub face: Option<u32>,
    /// Company logo token (`logo_9`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub logo: Option<String>,
    /// The truck brand picked at creation (a token such as `volvo_nl12_crs_edc`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub brand: Option<String>,
    /// `/map/europe.mbd` for the game's own map; anything else is a map mod.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub map_path: Option<String>,
    pub modded_map: bool,
    /// XP as of the last save (`cached_experience`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_experience: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 631_628)))]
    pub cached_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_distance_km: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<ProfileSummary>,
    /// Mods active when the profile was last saved, in load order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub active_mods: Vec<Mod>,
    /// `customization`: despite the name (TS-SE-Tool guesses a bit set), the in-game clock
    /// (`game_time`, minutes) of the career's furthest save. In the corpus it equals the highest
    /// `game_time` among the profile's saves, and `user_data[9]` + 600 (the clock starts at
    /// 10:00 on day one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_in_game_minute: Option<u32>,
}

/// `user_data[]`: the profile list's career summary (positions from TS-SE-Tool
/// `SaveFileProfileData.cs`).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    /// `user_data[4]`: share of the road network explored.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub roads_explored_percent: Option<f64>,
    /// `user_data[5]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deliveries: Option<u32>,
    /// `user_data[6]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_trucks: Option<u32>,
    /// `user_data[7]`: small garages, tiny ones (the starting HQ) included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_garages: Option<u32>,
    /// `user_data[8]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub large_garages: Option<u32>,
    /// `user_data[9]`: in-game minutes since the career began, here in seconds (the newest
    /// save's `game_time` - 600 in the corpus).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_game_time_seconds: Option<u64>,
    /// `user_data[10]`: real minutes played, here in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub real_time_seconds: Option<u64>,
    /// `user_data[11]`: the truck the player drives (`brand.model`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub current_truck: Option<String>,
    /// `user_data[12]`: owned trucks by model.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub owned_truck_models: Vec<ModelCount>,
    /// `user_data[16]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_trailers: Option<u32>,
    /// `user_data[0]` holds the World of Trucks link time when the profile is linked.
    pub world_of_trucks_linked: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ModelCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub model: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub count: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub name: Option<String>,
}

/// `album/landmarks.sii`: photo trophies taken (a profile-wide list, not per save).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PhotoAlbum {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub count: u32,
    /// Landmark ids (`palermo`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub landmarks: Vec<String>,
}

/// `tutorial_hint_data.sii`: the in-game hints (`tutorial_hint_info` units) and how far the
/// player got through them.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TutorialHints {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub hints: u32,
    /// Hints shown at least once (`show_count` > 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub shown: u32,
    /// Hints the player acted on (`complete_count` > 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub completed: u32,
    /// Hints in `state` 2, done with (the rest are 0 in the corpus).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub done: u32,
}

/// `academy/academy_book_states.sii`: Driving Academy results.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Academy {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub books: Vec<AcademyBook>,
    /// Scenario runs started (`academy_log` entries of type `scenario_start`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub attempts: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcademyBook {
    /// `academy.book.book1`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub book: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub scenarios: Vec<AcademyScenario>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcademyScenario {
    /// `academy.scenario.book1.1_01`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub scenario: String,
    /// The best result's score (`scenario_score`).
    pub score: u32,
    /// Goals with a score, out of `goals`.
    pub goals_scored: u32,
    pub goals: u32,
    /// Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub completed_at: Option<i64>,
}

fn decode(file: &SaveFile) -> Option<Document> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    Some(scs_sii::decode(&bytes, &|_| true)?.document)
}

/// A text value, `None` when empty.
fn text(unit: &Unit, field: &str) -> Option<String> {
    unit.text(field)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn small(unit: &Unit, field: &str) -> Option<u32> {
    u32::try_from(unit.uint(field)?).ok()
}

/// `id|Display name` as the game writes mod references.
pub fn split_mod(entry: &str) -> Mod {
    let (id, name) = entry.split_once('|').unwrap_or((entry, ""));
    Mod {
        id: id.to_owned(),
        name: (!name.is_empty()).then(|| name.to_owned()),
    }
}

pub fn read_profile(file: &SaveFile) -> Option<ProfileInfo> {
    let document = decode(file)?;
    let unit = document.first("user_profile")?;
    let cached_experience = small(unit, "cached_experience");
    let map_path = text(unit, "map_path");
    let user_data = unit.items("user_data");
    Some(ProfileInfo {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        version: small(unit, "version"),
        name: text(unit, "profile_name"),
        company_name: text(unit, "company_name"),
        created_at: unit.int("creation_time").and_then(unix_seconds),
        saved_at: unit.int("save_time").and_then(unix_seconds),
        male: unit.boolean("male"),
        face: small(unit, "face"),
        logo: text(unit, "logo"),
        brand: text(unit, "brand"),
        modded_map: map_path
            .as_deref()
            .is_some_and(|path| path != "/map/europe.mbd"),
        map_path,
        cached_level: cached_experience.map(|xp| tables::level(u64::from(xp)).0),
        cached_experience,
        cached_distance_km: small(unit, "cached_distance"),
        summary: (!user_data.is_empty()).then(|| summary(user_data)),
        active_mods: unit
            .items("active_mods")
            .iter()
            .filter_map(Value::as_str)
            .take(MAX_MODS)
            .map(split_mod)
            .collect(),
        last_in_game_minute: small(unit, "customization"),
    })
}

fn summary(data: &[Value]) -> ProfileSummary {
    let number = |index: usize| -> Option<u32> {
        let value = data.get(index)?;
        value
            .as_u64()
            .or_else(|| value.as_str()?.trim().parse().ok())
            .and_then(|value| u32::try_from(value).ok())
    };
    let word = |index: usize| -> Option<String> {
        data.get(index)?
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let owned_truck_models = word(12)
        .map(|list| {
            list.split(',')
                .filter_map(|entry| {
                    let (model, count) = entry.trim().split_once(':')?;
                    Some(ModelCount {
                        model: model.to_owned(),
                        count: count.trim().parse().ok()?,
                    })
                })
                .filter(|entry| !entry.model.is_empty())
                .take(MAX_TRUCK_MODELS)
                .collect()
        })
        .unwrap_or_default();
    ProfileSummary {
        roads_explored_percent: data.get(4).and_then(Value::as_f64).and_then(percent),
        deliveries: number(5),
        owned_trucks: number(6),
        small_garages: number(7),
        large_garages: number(8),
        in_game_time_seconds: number(9).map(|minutes| u64::from(minutes) * 60),
        real_time_seconds: number(10).map(|minutes| u64::from(minutes) * 60),
        current_truck: word(11),
        owned_truck_models,
        owned_trailers: number(16),
        world_of_trucks_linked: word(0).is_some(),
    }
}

pub fn read_album(file: &SaveFile) -> Option<PhotoAlbum> {
    let document = decode(file)?;
    let info = document.first("album_landmarks_info")?;
    let landmarks: Vec<String> = document
        .links(info, "landmarks")
        .filter_map(|entry| entry.text("landmark_id"))
        .filter(|id| !id.is_empty())
        .take(MAX_LANDMARKS)
        .map(str::to_owned)
        .collect();
    Some(PhotoAlbum {
        file: file.relative_path.clone(),
        count: landmarks.len() as u32,
        landmarks,
    })
}

pub fn read_tutorial_hints(file: &SaveFile) -> Option<TutorialHints> {
    let document = decode(file)?;
    let save = document.first("tutorial_hint_save")?;
    let hints: Vec<&Unit> = document.links(save, "data").take(MAX_HINTS).collect();
    let with = |test: &dyn Fn(&Unit) -> bool| hints.iter().filter(|hint| test(hint)).count() as u32;
    Some(TutorialHints {
        file: file.relative_path.clone(),
        hints: hints.len() as u32,
        shown: with(&|hint| hint.uint("show_count").is_some_and(|count| count > 0)),
        completed: with(&|hint| hint.uint("complete_count").is_some_and(|count| count > 0)),
        done: with(&|hint| hint.uint("state") == Some(2)),
    })
}

pub fn read_academy(file: &SaveFile) -> Option<Academy> {
    let document = decode(file)?;
    let container = document.first("academy_save_container")?;
    let books = document
        .links(container, "book_states")
        .take(MAX_BOOKS)
        .map(|book| AcademyBook {
            book: book.text("book").unwrap_or_default().to_owned(),
            scenarios: document
                .links(book, "scenario_results")
                .take(MAX_SCENARIOS)
                .map(|result| AcademyScenario {
                    scenario: result.text("scenario").unwrap_or_default().to_owned(),
                    score: small(result, "scenario_score").unwrap_or(0),
                    goals_scored: result
                        .items("goal_scores")
                        .iter()
                        .filter(|score| score.as_u64().is_some_and(|score| score > 0))
                        .count() as u32,
                    goals: result.items("goal_scores").len() as u32,
                    completed_at: result.int("creation_time").and_then(unix_seconds),
                })
                .collect(),
        })
        .collect();
    let attempts = document
        .link(container, "log")
        .map(|log| {
            document
                .links(log, "entries")
                .filter(|entry| entry.text("type") == Some("scenario_start"))
                .count() as u32
        })
        .unwrap_or(0);
    Some(Academy {
        file: file.relative_path.clone(),
        books,
        attempts,
    })
}
