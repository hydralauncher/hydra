//! The game options' "My screenshots" danger zone: deleting a game's
//! published and local screenshots, the published count and the toast keys.
//!
//! Everything goes through a [`Bridge`] (the API and the local screenshot
//! service) so the steps can be tested. Blocking: run it on a worker.

use std::collections::HashSet;

use serde_json::Value;

use super::LocalScreenshot;
use super::feed::{api_error_code, profile_game_screenshots_path, profile_screenshot_path};

/// What a danger zone button deletes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    All,
    Published,
    Local,
}

impl Deletion {
    /// Every deletion, in the buttons' order.
    pub const ALL: [Deletion; 3] = [Deletion::All, Deletion::Published, Deletion::Local];

    /// The button's label key (the `screenshots` namespace).
    pub fn label_key(self) -> &'static str {
        match self {
            Deletion::All => "delete_all_screenshots",
            Deletion::Published => "delete_published_screenshots",
            Deletion::Local => "delete_local_screenshots",
        }
    }
}

pub const LOCAL_DELETION_INCOMPLETE: &str = "screenshots/local-deletion-incomplete";
pub const LOCAL_CLEANUP_FAILED: &str = "screenshots/local-cleanup-failed";
pub const PUBLISHED_CLEANUP_FAILED: &str = "screenshots/published-cleanup-failed";

/// How a deletion went: how many were deleted and, when it failed, why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletionResult {
    pub ok: bool,
    pub deleted: usize,
    /// The API error code, or one of the codes above.
    pub error_code: Option<&'static str>,
    pub error: Option<String>,
}

