//! The notifications' helpers: the item content per type, visibility and
//! the click targets.

use serde_json::Value;

fn t_s(key: &str) -> String {
    crate::app::i18n().t(key)
}

fn tr_with_s(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> String {
    crate::app::i18n().t_with(key, args)
}

pub(super) fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .map(|x| {
            x.as_str().map(str::to_string).unwrap_or_else(|| {
                if x.is_null() {
                    String::new()
                } else {
                    x.to_string()
                }
            })
        })
        .unwrap_or_default()
}

pub(crate) fn var(n: &Value, key: &str) -> String {
    let value = n.get("variables").map(|v| text(v, key)).unwrap_or_default();
    // a name, as HTML draws it (runs of spaces collapse)
    if key.ends_with("DisplayName") {
        crate::app::collapse_spaces(&value)
    } else {
        value
    }
}

pub(super) fn id_of(v: &Value) -> String {
    text(v, "id")
}

pub(super) fn is_read(v: &Value) -> bool {
    v.get("isRead").and_then(Value::as_bool) == Some(true)
}

/// Whether an API notification shows: the leaderboard and screenshot types
/// are feature-gated.
pub(super) fn visible(n: &Value) -> bool {
    let kind = text(n, "type");
    if kind == "LEADERBOARD_RANK_CHANGED" || kind == "LEADERBOARD_MISSING_PHOTO" {
        return crate::services::features::enabled("GLOBAL_LEADERBOARDS");
    }
    if !kind.starts_with("SCREENSHOT_") {
        return true;
    }
    crate::services::features::enabled("SCREENSHOTS")
        && (kind == "SCREENSHOT_LIKE" || crate::services::features::enabled("SCREENSHOT_COMMENTS"))
}

/// A leaderboard notification's text (and the rank chip).
pub(crate) fn leaderboard_text(n: &Value) -> Option<(String, String, String)> {
    let kind = text(n, "type");
    let rank_kind = kind == "LEADERBOARD_RANK_CHANGED";
    let photo_kind = kind == "LEADERBOARD_MISSING_PHOTO";
    if !rank_kind && !photo_kind {
        return None;
    }
    let metric = var(n, "metric");
    let rank: i64 = var(
        n,
        if rank_kind {
            "newRank"
        } else {
            "missingPhotoRank"
        },
    )
    .parse()
    .ok()
    .filter(|r: &i64| *r > 0)?;
    if metric.is_empty() {
        return None;
    }
    let scope = if rank_kind && var(n, "scope") == "friends" {
        "friends"
    } else {
        "global"
    };
    let game_title = (var(n, "boardType") == "game"
        && !var(n, "shop").is_empty()
        && !var(n, "objectId").is_empty())
    .then(|| var(n, "gameTitle"));
    let moment = var(n, "moment");
    let moment = ["leader", "top3", "top100"]
        .contains(&moment.as_str())
        .then_some(moment);
    let direction_down = rank_kind && var(n, "direction") == "down";
    let metric_label = {
        let key = format!("leaderboards.metric_{metric}");
        let value = t_s(&key);
        if value == key { metric.clone() } else { value }
    };
    let board = match &game_title {
        Some(game) => tr_with_s(
            "notifications_page.leaderboard_board_game",
            &[
                ("metric", metric_label.clone().into()),
                ("game", game.clone().into()),
            ],
        ),
        None => tr_with_s(
            &format!("notifications_page.leaderboard_board_{scope}"),
            &[("metric", metric_label.into())],
        ),
    };
    let title_key = if photo_kind {
        "leaderboard_missing_photo_title".to_string()
    } else if moment.as_deref() == Some("leader") && scope == "friends" {
        "leaderboard_leader_friends_title".to_string()
    } else if let Some(moment) = &moment {
        format!("leaderboard_{moment}_title")
    } else if direction_down {
        "leaderboard_down_title".to_string()
    } else {
        "leaderboard_up_title".to_string()
    };
    let title = t_s(&format!("notifications_page.{title_key}"));
    let args = [("rank", rank.to_string().into()), ("board", board.into())];
    let description = if photo_kind {
        tr_with_s(
            "notifications_page.leaderboard_missing_photo_description",
            &args,
        )
    } else {
        let mut text = tr_with_s(
            if direction_down {
                "notifications_page.leaderboard_down_description"
            } else {
                "notifications_page.leaderboard_rank_description"
            },
            &args,
        );
        if let Some(cloud) = var(n, "cloudRank").parse::<i64>().ok().filter(|r| *r > 0) {
            text = format!(
                "{text} {}",
                tr_with_s(
                    "notifications_page.leaderboard_cloud_rank",
                    &[("rank", cloud.to_string().into())]
                )
            );
        }
        text
    };
    Some((title, description, format!("#{rank}")))
}

