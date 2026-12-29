//! Made-up notifications for the test runs, kept in memory.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};

use super::{Failed, Page};

/// Stands for the signed-in user, so that the page exists (without the
/// screenshot and the souvenir).
const OWNER: &str = "sample-owner";

struct Samples {
    api: Vec<Value>,
    local: Vec<Value>,
    /// The next this many lists fail.
    failures: usize,
}

fn name() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        if !hydra_core::test_mode::account_writes_blocked() {
            return None;
        }
        std::env::var("HYDRA_BP_DEV_OPEN")
            .ok()?
            .strip_prefix("notifications-")
            .map(str::to_string)
    })
    .as_deref()
}

pub fn on() -> bool {
    name().is_some()
}

/// The features the samples need are on, but for `off`.
pub fn feature() -> Option<bool> {
    name().map(|name| name != "off")
}

fn with<R>(f: impl FnOnce(&mut Samples) -> R) -> R {
    static SAMPLES: OnceLock<Mutex<Samples>> = OnceLock::new();
    let samples = SAMPLES.get_or_init(|| Mutex::new(build(name().unwrap_or_default())));
    f(&mut samples.lock().unwrap_or_else(|e| e.into_inner()))
}

/// How long an answer takes, and in the "slow" sample.
const ANSWER_TIME: Duration = Duration::from_millis(300);
const SLOW_ANSWER_TIME: Duration = Duration::from_secs(9);

fn wait() {
    std::thread::sleep(match name() {
        Some("slow") => SLOW_ANSWER_TIME,
        _ => ANSWER_TIME,
    });
}

fn refused() -> Result<(), Failed> {
    wait();
    if name() == Some("refuse") {
        return Err(Failed);
    }
    Ok(())
}

fn is(value: &Value, id: Option<&str>) -> bool {
    id.is_none_or(|id| value["id"] == id)
}

fn unread(value: &Value) -> bool {
    value["isRead"] != true
}

pub fn fetch(take: usize, skip: usize) -> Result<Page, Failed> {
    wait();
    with(|s| {
        let older = name() == Some("morefail");
        if s.failures > 0 && (skip > 0) == older {
            s.failures -= 1;
            return Err(Failed);
        }
        Ok(Page {
            rows: s
                .api
                .iter()
                .skip(skip)
                .take(take)
                .cloned()
                .map(owned)
                .collect(),
            has_more: skip + take < s.api.len(),
        })
    })
}

fn owned(mut n: Value) -> Value {
    if let Some(user) = crate::app::user_details()
        && let Some(id) = user["id"].as_str()
    {
        if n["variables"]["ownerId"] == OWNER {
            n["variables"]["ownerId"] = id.into();
        }
        if n["type"] == "SOUVENIR_LIKE" {
            n["url"] = format!("/profile/{id}").into();
        }
    }
    n
}

pub fn unread_count() -> u32 {
    with(|s| s.api.iter().filter(|n| unread(n)).count() as u32)
}

pub fn read(id: Option<&str>) -> Result<(), Failed> {
    refused()?;
    with(|s| mark(&mut s.api, id));
    Ok(())
}

pub fn delete(id: Option<&str>) -> Result<(), Failed> {
    refused()?;
    with(|s| s.api.retain(|n| n["priority"] == 1 || !is(n, id)));
    Ok(())
}

pub fn answer(sender: &str) -> Result<(), Failed> {
    refused()?;
    with(|s| s.api.retain(|n| n["variables"]["senderId"] != sender));
    Ok(())
}

pub fn local() -> Vec<Value> {
    with(|s| s.local.clone())
}

pub fn read_local(id: Option<&str>) {
    with(|s| mark(&mut s.local, id));
}

pub fn delete_local(id: &str) {
    with(|s| s.local.retain(|n| n["id"] != id));
}

fn mark(list: &mut [Value], id: Option<&str>) {
    for n in list.iter_mut().filter(|n| is(n, id)) {
        n["isRead"] = true.into();
    }
}