/// The API and the local screenshot service. Errors are the error messages
/// ([`api_error_code`] reads the code out of them).
pub trait Bridge {
    fn api_get(&self, path: &str, query: &[(&'static str, String)]) -> Result<Value, String>;
    fn api_delete(&self, path: &str) -> Result<Value, String>;
    fn local_screenshots_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<Vec<LocalScreenshot>, String>;
    fn delete_local_screenshots_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<usize, String>;
    fn count_local_screenshot_files(&self, shop: &str, object_id: &str) -> Result<usize, String>;
    fn published_screenshot_ids_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<Vec<String>, String>;
    fn forget_published_screenshots(&self, ids: &[String]) -> Result<usize, String>;
}

/// The game whose screenshots are deleted.
#[derive(Clone, Debug)]
pub struct Target {
    pub shop: String,
    pub object_id: String,
    pub is_signed_in: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Server,
    LocalCleanup,
    PublishedCleanup,
}

/// A plain error, or a partial one (some were deleted already).
#[derive(Debug)]
enum Fail {
    Plain(String),
    Partial {
        deleted: usize,
        reason: String,
        stage: Stage,
    },
}

type Step<T> = Result<T, Fail>;

/// Runs a step after `deleted` screenshots are gone: a plain error becomes a
/// partial one at `stage`.
fn continue_after<T>(deleted: usize, stage: Stage, step: impl FnOnce() -> Step<T>) -> Step<T> {
    step().map_err(|error| match error {
        Fail::Plain(reason) => Fail::Partial {
            deleted,
            reason,
            stage,
        },
        partial => partial,
    })
}

fn plain<T>(result: Result<T, String>) -> Step<T> {
    result.map_err(Fail::Plain)
}

struct Context<'a> {
    target: &'a Target,
    bridge: &'a dyn Bridge,
}

impl Context<'_> {
    fn shop(&self) -> &str {
        &self.target.shop
    }

    fn object_id(&self) -> &str {
        &self.target.object_id
    }

    fn published_ids(&self) -> Result<Vec<String>, String> {
        self.bridge
            .published_screenshot_ids_for_game(self.shop(), self.object_id())
    }

    fn forget(&self, ids: &[String]) -> Result<(), String> {
        if !ids.is_empty() {
            self.bridge.forget_published_screenshots(ids)?;
        }
        Ok(())
    }

    /// Deletes one published screenshot: gone already is not deleted, not a
    /// failure.
    fn delete_one(&self, id: &str) -> Result<bool, String> {
        match self.bridge.api_delete(&profile_screenshot_path(id)) {
            Ok(_) => Ok(true),
            Err(error) if api_error_code(&error) == Some("screenshots/not-found") => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Deletes each screenshot in turn: (settled ids, deleted, failure).
    fn delete_each(&self, ids: &[String]) -> (Vec<String>, usize, Option<String>) {
        let mut settled = Vec::new();
        let mut deleted = 0;
        for id in ids {
            match self.delete_one(id) {
                Ok(true) => deleted += 1,
                Ok(false) => {}
                Err(error) => return (settled, deleted, Some(error)),
            }
            settled.push(id.clone());
        }
        (settled, deleted, None)
    }

    fn delete_by_game(&self) -> Result<usize, String> {
        let (path, query) = profile_game_screenshots_path(self.shop(), self.object_id());
        let response = self.bridge.api_delete(&with_query(&path, &query))?;
        Ok(response.get("deleted").and_then(Value::as_u64).unwrap_or(0) as usize)
    }

    /// Deletes on the server: one call per game. The older screenshots of a
    /// custom game do not say which game they are of there, so the ones this
    /// computer knows go one by one first.
    fn delete_on_server(&self, ids: &[String]) -> Step<usize> {
        if self.shop() != "custom" {
            return plain(self.delete_by_game());
        }
        let (settled, deleted, failure) = self.delete_each(ids);
        if let Some(reason) = failure {
            let _ = self.forget(&settled);
            return Err(Fail::Partial {
                deleted,
                reason,
                stage: Stage::Server,
            });
        }
        if !self.has_account_id() {
            return Ok(deleted);
        }
        let others = self.delete_by_game().map_err(|reason| {
            let _ = self.forget(&settled);
            Fail::Partial {
                deleted,
                reason,
                stage: Stage::Server,
            }
        })?;
        Ok(deleted + others)
    }

    fn has_account_id(&self) -> bool {
        uuid::Uuid::parse_str(self.object_id()).is_ok()
    }

    /// Deletes the local files: (deleted, expected, complete).
    fn delete_local_files(&self) -> Result<(usize, usize, bool), String> {
        let expected = self
            .bridge
            .count_local_screenshot_files(self.shop(), self.object_id())?;
        let deleted = self
            .bridge
            .delete_local_screenshots_for_game(self.shop(), self.object_id())?;
        Ok((deleted, expected, deleted >= expected))
    }

    /// Deletes the screenshots published while the deletion ran.
    fn delete_late(&self, known: &[String], deleted: usize) -> Step<usize> {
        let published = continue_after(deleted, Stage::PublishedCleanup, || {
            plain(self.published_ids())
        })?;
        let late: Vec<String> = published
            .into_iter()
            .filter(|id| !known.contains(id))
            .collect();
        let (settled, late_deleted, failure) = self.delete_each(&late);
        let mut forgotten: Vec<String> = known.to_vec();
        forgotten.extend(settled);
        let total = deleted + late_deleted;
        if let Some(reason) = failure {
            let _ = self.forget(&forgotten);
            return Err(Fail::Partial {
                deleted: total,
                reason,
                stage: Stage::Server,
            });
        }
        continue_after(total, Stage::PublishedCleanup, || {
            plain(self.forget(&forgotten))
        })?;
        Ok(late_deleted)
    }

    fn delete_published(&self) -> Step<usize> {
        let ids = plain(self.published_ids())?;
        let deleted = self.delete_on_server(&ids)?;
        let late = self.delete_late(&ids, deleted)?;
        Ok(deleted + late)
    }

    /// Deletes the published and local screenshots: (deleted, complete).
    fn delete_all(&self) -> Step<(usize, bool)> {
        let screenshots = plain(
            self.bridge
                .local_screenshots_for_game(self.shop(), self.object_id()),
        )?;
        let pending_before = screenshots.iter().filter(|s| is_unsent_file(s)).count();
        let published_ids = plain(self.published_ids())?;
        let known: Vec<String> = if self.shop() == "custom" {
            let mut ids = published_ids;
            for id in screenshots.iter().filter_map(|s| {
                s.pending_complete_screenshot_id
                    .as_deref()
                    .filter(|id| !id.is_empty())
            }) {
                if !ids.iter().any(|known| known == id) {
                    ids.push(id.to_string());
                }
            }
            ids
        } else {
            published_ids
        };
        let published = self.delete_on_server(&known)?;
        let (local_deleted, expected, complete) =
            continue_after(published, Stage::LocalCleanup, || {
                self.delete_local_files().map_err(|error| {
                    let _ = self.forget(&known);
                    Fail::Plain(error)
                })
            })?;
        let published_copies = expected.saturating_sub(pending_before);
        let unsent_deleted = local_deleted.saturating_sub(published_copies);
        let deleted = published + unsent_deleted;
        let late = self.delete_late(&known, deleted)?;
        Ok((deleted + late, complete))
    }
}

/// Not uploaded, and not completed on the server either.
fn is_unsent_file(s: &LocalScreenshot) -> bool {
    s.state != super::local::state::UPLOADED
        && s.pending_complete_screenshot_id
            .as_deref()
            .is_none_or(str::is_empty)
}

/// The path with its form-encoded query; empty values left out.
fn with_query(path: &str, query: &[(&'static str, String)]) -> String {
    let pairs: Vec<_> = query.iter().filter(|(_, v)| !v.is_empty()).collect();
    if pairs.is_empty() {
        return path.to_string();
    }
    match reqwest::Url::parse_with_params(
        &format!("http://q{path}"),
        pairs.iter().map(|(k, v)| (*k, v.as_str())),
    ) {
        Ok(url) => format!("{}?{}", url.path(), url.query().unwrap_or_default()),
        Err(_) => path.to_string(),
    }
}

fn run(deletion: Deletion, context: &Context) -> Step<(usize, bool)> {
    let signed_in = context.target.is_signed_in;
    if deletion == Deletion::Local || (deletion == Deletion::All && !signed_in) {
        let (deleted, _, complete) = plain(context.delete_local_files())?;
        return Ok((deleted, complete));
    }
    if deletion == Deletion::Published {
        if !signed_in {
            return Ok((0, true));
        }
        return Ok((context.delete_published()?, true));
    }
    context.delete_all()
}

/// Runs a deletion and reports how it went.
pub fn delete_my_game_screenshots(
    deletion: Deletion,
    target: &Target,
    bridge: &dyn Bridge,
) -> DeletionResult {
    let context = Context { target, bridge };
    match run(deletion, &context) {
        Ok((deleted, true)) => DeletionResult {
            ok: true,
            deleted,
            error_code: None,
            error: None,
        },
        Ok((deleted, false)) => DeletionResult {
            ok: false,
            deleted,
            error_code: Some(LOCAL_DELETION_INCOMPLETE),
            error: None,
        },
        Err(Fail::Plain(error)) => DeletionResult {
            ok: false,
            deleted: 0,
            error_code: api_error_code(&error),
            error: Some(error),
        },
        Err(Fail::Partial {
            deleted,
            reason,
            stage,
        }) => DeletionResult {
            ok: false,
            deleted,
            error_code: match stage {
                Stage::LocalCleanup => Some(LOCAL_CLEANUP_FAILED),
                Stage::PublishedCleanup => Some(PUBLISHED_CLEANUP_FAILED),
                Stage::Server => api_error_code(&reason),
            },
            error: Some(reason),
        },
    }
}

/// How many screenshots of the game this user published (0 signed out).
pub fn count_published(
    shop: &str,
    object_id: &str,
    user_id: Option<&str>,
    bridge: &dyn Bridge,
) -> Result<usize, String> {
    let Some(user_id) = user_id else {
        return Ok(0);
    };
    // the older screenshots of a custom game are only known here
    let known = if shop == "custom" {
        let known = bridge.published_screenshot_ids_for_game(shop, object_id)?;
        if uuid::Uuid::parse_str(object_id).is_err() {
            return Ok(known.len());
        }
        known
    } else {
        Vec::new()
    };
    count_with_known(known.into_iter().collect(), |cursor, take| {
        let (path, query) = super::feed::user_screenshots_path(
            user_id,
            cursor,
            take,
            "recent",
            Some(shop),
            Some(object_id),
        );
        bridge.api_get(&path, &query)
    })
}

/// The server's total and the `known` ids that its pages, asked with a cursor
/// and a size, do not list.
fn count_with_known(
    mut known: HashSet<String>,
    page: impl Fn(Option<&str>, usize) -> Result<Value, String>,
) -> Result<usize, String> {
    let take = if known.is_empty() {
        1
    } else {
        super::feed::PAGE_SIZE
    };
    let items = |response: &Value| {
        response
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut response = page(None, take)?;
    let total = response
        .get("total")
        .and_then(Value::as_u64)
        .map_or_else(|| items(&response).len(), |total| total as usize);
    for _ in 0..total.div_ceil(take) {
        for item in items(&response) {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                known.remove(id);
            }
        }
        let next = response.get("nextCursor").and_then(Value::as_str);
        let (false, Some(cursor)) = (known.is_empty(), next) else {
            break;
        };
        response = page(Some(cursor), take)?;
    }
    Ok(total + known.len())
}

/// The sorted ids of this game's uploaded copies, as one key.
pub fn published_copies_key(
    screenshots: &[LocalScreenshot],
    shop: &str,
    object_id: &str,
) -> String {
    let mut ids: Vec<&str> = screenshots
        .iter()
        .filter(|s| s.state == super::local::state::UPLOADED && s.matches_game(shop, object_id))
        .filter_map(|s| s.screenshot_id.as_deref().filter(|id| !id.is_empty()))
        .collect();
    ids.sort_unstable();
    ids.join(",")
}

pub fn has_something_to_delete(deletion: Deletion, local: usize, published: usize) -> bool {
    match deletion {
        Deletion::Published => published > 0,
        Deletion::Local => local > 0,
        Deletion::All => published + local > 0,
    }
}

/// The toast key for a failed deletion (the `screenshots` namespace).
pub fn error_key(deletion: Deletion, error_code: Option<&str>, deleted: usize) -> &'static str {
    if error_code == Some(LOCAL_DELETION_INCOMPLETE) {
        return "delete_screenshots_incomplete";
    }
    if deletion == Deletion::Local {
        return "delete_screenshots_failed";
    }
    let cleanup = match error_code {
        Some(LOCAL_CLEANUP_FAILED) => Some("delete_screenshots_local_cleanup_failed"),
        Some(PUBLISHED_CLEANUP_FAILED) => Some("delete_screenshots_published_cleanup_failed"),
        _ => None,
    };
    if let Some(key) = cleanup {
        return if deleted > 0 {
            key
        } else {
            "delete_screenshots_failed"
        };
    }
    if deleted > 0 {
        return "delete_screenshots_partial";
    }
    if error_code == Some("screenshots/game-deletion-rate-limited") {
        "delete_screenshots_rate_limited_kept"
    } else {
        "delete_screenshots_failed_kept"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn known(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn screenshots_only_known_here_add_to_the_servers() {
        let page = |cursor: Option<&str>, _: usize| {
            Ok(match cursor {
                None => json!({ "items": [{ "id": "new" }], "total": 25, "nextCursor": "2" }),
                Some(_) => json!({ "items": [{ "id": "shared" }], "nextCursor": null }),
            })
        };
        assert_eq!(count_with_known(known(&[]), page), Ok(25));
        assert_eq!(count_with_known(known(&["old", "shared"]), page), Ok(26));
        assert_eq!(count_with_known(known(&["new"]), page), Ok(25));
        let nothing = |_: Option<&str>, _: usize| Ok(json!({ "items": [], "total": 0 }));
        assert_eq!(count_with_known(known(&["old"]), nothing), Ok(1));
    }
}