/// An API notification's title, description, icon and amber flag.
pub(super) fn api_content(n: &Value, badges: &[Value]) -> (String, String, &'static str, bool) {
    let kind = text(n, "type");
    let tw = |key: &str, args: &[(&str, String)]| {
        let args: Vec<(&str, hydra_i18n::Arg)> =
            args.iter().map(|(k, v)| (*k, v.clone().into())).collect();
        tr_with_s(&format!("notifications_page.{key}"), &args)
    };
    let count = |key: &str| -> f64 { var(n, key).parse::<f64>().unwrap_or(1.0) };
    let tc = |key: &str, c: f64, args: &[(&str, String)]| {
        let args: Vec<(&str, hydra_i18n::Arg)> =
            args.iter().map(|(k, v)| (*k, v.clone().into())).collect();
        crate::app::i18n().t_count(&format!("notifications_page.{key}"), c, &args)
    };
    let screenshot_game = {
        let g = var(n, "gameTitle");
        if !g.is_empty() {
            g
        } else if !var(n, "customGameTitle").is_empty() {
            var(n, "customGameTitle")
        } else {
            t_s("notifications_page.screenshot_custom_game")
        }
    };
    match kind.as_str() {
        "FRIEND_REQUEST_RECEIVED" => (
            tw("friend_request_received_title", &[]),
            tw(
                "friend_request_received_description",
                &[("displayName", var(n, "senderDisplayName"))],
            ),
            "person",
            false,
        ),
        "FRIEND_REQUEST_ACCEPTED" => (
            tw("friend_request_accepted_title", &[]),
            tw(
                "friend_request_accepted_description",
                &[("displayName", var(n, "accepterDisplayName"))],
            ),
            "person",
            false,
        ),
        "BADGE_RECEIVED" => {
            let name = var(n, "badgeName");
            let description = badges
                .iter()
                .find(|b| text(b, "name") == name)
                .map(|b| text(b, "description"))
                .filter(|d| !d.is_empty())
                .unwrap_or(name);
            (
                tw("badge_received_title", &[]),
                description,
                "person",
                false,
            )
        }
        "REVIEW_UPVOTE" => (
            tw("review_upvote_title", &[("gameTitle", var(n, "gameTitle"))]),
            tc("review_upvote_description", count("upvoteCount"), &[]),
            "star",
            true,
        ),
        "REVIEW_ANSWER" => (
            tw("review_answer_title", &[("gameTitle", var(n, "gameTitle"))]),
            tw(
                "review_answer_description",
                &[("displayName", var(n, "answerAuthorDisplayName"))],
            ),
            "comment",
            true,
        ),
        "REVIEW_ANSWER_UPVOTE" => (
            tw(
                "review_answer_upvote_title",
                &[("gameTitle", var(n, "gameTitle"))],
            ),
            tc(
                "review_answer_upvote_description",
                count("upvoteCount"),
                &[],
            ),
            "star",
            true,
        ),
        "SOUVENIR_LIKE" => (
            tw("souvenir_like_title", &[("gameTitle", var(n, "gameTitle"))]),
            tc("souvenir_like_description", count("likeCount"), &[]),
            "heart",
            false,
        ),
        "SCREENSHOT_LIKE" => (
            tw(
                "screenshot_like_title",
                &[("gameTitle", screenshot_game.clone())],
            ),
            tc("screenshot_like_description", count("likeCount"), &[]),
            "heart",
            false,
        ),
        "SCREENSHOT_COMMENT" => (
            tw(
                "screenshot_comment_title",
                &[("gameTitle", screenshot_game.clone())],
            ),
            tc(
                "screenshot_comment_description",
                count("commentCount"),
                &[("gameTitle", screenshot_game.clone())],
            ),
            "comment",
            false,
        ),
        "SCREENSHOT_COMMENT_UPVOTE" => (
            tw(
                "screenshot_comment_upvote_title",
                &[("gameTitle", screenshot_game)],
            ),
            tc(
                "screenshot_comment_upvote_description",
                count("upvoteCount"),
                &[],
            ),
            "thumbsup",
            false,
        ),
        "RETROACHIEVEMENTS_CREDENTIALS_RESTORED" => (
            tw("retroachievements_credentials_restored_title", &[]),
            tw("retroachievements_credentials_restored_description", &[]),
            "ra",
            false,
        ),
        "RETROACHIEVEMENTS_CREDENTIALS_INVALID" => (
            tw("retroachievements_credentials_invalid_title", &[]),
            tw("retroachievements_credentials_invalid_description", &[]),
            "ra",
            false,
        ),
        "RETROACHIEVEMENTS_SYNC_FAILED" => (
            tw("retroachievements_sync_failed_title", &[]),
            tw(
                "retroachievements_sync_failed_description",
                &[("gameTitle", var(n, "gameTitle"))],
            ),
            "ra",
            false,
        ),
        "CLOUD_GIFT_RECEIVED" => {
            let months: Option<f64> = var(n, "durationMonths").parse().ok();
            let title = match months {
                Some(m) => tc("cloud_gift_received_title", m, &[]),
                None => tw("cloud_gift_received_title", &[]),
            };
            (
                title,
                tw(
                    "cloud_gift_received_description",
                    &[("displayName", var(n, "buyerDisplayName"))],
                ),
                "gift",
                false,
            )
        }
        _ => (tw("notification", &[]), String::new(), "person", false),
    }
}

