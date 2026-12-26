//! What the desktop page and Big Picture share about notifications: the
//! content per type, visibility, order and paging, and the click targets.

use std::collections::HashSet;

use serde_json::Value;

use crate::services::notification_store::Page;

fn t_s(key: &str) -> String {
    crate::app::i18n().t(key)
}

fn tr_with_s(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> String {
    crate::app::i18n().t_with(key, args)
}

pub(crate) fn text(v: &Value, key: &str) -> String {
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

pub(crate) fn id_of(v: &Value) -> String {
    text(v, "id")
}

pub(crate) fn is_read(v: &Value) -> bool {
    v.get("isRead").and_then(Value::as_bool) == Some(true)
}

/// Whether an API notification shows: the leaderboard and screenshot types
/// are feature-gated.
pub(crate) fn visible(n: &Value) -> bool {
    let enabled = |name| {
        crate::services::notification_store::sampled_feature()
            .unwrap_or_else(|| crate::services::features::enabled(name))
    };
    let kind = text(n, "type");
    if kind == "LEADERBOARD_RANK_CHANGED" || kind == "LEADERBOARD_MISSING_PHOTO" {
        return enabled("GLOBAL_LEADERBOARDS");
    }
    if !kind.starts_with("SCREENSHOT_") {
        return true;
    }
    enabled("SCREENSHOTS") && (kind == "SCREENSHOT_LIKE" || enabled("SCREENSHOT_COMMENTS"))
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

const UNKNOWN_GLYPH: &str = "hydra";

pub(crate) struct Content {
    pub title: String,
    pub description: String,
    pub glyph: &'static str,
    pub amber: bool,
}

impl Content {
    /// A type this version of Hydra doesn't know.
    pub fn unknown(&self) -> bool {
        self.glyph == UNKNOWN_GLYPH
    }
}

pub(crate) fn content(n: &Value, local: bool, badges: &[Value]) -> Content {
    if local {
        let glyph = match text(n, "type").as_str() {
            "EXTRACTION_COMPLETE" | "EXTRACTION_FAILED" => "package",
            "UPDATE_AVAILABLE" | "SCAN_GAMES_COMPLETE" => "sync",
            "ACHIEVEMENT_UNLOCKED" => "trophy",
            _ => "download",
        };
        return Content {
            title: text(n, "title"),
            description: text(n, "description"),
            glyph,
            amber: false,
        };
    }
    let (title, description, glyph, amber) = match leaderboard_text(n) {
        Some((title, description, _)) => (title, description, "trophy", false),
        None => api_content(n, badges),
    };
    Content {
        title,
        description,
        glyph,
        amber,
    }
}

/// Friend requests stay until they are answered, on the server too.
pub(crate) fn stays_until_answered(n: &Value) -> bool {
    n.get("priority").and_then(Value::as_i64) == Some(1)
}

fn created_at(n: &Value) -> i64 {
    hydra_core::library::parse_iso_millis(&text(n, "createdAt")).unwrap_or(0)
}

/// Every notification under its key (`api:<id>` or `local:<id>`): the
/// friend requests first, then the rest, newest first.
pub(crate) fn merge<'a>(
    api: impl Iterator<Item = &'a Value>,
    local: impl Iterator<Item = &'a Value>,
) -> Vec<(String, Value)> {
    let api = api.map(|n| (format!("api:{}", id_of(n)), n.clone()));
    let (mut all, mut rest): (Vec<_>, Vec<_>) = api.partition(|(_, n)| stays_until_answered(n));
    rest.extend(local.map(|n| (format!("local:{}", id_of(n)), n.clone())));
    rest.sort_by_key(|(_, n)| std::cmp::Reverse(created_at(n)));
    all.extend(rest);
    all
}

/// The account's notifications loaded so far, page by page.
#[derive(Default)]
pub(crate) struct ApiRows {
    pub rows: Vec<Value>,
    pub has_more: bool,
    /// Rows left the server's list while a page was on its way: the page may
    /// skip as many.
    moved: bool,
}

impl ApiRows {
    /// The list from its start. False when the page has to be asked for again.
    pub fn replace(&mut self, page: Page) -> bool {
        if self.moved {
            return false;
        }
        self.rows = page.rows;
        self.has_more = page.has_more;
        true
    }

    /// Call it before asking for a page: where the next one starts. The rows dismissed or read here have left
    /// the server's list too, so a page counted from the server's last answer
    /// would skip some.
    pub fn next_skip(&mut self, unread_only: bool) -> usize {
        self.moved = false;
        self.rows
            .iter()
            .filter(|n| !unread_only || !is_read(n))
            .count()
    }

    /// False when the page has to be asked for again.
    pub fn append(&mut self, page: Page) -> bool {
        if self.moved {
            return false;
        }
        self.has_more = page.has_more;
        for row in page.rows {
            if !self.rows.iter().any(|held| id_of(held) == id_of(&row)) {
                self.rows.push(row);
            }
        }
        true
    }

    /// Whether the row was unread.
    pub fn mark_read(&mut self, id: &str) -> bool {
        let Some(row) = self.rows.iter_mut().find(|n| id_of(n) == id) else {
            return false;
        };
        let unread = !is_read(row);
        set_read(row);
        self.moved = true;
        unread
    }

    pub fn mark_all_read(&mut self) {
        self.rows.iter_mut().for_each(set_read);
        self.moved = true;
    }

    /// Takes a refused [`ApiRows::mark_all_read`] back.
    pub fn mark_unread(&mut self, ids: &HashSet<String>) {
        for row in self.rows.iter_mut().filter(|n| ids.contains(&id_of(n))) {
            if let Some(map) = row.as_object_mut() {
                map.insert("isRead".into(), false.into());
            }
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<(usize, Value)> {
        let at = self.rows.iter().position(|n| id_of(n) == id)?;
        self.moved = true;
        Some((at, self.rows.remove(at)))
    }

    /// Puts a row back that the server kept.
    pub fn put_back(&mut self, at: usize, row: Value) {
        if !self.rows.iter().any(|held| id_of(held) == id_of(&row)) {
            self.rows.insert(at.min(self.rows.len()), row);
        }
    }

    pub fn clear(&mut self) {
        self.rows.retain(stays_until_answered);
        self.has_more = false;
        self.moved = true;
    }

    /// The local notifications that belong between the loaded rows: an older
    /// one waits, or it would move away from the rows still to come.
    pub fn among_loaded(&self, local: &Value) -> bool {
        if !self.has_more {
            return true;
        }
        self.rows
            .iter()
            .filter(|n| !stays_until_answered(n))
            .map(created_at)
            .min()
            .is_some_and(|oldest| created_at(local) >= oldest)
    }
}

pub(crate) fn set_read(n: &mut Value) {
    if let Some(map) = n.as_object_mut() {
        map.insert("isRead".into(), true.into());
    }
}

/// The page a notification opens. `me` is the signed-in user.
pub(crate) fn destination(n: &Value, local: bool, me: Option<&str>) -> Option<String> {
    let own_url = || Some(text(n, "url")).filter(|url| !url.is_empty());
    if local {
        return own_url();
    }
    if text(n, "type") == "LEADERBOARD_MISSING_PHOTO" {
        return me.map(|me| format!("/profile/{me}?edit=profile"));
    }
    if leaderboard_text(n).is_some() {
        return own_url();
    }
    let target = target(n)?;
    // the badges page of old versions: they are on the profile now
    if target.split(['/', '?']).nth(1) == Some("badges") {
        return me.map(|me| format!("/profile/{me}"));
    }
    Some(target)
}

/// An API notification's title, description, icon and amber flag.
fn api_content(n: &Value, badges: &[Value]) -> (String, String, &'static str, bool) {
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
        _ => (
            tw("notification", &[]),
            tw("unknown_description", &[]),
            UNKNOWN_GLYPH,
            false,
        ),
    }
}

/// The notification's click target: the URL's target, plus the souvenir or
/// screenshot to open.
fn target(n: &Value) -> Option<String> {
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

fn with_query(path: &str, params: &[(String, String)]) -> String {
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
fn url_target(n: &Value) -> Option<String> {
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

fn url_encode(value: &str) -> String {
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(id: &str, priority: i64, created_at: &str) -> Value {
        json!({ "id": id, "priority": priority, "createdAt": created_at, "isRead": false })
    }

    fn day(day: u32) -> String {
        format!("2026-12-{day:02}T10:00:00.000Z")
    }

    fn page(ids: &[&str], has_more: bool) -> Page {
        Page {
            rows: ids.iter().map(|id| row(id, 0, &day(10))).collect(),
            has_more,
        }
    }

    fn ids(rows: &ApiRows) -> Vec<String> {
        rows.rows.iter().map(id_of).collect()
    }

    fn loaded(ids: &[&str]) -> ApiRows {
        let mut rows = ApiRows::default();
        assert!(rows.replace(page(ids, true)));
        rows
    }

    #[test]
    fn friend_requests_come_first_then_the_newest() {
        let api = [
            row("old", 0, &day(1)),
            row("request", 1, &day(2)),
            row("new", 0, &day(20)),
        ];
        let local = [row("mine", 0, &day(10))];
        let keys: Vec<String> = merge(api.iter(), local.iter())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["api:request", "api:new", "local:mine", "api:old"]);
    }

    #[test]
    fn a_dismissed_row_does_not_make_the_next_page_skip_one() {
        let mut rows = loaded(&["a", "b", "c"]);
        rows.remove("a");
        assert_eq!(rows.next_skip(false), 2);
        assert!(rows.append(page(&["c", "d"], false)));
        assert_eq!(ids(&rows), ["b", "c", "d"]);
        assert!(!rows.has_more);
    }

    #[test]
    fn a_row_read_here_leaves_the_unread_filter() {
        let mut rows = loaded(&["a", "b", "c"]);
        assert!(rows.mark_read("b"));
        assert!(!rows.mark_read("b"));
        assert_eq!(rows.next_skip(true), 2);
        assert_eq!(rows.next_skip(false), 3);
    }

    #[test]
    fn a_page_asked_before_a_dismissal_is_asked_again() {
        let mut rows = loaded(&["a", "b"]);
        rows.next_skip(false);
        rows.remove("a");
        assert!(!rows.append(page(&["d"], false)));
        assert_eq!(rows.next_skip(false), 1);
        assert!(rows.append(page(&["c", "d"], false)));
        assert_eq!(ids(&rows), ["b", "c", "d"]);
    }

    #[test]
    fn a_failed_dismissal_puts_the_row_back_once() {
        let mut rows = loaded(&["a", "b", "c"]);
        let (at, row) = rows.remove("b").unwrap();
        rows.put_back(at, row.clone());
        rows.put_back(at, row);
        assert_eq!(ids(&rows), ["a", "b", "c"]);
        assert!(rows.remove("gone").is_none());
    }

    #[test]
    fn clearing_keeps_the_friend_requests() {
        let mut rows = loaded(&["a", "b"]);
        rows.rows.insert(0, row("request", 1, &day(1)));
        rows.clear();
        assert_eq!(ids(&rows), ["request"]);
        assert!(!rows.has_more);
    }

    #[test]
    fn an_older_local_row_waits_for_the_pages_before_it() {
        let mut rows = loaded(&["a"]);
        rows.rows.insert(0, row("request", 1, &day(1)));
        assert!(rows.among_loaded(&row("newer", 0, &day(11))));
        assert!(!rows.among_loaded(&row("older", 0, &day(9))));
        rows.has_more = false;
        assert!(rows.among_loaded(&row("older", 0, &day(9))));
    }

    #[test]
    fn old_badge_links_open_the_own_profile() {
        for url in ["/badges", "/badges?name=early-adopter", "/badges/early"] {
            let n = json!({ "type": "BADGE_RECEIVED", "url": url });
            assert_eq!(
                destination(&n, false, Some("me")).as_deref(),
                Some("/profile/me")
            );
            assert_eq!(destination(&n, false, None), None);
        }
    }

    #[test]
    fn links_lead_to_the_page_and_its_part() {
        let review = json!({
            "type": "REVIEW_UPVOTE",
            "url": "/game/steam/1?title=A%20B&reviews=true",
        });
        assert_eq!(
            destination(&review, false, None).as_deref(),
            Some("/game/steam/1?title=A%20B&reviews=true")
        );
        let comment = json!({
            "type": "SCREENSHOT_COMMENT",
            "variables": { "ownerId": "owner", "screenshotId": "shot" },
        });
        assert_eq!(
            destination(&comment, false, None).as_deref(),
            Some("/profile/owner?tab=screenshots&screenshot=shot")
        );
        let photo = json!({ "type": "LEADERBOARD_MISSING_PHOTO" });
        assert_eq!(
            destination(&photo, false, Some("me")).as_deref(),
            Some("/profile/me?edit=profile")
        );
        let local = json!({ "type": "SCAN_GAMES_COMPLETE", "url": "/library" });
        assert_eq!(destination(&local, true, None).as_deref(), Some("/library"));
    }
}
