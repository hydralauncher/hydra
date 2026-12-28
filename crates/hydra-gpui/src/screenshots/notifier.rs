//! Also an in-app error toast for each upload that failed or was blocked by
//! moderation.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::local::state;
use hydra_core::screenshots::preferences::{moderation_reason_key, upload_error_key};
use hydra_i18n::Arg;

use super::Service;
use crate::notices::{Kind, Notice};

const GROUP: &str = "uploads";

struct Batch {
    owner: String,
    client_ids: HashSet<String>,
    reported: (usize, usize),
}

static BATCH: Mutex<Option<Batch>> = Mutex::new(None);
static USER_UPLOADS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The user started this upload.
pub fn mark_user_upload(client_id: &str) {
    USER_UPLOADS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(client_id.to_string());
}

fn push_notice(owner: String, mut notice: Notice, cx: &mut gpui::App) {
    notice.group = Some(GROUP.into());
    notice.on_click = Some(crate::services::announce::open_page(format!(
        "/profile/{owner}?tab=screenshots"
    )));
    crate::notices::push(notice, cx);
}

fn notify_progress(owner: String, done: usize, total: usize) {
    crate::ui_thread::invoke(move |cx| {
        let mut notice = Notice::new(
            Kind::Uploading,
            super::tr("screenshots_capture.uploading_title"),
            super::tr_with(
                "notices.uploads_progress",
                &[
                    ("done", Arg::Number(done as f64)),
                    ("total", Arg::Number(total as f64)),
                ],
            ),
        );
        notice.percent = Some((done * 100 / total.max(1)) as u32);
        push_notice(owner, notice, cx);
    });
}

fn notify_count(
    owner: String,
    kind: Kind,
    title_key: &'static str,
    body_key: &'static str,
    count: usize,
) {
    crate::ui_thread::invoke(move |cx| {
        let Some(i18n) = super::i18n() else {
            return;
        };
        let title = i18n.t(&format!("screenshots_capture.{title_key}"));
        let body = i18n.t_count(
            &format!("screenshots_capture.{body_key}"),
            count as f64,
            &[("count", Arg::Number(count as f64))],
        );
        push_notice(owner, Notice::new(kind, title, body), cx);
    });
}

fn is_active(state: Option<&str>) -> bool {
    matches!(state, Some(state::QUEUED | state::UPLOADING))
}

/// The uploads changed: notify or summarize (worker threads).
pub fn refresh(service: &Service) {
    let owner = service.owner_id();
    // asks the UI thread: before taking the lock
    let watched = super::is_main_window_watched();
    let mut batch = BATCH.lock().unwrap_or_else(|e| e.into_inner());
    if batch
        .as_ref()
        .is_some_and(|b| Some(&b.owner) != owner.as_ref())
    {
        // another owner: the batch ends
        *batch = None;
    }
    let Some(owner) = owner else { return };

    let screenshots = service.store.list();
    let states: HashMap<&str, &str> = screenshots
        .iter()
        .map(|s| (s.client_id.as_str(), s.state.as_str()))
        .collect();
    let mut user_uploads = USER_UPLOADS.lock().unwrap_or_else(|e| e.into_inner());
    let user_uploads = user_uploads.get_or_insert_with(HashSet::new);
    let unattended: Vec<String> = screenshots
        .iter()
        .filter(|s| {
            user_uploads.contains(&s.client_id)
                && s.owner_id.as_deref() == Some(owner.as_str())
                && s.is_active_upload()
                && !watched
        })
        .map(|s| s.client_id.clone())
        .collect();

    // forget the user's uploads that are done and not in the batch
    user_uploads.retain(|id| {
        is_active(states.get(id.as_str()).copied())
            || batch.as_ref().is_some_and(|b| b.client_ids.contains(id))
    });

    if batch.is_none() {
        if unattended.is_empty() {
            return;
        }
        *batch = Some(Batch {
            owner: owner.clone(),
            client_ids: HashSet::new(),
            reported: (0, 0),
        });
    }
    let Some(current) = batch.as_mut() else {
        return;
    };
    current.client_ids.extend(unattended);

    // the summary once the whole batch settled
    let settled: Vec<&str> = current
        .client_ids
        .iter()
        .map(|id| states.get(id.as_str()).copied().unwrap_or(state::DELETED))
        .collect();
    let total = settled.len();
    let done = settled.iter().filter(|s| !is_active(Some(s))).count();
    if done < total {
        if current.reported != (done, total) {
            current.reported = (done, total);
            notify_progress(owner, done, total);
        }
        return;
    }
    let uploaded = settled.iter().filter(|s| **s == state::UPLOADED).count();
    let failed = settled.iter().filter(|s| **s == state::FAILED).count();
    for id in &current.client_ids {
        user_uploads.remove(id);
    }
    *batch = None;
    if failed > 0 {
        notify_count(
            owner,
            Kind::UploadFailed,
            "upload_failed_title",
            "upload_failed_body",
            failed,
        );
    } else if uploaded > 0 {
        notify_count(
            owner,
            Kind::Uploaded,
            "uploaded_title",
            "uploaded_body",
            uploaded,
        );
    }
}

