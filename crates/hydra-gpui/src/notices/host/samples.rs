use std::time::Duration;

use gpui::App;
use hydra_core::achievement_watcher::NotificationInfo;
use hydra_i18n::Arg;

use crate::app::{self, tr};

use super::super::Lines;
use super::super::model::{Kind, Notice, Picture, Tier};

const TEST_ICON: &str = "https://cdn.losbroxas.org/favicon.svg";
const TEST_POINTS: i64 = 2440;
fn achievement(info: &NotificationInfo) -> Notice {
    let title = info.title.clone();
    let description = info.description.clone().unwrap_or_default();
    let mut notice = Notice::new(Kind::Achievement, title, description);
    let headline = if info.platinum {
        notice.tier = Tier::Platinum;
        "notices.platinum"
    } else if info.rare && info.hidden {
        notice.tier = Tier::Rare;
        "notices.achievement_rare_hidden"
    } else if info.rare {
        notice.tier = Tier::Rare;
        "notices.achievement_rare"
    } else if info.hidden {
        "notices.achievement_hidden"
    } else {
        "notices.achievement_unlocked"
    };
    notice.headline = Some(Lines {
        title: tr(headline),
        body: Default::default(),
    });
    notice.hidden = info.hidden;
    notice.points = info.points;
    notice.picture = (!info.icon_url.is_empty()).then(|| Picture::Url(info.icon_url.clone()));
    notice
}

fn test_info(rare: bool, hidden: bool, platinum: bool) -> NotificationInfo {
    NotificationInfo {
        title: tr("notifications.test_achievement_notification_title").to_string(),
        description: Some(
            tr("notifications.test_achievement_notification_description").to_string(),
        ),
        icon_url: TEST_ICON.into(),
        points: Some(TEST_POINTS as _),
        hidden,
        rare,
        platinum,
    }
}

fn preview(mut notice: Notice, cx: &mut App) {
    let label = tr("overlay_panel.preview");
    notice.lines.body = if notice.lines.body.is_empty() {
        label
    } else {
        format!("{label} · {}", notice.lines.body).into()
    };
    notice.group = None;
    super::enqueue(notice, true, cx);
}

pub fn preview_achievement(info: Option<NotificationInfo>, cx: &mut App) {
    let info = info.unwrap_or_else(|| test_info(false, false, false));
    preview(achievement(&info), cx);
}

/// A made-up rare achievement, or a platinum, to look at the card in a game.
pub fn preview_tier(platinum: bool, cx: &mut App) {
    preview(achievement(&test_info(!platinum, false, platinum)), cx);
}

pub fn preview_combined(count: usize, cx: &mut App) {
    let title = app::tr_count(
        "notices.new_achievements",
        count as f64,
        &[("count", Arg::Number(count as f64))],
    );
    preview(Notice::new(Kind::Several, title, ""), cx);
}

pub fn preview_screenshot(game: String, failed: bool, cx: &mut App) {
    let (kind, key) = if failed {
        (Kind::CaptureFailed, "screenshots_capture.capture_failed")
    } else {
        (Kind::Captured, "screenshots_capture.captured")
    };
    preview(Notice::new(kind, tr(key), game), cx);
}

fn after(seconds: f32, cx: &mut App, action: impl FnOnce(&mut App) + 'static) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs_f32(seconds.max(0.0)))
            .await;
        cx.update(action);
    })
    .detach();
}

pub(super) fn dev_hooks(cx: &mut App) {
    if let Some(seconds) = std::env::var("HYDRA_DEV_NOTICE_HOLD")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        after(seconds, cx, super::hold);
    }
    let Ok(spec) = std::env::var("HYDRA_DEV_NOTICE_TEST") else {
        return;
    };
    let (seconds, kind) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
    let Ok(seconds) = seconds.parse::<f32>() else {
        return;
    };
    let kind = kind.to_string();
    after(seconds, cx, move |cx| {
        if kind.is_empty() {
            super::show_test(cx);
            return;
        }
        let notices: Vec<Notice> = super::showcase::named(&Default::default())
            .into_iter()
            .filter(|(name, _)| kind == "all" || kind.split(',').any(|kind| kind == *name))
            .map(|(_, notice)| notice)
            .collect();
        if notices.is_empty() {
            log::warn!(target: "hydra::notices", "unknown test kind {kind}");
        }
        super::show_samples(notices, cx);
    });
}