fn build(name: &str) -> Samples {
    let mut minutes = 0;
    let mut row = |kind: &str, read: bool, url: &str, variables: Value| {
        minutes += 37;
        json!({
            "id": format!("sample-{minutes}"),
            "type": kind,
            "isRead": read,
            "priority": i32::from(kind == "FRIEND_REQUEST_RECEIVED"),
            "url": url,
            "pictureUrl": null,
            "variables": variables,
            "createdAt": ago(minutes),
        })
    };
    let request = |row: &mut dyn FnMut(&str, bool, &str, Value) -> Value, who: &str| {
        row(
            "FRIEND_REQUEST_RECEIVED",
            false,
            &format!("/profile/sample-{who}"),
            json!({ "senderId": format!("sample-{who}"), "senderDisplayName": who }),
        )
    };
    let game = "/game/steam/1091500?title=Cyberpunk%202077";
    let title = "Cyberpunk 2077";
    let mut api = vec![
        request(&mut row, "Mara"),
        request(&mut row, "Tomas"),
        row(
            "REVIEW_UPVOTE",
            false,
            &format!("{game}&reviews=true"),
            json!({ "gameTitle": title, "upvoteCount": 12 }),
        ),
        row(
            "SCREENSHOT_COMMENT",
            false,
            "",
            json!({ "gameTitle": title, "commentCount": 3, "ownerId": OWNER, "screenshotId": "sample-shot" }),
        ),
        row(
            "LEADERBOARD_RANK_CHANGED",
            false,
            "/leaderboards/playtime",
            json!({ "metric": "playtime", "newRank": 12, "previousRank": 18, "direction": "up", "scope": "global", "boardType": "game", "shop": "steam", "objectId": "1091500", "gameTitle": title }),
        ),
        row(
            "LEADERBOARD_MISSING_PHOTO",
            true,
            "/leaderboards/playtime",
            json!({ "metric": "playtime", "missingPhotoRank": 7 }),
        ),
        row(
            "FRIEND_REQUEST_ACCEPTED",
            true,
            "/profile/sample-ines",
            json!({ "accepterId": "sample-ines", "accepterDisplayName": "Ines" }),
        ),
        row(
            "BADGE_RECEIVED",
            true,
            "/badges",
            json!({ "badgeName": "early-adopter" }),
        ),
        row(
            "RETROACHIEVEMENTS_CREDENTIALS_INVALID",
            false,
            "/profile/integrations/retroachievements",
            json!({}),
        ),
        row(
            "SOUVENIR_LIKE",
            true,
            &format!("/profile/{OWNER}"),
            json!({ "gameTitle": title, "likeCount": 4, "souvenirId": "sample-souvenir" }),
        ),
        row(
            "CLOUD_GIFT_RECEIVED",
            true,
            "",
            json!({ "giftId": "sample-gift", "buyerDisplayName": "Leo", "durationMonths": 3 }),
        ),
        row("SOMETHING_NEW", false, "", json!({})),
    ];
    if name.starts_with("more") {
        for i in 0..40 {
            api.push(row(
                "REVIEW_ANSWER",
                i % 3 != 0,
                &format!("{game}&reviews=true"),
                json!({ "gameTitle": format!("Game {}", i + 1), "answerAuthorDisplayName": "Leo" }),
            ));
        }
    }
    let mut local = vec![
        json!({
            "id": "local-update",
            "type": "UPDATE_AVAILABLE",
            "title": crate::app::tr_with_string("notifications.new_update_available", &[("version", "9.9.9".into())]),
            "description": crate::app::tr_string("notifications.restart_to_install_update"),
            "isRead": false,
            "createdAt": ago(5),
        }),
        json!({
            "id": "local-extraction",
            "type": "EXTRACTION_FAILED",
            "title": title,
            "description": "The archive is damaged, so Hydra could not extract it. Download the game again, or choose another download option on the game page.",
            "url": "/game/steam/1091500",
            "isRead": false,
            "createdAt": ago(100),
        }),
        json!({
            "id": "local-scan",
            "type": "SCAN_GAMES_COMPLETE",
            "title": "3 games found",
            "description": "They are in your library now.",
            "url": "/library",
            "isRead": true,
            "createdAt": ago(60 * 24 * 4),
        }),
    ];
    match name {
        "empty" => {
            api.clear();
            local.clear();
        }
        "requests" => {
            api.truncate(2);
            local.truncate(1);
        }
        _ => {}
    }
    Samples {
        api,
        local,
        failures: match name {
            // when Big Picture starts, and when the list opens
            "failed" => 2,
            "morefail" => 1,
            _ => 0,
        },
    }
}

fn ago(minutes: i64) -> String {
    (chrono::Utc::now() - chrono::TimeDelta::minutes(minutes))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