/// Big Picture's failure toast for one problem:
/// `screenshots_review_upload_failed` / `_blocked` over the screenshot's
/// status detail (the same upload error or moderation text as the main
/// window's), with the settings visual.
fn big_picture_failure_toast(screenshot: &LocalScreenshot, cx: &mut gpui::App) {
    let failed = screenshot.state == state::FAILED;
    let title = super::tr(if failed {
        "big_picture.screenshots_review_upload_failed"
    } else {
        "big_picture.screenshots_review_upload_blocked"
    });
    let message = if failed {
        super::tr(&format!(
            "screenshots_capture.{}",
            upload_error_key(screenshot.last_error.as_deref())
        ))
    } else {
        super::tr(&format!(
            "screenshots_moderation.{}",
            moderation_reason_key(screenshot.moderation_reason.as_deref())
        ))
    };
    crate::big_picture::components::toast::show_error(
        title,
        hydra_bp_data::toast::ToastOptions {
            message: Some(message),
            fallback_visual: Some(hydra_bp_data::toast::FallbackVisual::Settings),
            ..Default::default()
        },
        cx,
    );
}

// ---- the failure toast (UI thread) --------------------------------------------

thread_local! {
    /// the screenshots seen uploading
    static ACTIVE_IDS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// The tracker: screenshots that were uploading and ended failed or blocked.
fn track(screenshots: &[LocalScreenshot]) -> Vec<LocalScreenshot> {
    ACTIVE_IDS.with(|active| {
        let mut active = active.borrow_mut();
        let mut problems = Vec::new();
        for screenshot in screenshots {
            if screenshot.is_active_upload() {
                active.insert(screenshot.client_id.clone());
                continue;
            }
            let awaiting_moderation = screenshot.state == state::UPLOADED
                && matches!(
                    screenshot.moderation_status.as_deref(),
                    None | Some("PENDING")
                );
            if awaiting_moderation {
                continue;
            }
            let problem = screenshot.state == state::FAILED
                || (screenshot.state == state::UPLOADED
                    && screenshot.moderation_status.as_deref() == Some("BLOCKED"));
            if active.remove(&screenshot.client_id) && problem {
                problems.push(screenshot.clone());
            }
        }
        problems
    })
}

/// The local screenshots changed: the failure toasts.
pub fn on_screenshots_changed(screenshots: &[LocalScreenshot], cx: &mut gpui::App) {
    if !crate::services::features::enabled("SCREENSHOTS") {
        return;
    }
    let problems = track(screenshots);
    // Big Picture's failure toast (its window on screen): the review texts,
    // the settings visual
    if crate::big_picture::root().is_some() {
        for screenshot in &problems {
            big_picture_failure_toast(screenshot, cx);
        }
    }
    if !super::main_window_visible(cx) {
        return;
    }
    for screenshot in problems {
        let (title, message) = if screenshot.state == state::FAILED {
            (
                super::tr("screenshots_capture.upload_failed"),
                super::tr(&format!(
                    "screenshots_capture.{}",
                    upload_error_key(screenshot.last_error.as_deref())
                )),
            )
        } else {
            (
                super::tr("screenshots_capture.upload_blocked"),
                super::tr(&format!(
                    "screenshots_moderation.{}",
                    moderation_reason_key(screenshot.moderation_reason.as_deref())
                )),
            )
        };
        crate::components::toast::error_with(
            title,
            message,
            crate::components::toast::DEFAULT_MS,
            cx,
        );
    }
}
