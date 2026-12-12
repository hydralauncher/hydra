use base64::{Engine as _, engine::general_purpose::STANDARD};
use prost::Message;
use serde::Serialize;
use serde_json::Value;

use crate::steam_sync::{SteamError, SteamStoreSession};

pub struct StoreRequest {
    method: &'static str,
    data: Vec<u8>,
    decode: fn(&[u8]) -> Result<Value, SteamError>,
}

impl StoreRequest {
    pub fn url(&self) -> reqwest::Url {
        let mut url =
            reqwest::Url::parse("https://store.steampowered.com/").expect("Steam Store origin");
        url.set_path(&format!("/um/{}/", self.method));
        url.query_pairs_mut()
            .append_pair("input_protobuf_encoded", &STANDARD.encode(&self.data));
        url
    }

    pub fn decode(&self, bytes: &[u8]) -> Result<Value, SteamError> {
        (self.decode)(bytes)
    }
}

fn serialize_response<T: Message + Default + Serialize>(bytes: &[u8]) -> Result<Value, SteamError> {
    let response = T::decode(bytes).map_err(|error| SteamError::Other(error.to_string()))?;
    serde_json::to_value(response).map_err(|error| SteamError::Other(error.to_string()))
}

pub fn owned_games_request(
    session: &SteamStoreSession,
    app_id: Option<&str>,
) -> Result<StoreRequest, SteamError> {
    let steamid = session
        .steam_id64
        .parse()
        .map_err(|_| SteamError::SessionRequired)?;
    let appids_filter = app_id
        .map(|id| id.parse::<u32>())
        .transpose()
        .map_err(|_| SteamError::Other("Invalid Steam app ID".into()))?
        .into_iter()
        .collect();
    let mut request = StoreRequest {
        method: "Player/GetOwnedGames",
        data: OwnedGamesRequest {
            steamid,
            include_appinfo: true,
            include_played_free_games: true,
            appids_filter,
        }
        .encode_to_vec(),
        decode: serialize_response::<OwnedGames>,
    };
    if app_id.is_none() {
        request.decode = |bytes| {
            let response =
                OwnedGames::decode(bytes).map_err(|error| SteamError::Other(error.to_string()))?;
            if response.game_count.unwrap_or_default() as usize != response.games.len() {
                log::error!(target: "steam-sync", "Incomplete Steam library response");
                return Err(SteamError::Other("steam-sync-failed".into()));
            }
            serde_json::to_value(response).map_err(|error| SteamError::Other(error.to_string()))
        };
    }
    Ok(request)
}

pub fn achievements_request(app_id: &str) -> Result<StoreRequest, SteamError> {
    let appid = app_id
        .parse()
        .map_err(|_| SteamError::Other("Invalid Steam app ID".into()))?;
    Ok(StoreRequest {
        method: "Player/GetGameAchievements",
        data: AchievementsRequest {
            appid,
            language: "english".into(),
        }
        .encode_to_vec(),
        decode: serialize_response::<Achievements>,
    })
}

pub fn family_group_request(session: &SteamStoreSession) -> Result<StoreRequest, SteamError> {
    let steamid = session
        .steam_id64
        .parse()
        .map_err(|_| SteamError::SessionRequired)?;
    Ok(StoreRequest {
        method: "FamilyGroups/GetFamilyGroupForUser",
        data: FamilyGroupRequest { steamid }.encode_to_vec(),
        decode: serialize_response::<FamilyGroup>,
    })
}

pub fn shared_library_request(group_id: &str) -> Result<StoreRequest, SteamError> {
    let family_groupid = group_id
        .parse()
        .map_err(|_| SteamError::Other("Invalid Steam family ID".into()))?;
    Ok(StoreRequest {
        method: "FamilyGroups/GetSharedLibraryApps",
        data: SharedLibraryRequest {
            family_groupid,
            language: "english".into(),
        }
        .encode_to_vec(),
        decode: serialize_response::<SharedLibrary>,
    })
}

pub fn family_playtime_request(group_id: &str) -> Result<StoreRequest, SteamError> {
    let family_groupid = group_id
        .parse()
        .map_err(|_| SteamError::Other("Invalid Steam family ID".into()))?;
    Ok(StoreRequest {
        method: "FamilyGroups/GetPlaytimeSummary",
        data: FamilyPlaytimeRequest { family_groupid }.encode_to_vec(),
        decode: serialize_response::<FamilyPlaytime>,
    })
}

