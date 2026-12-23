use hydra_overlay_protocol::{
    ENV_SESSION, ENV_STEAM_APP_ID, STEAM_KEY_PREFIX, SessionId, session_id,
};

use super::{Mapping, platform};

pub(super) struct Lookup {
    pub(super) session: Option<(Mapping, &'static str)>,
    pub(super) tried: String,
}

fn token() -> Option<SessionId> {
    std::env::var(ENV_SESSION)
        .ok()
        .and_then(|text| SessionId::from_hex(text.trim()))
}

fn steam() -> Option<SessionId> {
    let app_id = std::env::var(ENV_STEAM_APP_ID).ok()?;
    let app_id = app_id.trim();
    (!app_id.is_empty()).then(|| session_id(&format!("{STEAM_KEY_PREFIX}{app_id}")))
}

pub(super) fn resolve() -> Lookup {
    let mut candidates: Vec<(&'static str, Vec<SessionId>)> = vec![
        ("the environment token", token().into_iter().collect()),
        (
            "the process ticket",
            platform::ticket().into_iter().collect(),
        ),
        ("SteamAppId", steam().into_iter().collect()),
        ("the session roots", platform::roots()),
    ];
    candidates.retain(|(_, ids)| !ids.is_empty());
    let tried = if candidates.is_empty() {
        "no token, ticket, SteamAppId or matching session roots".to_string()
    } else {
        let names: Vec<_> = candidates.iter().map(|(name, _)| *name).collect();
        format!("{} did not open a live session", names.join(", "))
    };
    let session = candidates.into_iter().find_map(|(source, ids)| {
        ids.into_iter()
            .find_map(platform::open_session)
            .map(|view| (view, source))
    });
    Lookup { session, tried }
}
