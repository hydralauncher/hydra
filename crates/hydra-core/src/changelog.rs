//! The "what's new" window's data: the releases the site lists in
//! `changelog/releases.json` (the newest versioned ones, whole), the pick of
//! the one to show, and its reactions and comments through the API
//! (`/changelogs/{slug}/...`), the same ones the site's changelog page shows.

use serde_json::{Value, json};

use crate::api::{ApiError, HydraApi, Options};

/// Top-level comments per page (the site's page size).
pub const COMMENTS_PAGE_SIZE: usize = 20;
/// The longest comment or reply, in characters.
pub const MAX_COMMENT_CHARS: usize = 2000;
/// The reaction kinds, in the order they show.
pub const REACTION_KINDS: [&str; 3] = ["fire", "like", "eyes"];

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// The site's id, also the API's slug ("4.4.1").
    pub id: String,
    pub version: String,
    pub title: String,
    /// ISO 8601.
    pub date: String,
    pub author: Option<String>,
    /// The release's page on the site, in the language it was read in.
    pub url: String,
    pub cover: Option<String>,
    /// Markdown; media paths are relative to the site.
    pub body: String,
}

fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn opt_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The releases in `releases.json`, as listed (newest first). Entries
/// without an id or a version are left out.
pub fn parse_releases(value: &Value) -> Vec<Release> {
    let Some(list) = value.get("releases").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|r| {
            let id = opt_string(r, "id")?;
            let version = opt_string(r, "version")?;
            Some(Release {
                id,
                version,
                title: string(r, "title"),
                date: string(r, "date"),
                author: opt_string(r, "author"),
                url: string(r, "url"),
                cover: opt_string(r, "cover"),
                body: string(r, "body"),
            })
        })
        .collect()
}

/// "4.4.5-beta.1" -> (4, 4, 5): the numbers before any pre-release or build
/// part, missing ones as 0. None when it doesn't start with a number.
pub fn version_core(version: &str) -> Option<(u64, u64, u64)> {
    let core = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

/// The release the window shows: the newest one that isn't newer than the
/// running app (notes published ahead of an update wait for it).
pub fn pick_release<'a>(releases: &'a [Release], app_version: &str) -> Option<&'a Release> {
    let app = version_core(app_version)?;
    releases
        .iter()
        .filter_map(|r| version_core(&r.version).map(|v| (v, r)))
        .filter(|(v, _)| *v <= app)
        .max_by_key(|(v, _)| *v)
        .map(|(_, r)| r)
}

// ---- reactions and comments -----------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Author {
    pub id: String,
    pub display_name: String,
    pub profile_image_url: Option<String>,
    /// A Hydra administrator: the Hydra logo stands in for the avatar.
    pub is_team: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comment {
    pub id: String,
    /// Plain text with newlines.
    pub body: String,
    /// Epoch milliseconds.
    pub created_at: i64,
    pub likes: i64,
    pub author: Author,
    pub reply_count: i64,
    pub replies: Vec<Comment>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommentsPage {
    pub items: Vec<Comment>,
    /// Comments on the release, replies included.
    pub total: i64,
    pub next_cursor: Option<String>,
}

/// The viewer's own state: the reactions they hold and the comments they
/// liked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mine {
    pub reactions: Vec<String>,
    pub liked: Vec<String>,
}

fn int(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_default()
}

fn author(value: Option<&Value>) -> Author {
    let Some(a) = value else {
        return Author::default();
    };
    Author {
        id: string(a, "id"),
        display_name: string(a, "displayName"),
        profile_image_url: opt_string(a, "profileImageUrl"),
        is_team: a.get("isTeam").and_then(Value::as_bool).unwrap_or(false),
    }
}

pub fn parse_comment(value: &Value) -> Comment {
    Comment {
        id: string(value, "id"),
        body: string(value, "body"),
        created_at: int(value, "createdAt"),
        likes: int(value, "likes"),
        author: author(value.get("author")),
        reply_count: int(value, "replyCount"),
        replies: value
            .get("replies")
            .and_then(Value::as_array)
            .map(|list| list.iter().map(parse_comment).collect())
            .unwrap_or_default(),
    }
}

pub fn parse_comments_page(value: &Value) -> CommentsPage {
    CommentsPage {
        items: value
            .get("items")
            .and_then(Value::as_array)
            .map(|list| list.iter().map(parse_comment).collect())
            .unwrap_or_default(),
        total: int(value, "total"),
        next_cursor: opt_string(value, "nextCursor"),
    }
}