pub fn last_played_request() -> StoreRequest {
    StoreRequest {
        method: "Player/ClientGetLastPlayedTimes",
        data: Vec::new(),
        decode: serialize_response::<LastPlayed>,
    }
}

#[derive(Message)]
struct OwnedGamesRequest {
    #[prost(uint64, tag = "1")]
    steamid: u64,
    #[prost(bool, tag = "2")]
    include_appinfo: bool,
    #[prost(bool, tag = "3")]
    include_played_free_games: bool,
    #[prost(uint32, repeated, packed = "false", tag = "4")]
    appids_filter: Vec<u32>,
}

#[derive(Message, Serialize)]
struct OwnedGames {
    #[prost(uint32, optional, tag = "1")]
    game_count: Option<u32>,
    #[prost(message, repeated, tag = "2")]
    games: Vec<OwnedGame>,
}

#[derive(Message, Serialize)]
struct OwnedGame {
    #[prost(int32, tag = "1")]
    appid: i32,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(int32, tag = "4")]
    playtime_forever: i32,
    #[prost(uint32, tag = "11")]
    rtime_last_played: u32,
    #[prost(int32, tag = "19")]
    playtime_disconnected: i32,
}

#[derive(Message, Serialize)]
struct LastPlayed {
    #[prost(message, repeated, tag = "1")]
    games: Vec<LastPlayedGame>,
}

#[derive(Message, Serialize)]
struct LastPlayedGame {
    #[prost(int32, tag = "1")]
    appid: i32,
    #[prost(uint32, tag = "2")]
    last_playtime: u32,
    #[prost(int32, tag = "4")]
    playtime_forever: i32,
    #[prost(uint32, tag = "5")]
    first_playtime: u32,
    #[prost(uint32, tag = "15")]
    playtime_disconnected: u32,
}

#[derive(Message)]
struct FamilyGroupRequest {
    #[prost(uint64, tag = "1")]
    steamid: u64,
}

#[derive(Message, Serialize)]
struct FamilyGroup {
    #[prost(uint64, tag = "1")]
    family_groupid: u64,
    #[prost(bool, tag = "2")]
    is_not_member_of_any_group: bool,
}

#[derive(Message)]
struct FamilyPlaytimeRequest {
    #[prost(fixed64, tag = "1")]
    family_groupid: u64,
}

#[derive(Message, Serialize)]
struct FamilyPlaytime {
    #[prost(message, repeated, tag = "1")]
    entries: Vec<PlaytimeEntry>,
    #[prost(message, repeated, tag = "2")]
    entries_by_owner: Vec<PlaytimeEntry>,
}

#[derive(Message, Serialize)]
struct PlaytimeEntry {
    #[prost(fixed64, tag = "1")]
    steamid: u64,
    #[prost(uint32, tag = "2")]
    appid: u32,
    #[prost(uint32, tag = "3")]
    first_played: u32,
    #[prost(uint32, tag = "4")]
    latest_played: u32,
    #[prost(uint32, tag = "5")]
    seconds_played: u32,
}

#[derive(Message)]
struct SharedLibraryRequest {
    #[prost(fixed64, tag = "1")]
    family_groupid: u64,
    #[prost(string, tag = "5")]
    language: String,
}

#[derive(Message, Serialize)]
struct SharedLibrary {
    #[prost(message, repeated, tag = "1")]
    apps: Vec<SharedApp>,
}

#[derive(Message, Serialize)]
struct SharedApp {
    #[prost(uint32, tag = "1")]
    appid: u32,
    #[prost(string, tag = "6")]
    name: String,
    #[prost(int32, tag = "10")]
    exclude_reason: i32,
    #[prost(uint32, tag = "12")]
    rt_last_played: u32,
    #[prost(uint32, tag = "13")]
    rt_playtime: u32,
    #[prost(int32, optional, tag = "14")]
    app_type: Option<i32>,
}

#[derive(Message)]
struct AchievementsRequest {
    #[prost(uint32, tag = "1")]
    appid: u32,
    #[prost(string, tag = "2")]
    language: String,
}

#[derive(Message, Serialize)]
struct Achievements {
    #[prost(message, repeated, tag = "1")]
    achievements: Vec<Achievement>,
}

#[derive(Message, Serialize)]
struct Achievement {
    #[prost(string, tag = "1")]
    internal_name: String,
    #[prost(string, tag = "2")]
    localized_name: String,
    #[prost(string, tag = "3")]
    localized_desc: String,
    #[prost(string, tag = "4")]
    icon: String,
    #[prost(string, tag = "5")]
    icon_gray: String,
    #[prost(bool, tag = "6")]
    hidden: bool,
}
