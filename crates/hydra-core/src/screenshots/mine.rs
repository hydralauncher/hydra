//! The game page's "My screenshots": local (not uploaded yet) screenshots
//! merged with the uploaded ones, and the box's loading status.

use super::LocalScreenshot;

/// Pending: not uploaded and not deleted.
pub fn is_pending(screenshot: &LocalScreenshot) -> bool {
    !matches!(screenshot.state.as_str(), "uploaded" | "deleted")
}

/// The game title to show: a custom game's own title when it has one.
pub fn local_title(screenshot: &LocalScreenshot) -> &str {
    match &screenshot.custom_game_title {
        Some(title) if screenshot.shop == "custom" && !title.is_empty() => title,
        _ => &screenshot.game_title,
    }
}

/// This game's pending screenshots, newest first.
pub fn pending_for_game(
    screenshots: &[LocalScreenshot],
    shop: &str,
    object_id: &str,
) -> Vec<LocalScreenshot> {
    let mut pending: Vec<LocalScreenshot> = screenshots
        .iter()
        .filter(|s| s.shop == shop && s.object_id.as_deref() == Some(object_id) && is_pending(s))
        .cloned()
        .collect();
    pending.sort_by(|a, b| b.captured_at.cmp(&a.captured_at));
    pending
}

/// With more uploads to load, only the local ones at least as new as the
/// oldest loaded upload.
pub fn within_loaded_uploads(
    pending: Vec<LocalScreenshot>,
    oldest_loaded_upload: Option<i64>,
    has_more_uploads: bool,
) -> Vec<LocalScreenshot> {
    match oldest_loaded_upload {
        Some(oldest) if has_more_uploads => pending
            .into_iter()
            .filter(|s| s.captured_at >= oldest)
            .collect(),
        _ => pending,
    }
}

/// One entry of [`merge`]: an index into the local or the uploaded list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MineItem {
    Local(usize),
    Uploaded(usize),
}

/// "top" keeps local ones first, then the server's order; "recent" sorts
/// everything by capture time, newest first (stable, local first on ties).
pub fn merge(local_captured: &[i64], uploaded_captured: &[i64], sort: &str) -> Vec<MineItem> {
    let mut items: Vec<(MineItem, i64)> = local_captured
        .iter()
        .enumerate()
        .map(|(i, t)| (MineItem::Local(i), *t))
        .chain(
            uploaded_captured
                .iter()
                .enumerate()
                .map(|(i, t)| (MineItem::Uploaded(i), *t)),
        )
        .collect();
    if sort != "top" {
        items.sort_by(|a, b| b.1.cmp(&a.1));
    }
    items.into_iter().map(|(item, _)| item).collect()
}

/// The "My screenshots" box's loading status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Failed,
    Partial,
    Ready,
}

/// Failed when every enabled list failed, Partial when one failed and the
/// other loaded, Ready when both loaded, else Loading.
pub fn status(
    local_loaded: bool,
    local_failed: bool,
    published_enabled: bool,
    published_loaded: bool,
    published_failed: bool,
) -> Status {
    let published_failed = published_enabled && published_failed;
    let published_ready = !published_enabled || (published_loaded && !published_failed);
    let local_ready = local_loaded && !local_failed;
    if local_failed && (!published_enabled || published_failed) {
        return Status::Failed;
    }
    if local_failed {
        return if published_ready {
            Status::Partial
        } else {
            Status::Loading
        };
    }
    if published_failed {
        return if local_ready {
            Status::Partial
        } else {
            Status::Loading
        };
    }
    if local_ready && published_ready {
        Status::Ready
    } else {
        Status::Loading
    }
}