/// `{ counts: { fire, like, eyes } }` -> the counts in [`REACTION_KINDS`] order.
pub fn parse_counts(value: &Value) -> [i64; 3] {
    let counts = value.get("counts");
    REACTION_KINDS.map(|kind| {
        counts
            .and_then(|c| c.get(kind))
            .and_then(Value::as_i64)
            .unwrap_or_default()
    })
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn path(slug: &str, rest: &str) -> String {
    format!("/changelogs/{slug}/{rest}")
}

/// The reaction counts (public).
pub fn reactions(api: &HydraApi, slug: &str) -> Result<[i64; 3], ApiError> {
    api.get(&path(slug, "reactions"), &[], Options::public())
        .map(|v| parse_counts(&v))
}

/// A page of top-level comments, most liked first (public).
pub fn comments(
    api: &HydraApi,
    slug: &str,
    cursor: Option<&str>,
) -> Result<CommentsPage, ApiError> {
    let mut query = vec![
        ("sort", "top".to_string()),
        ("take", COMMENTS_PAGE_SIZE.to_string()),
    ];
    if let Some(cursor) = cursor {
        query.push(("cursor", cursor.to_string()));
    }
    api.get(&path(slug, "comments"), &query, Options::public())
        .map(|v| parse_comments_page(&v))
}

/// The signed-in viewer's reactions and likes.
pub fn mine(api: &HydraApi, slug: &str) -> Result<Mine, ApiError> {
    api.get(&path(slug, "me"), &[], Options::default())
        .map(|v| Mine {
            reactions: strings(v.get("reactions")),
            liked: strings(v.get("likedCommentIds")),
        })
}

/// Adds (`on`) or takes back the viewer's `kind` reaction; the new counts.
pub fn react(api: &HydraApi, slug: &str, kind: &str, on: bool) -> Result<[i64; 3], ApiError> {
    let path = path(slug, &format!("reactions/{kind}"));
    let answer = if on {
        api.put(&path, &Value::Null, Options::default())
    } else {
        api.delete(&path, Options::default())
    };
    answer.map(|v| parse_counts(&v))
}

/// Posts a comment, or a reply to the top-level `parent`.
pub fn post_comment(
    api: &HydraApi,
    slug: &str,
    body: &str,
    parent: Option<&str>,
) -> Result<Comment, ApiError> {
    let mut payload = json!({ "body": body });
    if let Some(parent) = parent {
        payload["parentId"] = json!(parent);
    }
    api.post(&path(slug, "comments"), &payload, Options::default())
        .map(|v| parse_comment(&v))
}

/// Likes (`on`) or unlikes a comment; its new like count.
pub fn like_comment(api: &HydraApi, slug: &str, id: &str, on: bool) -> Result<i64, ApiError> {
    let path = path(slug, &format!("comments/{id}/like"));
    let answer = if on {
        api.put(&path, &Value::Null, Options::default())
    } else {
        api.delete(&path, Options::default())
    };
    answer.map(|v| int(&v, "likes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(id: &str, version: &str) -> Release {
        Release {
            id: id.into(),
            version: version.into(),
            title: String::new(),
            date: String::new(),
            author: None,
            url: String::new(),
            cover: None,
            body: String::new(),
        }
    }

    #[test]
    fn version_core_reads_the_numbers() {
        assert_eq!(version_core("4.4.5-beta.1"), Some((4, 4, 5)));
        assert_eq!(version_core("v4.4"), Some((4, 4, 0)));
        assert_eq!(version_core("4.4.1"), Some((4, 4, 1)));
        assert_eq!(version_core("next"), None);
    }

    #[test]
    fn picks_the_newest_release_not_ahead_of_the_app() {
        let list = vec![
            release("4.5.0", "4.5.0"),
            release("4.4.1", "4.4.1"),
            release("4.4.0", "4.4.0"),
        ];
        assert_eq!(pick_release(&list, "4.4.5-beta.1").unwrap().id, "4.4.1");
        assert_eq!(pick_release(&list, "4.5.0").unwrap().id, "4.5.0");
        assert!(pick_release(&list, "4.3.9").is_none());
    }

    #[test]
    fn parses_releases_and_skips_unversioned() {
        let value = json!({ "releases": [
            { "id": "4.4.1", "version": "4.4.1", "title": "T", "date": "2026-11-12T00:00:00.000Z",
              "author": "Serah", "url": "https://hydralauncher.gg/changelog/4.4.1",
              "cover": "https://hydralauncher.gg/media/c.webp", "body": "Hi" },
            { "id": "news", "version": null, "title": "N" }
        ]});
        let list = parse_releases(&value);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].author.as_deref(), Some("Serah"));
        assert_eq!(
            list[0].cover.as_deref(),
            Some("https://hydralauncher.gg/media/c.webp")
        );
    }

    #[test]
    fn parses_a_comments_page() {
        let value = json!({
            "items": [{
                "id": "a", "body": "x\ny", "createdAt": 1762958000000_i64, "likes": 3,
                "author": { "id": "u", "displayName": "D", "profileImageUrl": null, "isTeam": true },
                "replyCount": 1,
                "replies": [{ "id": "b", "body": "r", "createdAt": 1, "likes": 0,
                              "author": { "id": "v", "displayName": "E", "isTeam": false } }]
            }],
            "total": 2,
            "nextCursor": null
        });
        let page = parse_comments_page(&value);
        assert_eq!(page.total, 2);
        assert_eq!(page.next_cursor, None);
        assert!(page.items[0].author.is_team);
        assert_eq!(page.items[0].replies[0].author.display_name, "E");
        assert_eq!(
            parse_counts(&json!({ "counts": { "fire": 2, "eyes": 1 } })),
            [2, 0, 1]
        );
    }
}