/// The notification's click target: the URL's target, plus the souvenir or
/// screenshot to open.
pub(super) fn target(n: &Value) -> Option<String> {
    let base = url_target(n)?;
    let kind = text(n, "type");
    let (pathname, query) = base.split_once('?').unwrap_or((base.as_str(), ""));
    let mut params: Vec<(String, String)> =
        crate::nav::Location::parse(&format!("/?{query}")).query;
    let set = |params: &mut Vec<(String, String)>, key: &str, value: String| {
        params.retain(|(k, _)| k != key);
        params.push((key.to_string(), value));
    };
    if kind == "SOUVENIR_LIKE" {
        let souvenir = Some(var(n, "souvenirId"))
            .filter(|v| !v.is_empty())
            .or_else(|| Some(var(n, "souvenirKey")).filter(|v| !v.is_empty()));
        let Some(souvenir) = souvenir else {
            return Some(base);
        };
        set(&mut params, "tab", "souvenirs".into());
        set(&mut params, "souvenir", souvenir);
    } else if kind.starts_with("SCREENSHOT_") {
        let owner = Some(var(n, "ownerId"))
            .filter(|v| !v.is_empty())
            .or_else(|| {
                params
                    .iter()
                    .find(|(k, _)| k == "userId")
                    .map(|(_, v)| v.clone())
            });
        params.retain(|(k, _)| k != "userId");
        let path = match owner {
            Some(owner) if !pathname.starts_with("/profile/") => {
                format!("/profile/{}", url_encode(&owner))
            }
            _ => pathname.to_string(),
        };
        set(&mut params, "tab", "screenshots".into());
        let screenshot = var(n, "screenshotId");
        if !screenshot.is_empty() {
            set(&mut params, "screenshot", screenshot);
        }
        return Some(with_query(&path, &params));
    } else {
        return Some(base);
    }
    Some(with_query(pathname, &params))
}

pub(super) fn with_query(path: &str, params: &[(String, String)]) -> String {
    if params.is_empty() {
        return path.to_string();
    }
    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{}={}", crate::nav::encode(k), crate::nav::encode(v)))
        .collect();
    format!("{path}?{}", query.join("&"))
}

/// The route a notification's `url` opens (a screenshot notification
/// without one opens its owner's profile).
pub(super) fn url_target(n: &Value) -> Option<String> {
    let kind = text(n, "type");
    let mut url = text(n, "url");
    if url.is_empty() {
        if !kind.starts_with("SCREENSHOT_") {
            return None;
        }
        let owner = var(n, "ownerId");
        if owner.is_empty() {
            return None;
        }
        url = format!("/profile/{owner}");
    }
    let parsed = reqwest::Url::parse(&format!(
        "http://localhost{}",
        if url.starts_with('/') {
            url.clone()
        } else {
            format!("/{url}")
        }
    ))
    .ok()?;
    let param = |k: &str| {
        parsed
            .query_pairs()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.into_owned())
    };
    let path = parsed.path().to_string();
    if path == "/profile"
        && let Some(user) = param("userId")
    {
        let mut query: Vec<String> = Vec::new();
        for key in ["tab", "souvenir", "screenshot"] {
            if let Some(value) = param(key).filter(|v| !v.is_empty()) {
                query.push(format!("{key}={}", url_encode(&value)));
            }
        }
        return Some(if query.is_empty() {
            format!("/profile/{user}")
        } else {
            format!("/profile/{user}?{}", query.join("&"))
        });
    }
    if path == "/badges"
        && let Some(name) = param("name")
    {
        return Some(format!("/badges/{name}"));
    }
    if path == "/profile/integrations/retroachievements" || path == "/profile/integrations/steam" {
        return Some("/settings?tab=integrations".into());
    }
    if path.starts_with("/game/") {
        let mut query: Vec<String> = Vec::new();
        for key in ["title", "reviews", "reviewId"] {
            if let Some(value) = param(key) {
                query.push(format!("{key}={}", url_encode(&value)));
            }
        }
        return Some(if query.is_empty() {
            path
        } else {
            format!("{path}?{}", query.join("&"))
        });
    }
    Some(url)
}

pub(super) fn url_encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
