use std::path::PathBuf;
use std::time::Duration;

use gpui::App;
use hydra_core::achievement_watcher::NotificationInfo;
use hydra_i18n::Arg;

use crate::app::{self, tr};

use super::super::model::{Kind, Notice, Picture, Tier};
use super::super::{Lines, Rival};

const TEST_ICON: &str = "https://cdn.losbroxas.org/favicon.svg";
const TEST_POINTS: i64 = 2440;
const KINDS: [&str; 32] = [
    "common",
    "hidden",
    "rare",
    "ultra",
    "platinum",
    "several",
    "across",
    "classic",
    "classicRare",
    "classicUltra",
    "classicPlatinum",
    "download",
    "halted",
    "extracted",
    "update",
    "request",
    "playing",
    "chat",
    "missed",
    "support",
    "captured",
    "local",
    "capfail",
    "uploading",
    "uploaded",
    "upfail",
    "climb",
    "lead",
    "friends",
    "top3",
    "top100",
    "photo",
];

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
    notice.points = info.points.map(|points| points as i64);
    notice.picture =
        (!info.icon_url.is_empty()).then(|| Picture::Url(info.icon_url.clone()));
    notice
}

pub(super) fn screenshot(toast: &crate::screenshots::ToastContent) -> Notice {
    let kind = if toast.variant == "screenshot-error" {
        Kind::CaptureFailed
    } else {
        Kind::Captured
    };
    let mut notice = Notice::new(kind, toast.title.clone(), toast.description.clone());
    notice.group = Some(toast.variant.into());
    notice.silent = true;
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

pub(super) fn test() -> Vec<Notice> {
    let mut platinum = achievement(&test_info(false, false, true));
    platinum.roll = vec![55, 56];
    platinum.total = Some(56);
    vec![
        achievement(&test_info(false, false, false)),
        achievement(&test_info(true, false, false)),
        platinum,
    ]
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

pub fn preview_combined(count: usize, cx: &mut App) {
    let title = app::tr_count(
        "notices.new_achievements",
        count as f64,
        &[("count", Arg::Number(count as f64))],
    );
    preview(Notice::new(Kind::Several, title, ""), cx);
}

pub fn preview_screenshot(game: String, failed: bool, cx: &mut App) {
    let title = tr(if failed {
        "screenshots_capture.capture_failed"
    } else {
        "screenshots_capture.captured"
    });
    preview(
        screenshot(&crate::screenshots::ToastContent {
            title: title.to_string(),
            description: game,
            variant: if failed {
                "screenshot-error"
            } else {
                "screenshot"
            },
        }),
        cx,
    );
}

fn sample_picture() -> Picture {
    static ICON: &[u8] = include_bytes!("../../../../../resources/icon.png");
    let path: PathBuf = std::env::temp_dir().join("hydra-notice-sample.png");
    if !path.exists()
        && let Err(error) = std::fs::write(&path, ICON)
    {
        log::warn!(target: "notices", "no sample picture: {error}");
    }
    Picture::File(path)
}

fn sample(name: &str) -> Option<Notice> {
    const GAME: &str = "Hollow Knight: Silksong";
    let picture = sample_picture();
    let (kind, title, body) = match name {
        "common" => (Kind::Achievement, "Last Dance", "Defeat the Cogwork Dancers"),
        "hidden" => (Kind::Achievement, "Daughter of the Depths", "Defeat Plasmidia"),
        "rare" => (Kind::Achievement, "True Hunter", "Receive the Hunter's Memento"),
        "ultra" | "platinum" => (
            Kind::Achievement,
            "Steel Heart",
            "Achieve 100% game completion and finish the game in Steel Soul mode",
        ),
        "classic" => (
            Kind::Achievement,
            "Unleash The Dragon",
            "Collect 5 Dragon Coins in a level",
        ),
        "classicRare" => (
            Kind::Achievement,
            "Color by Yoshi - Blue",
            "Riding BLUE YOSHI press the BLUE SWITCH",
        ),
        "classicUltra" | "classicPlatinum" => (
            Kind::Achievement,
            "Mini-Mario vs the World SPECIAL",
            "From Gnarly reach and beat Funky in one Session",
        ),
        "several" => (Kind::Several, "5 new achievements", "21 of 56 in Silksong"),
        "across" => (Kind::Across, "12 new achievements", "Across 3 games"),
        "download" => (
            Kind::Download,
            "Download complete",
            "ELDEN RING is ready to install",
        ),
        "halted" => (
            Kind::Halted,
            "Download halted",
            "Cyberpunk 2077 was halted because you ran out of storage space",
        ),
        "extracted" => (
            Kind::Extracted,
            "Extraction complete",
            "Hades extracted successfully",
        ),
        "update" => (
            Kind::Update,
            "Version 5.0.5 available",
            "Restart Hydra to install the update",
        ),
        "request" => (
            Kind::Request,
            "New friend request",
            "zagreus sent you a friend request",
        ),
        "playing" => (Kind::Playing, "silkstep started playing", "Hades"),
        "chat" => (
            Kind::Chat,
            "zagreus sent you a message",
            "one more run and I'm off, join?",
        ),
        "missed" => (Kind::Missed, "7 new messages", "From 3 friends"),
        "support" => (
            Kind::Support,
            "Hydra Support replied",
            "Your save is back. Can you check?",
        ),
        "captured" => (Kind::Captured, "Screenshot captured", GAME),
        "local" => (Kind::SavedLocally, "Screenshot saved locally", GAME),
        "capfail" => (
            Kind::CaptureFailed,
            "Screenshot failed",
            "Your disk is full. Free up space and try again",
        ),
        "uploading" => (Kind::Uploading, "Uploading screenshots", "2 of 3 uploaded"),
        "uploaded" => (
            Kind::Uploaded,
            "Screenshots uploaded",
            "3 screenshots were uploaded and are under review",
        ),
        "upfail" => (
            Kind::UploadFailed,
            "Screenshot upload failed",
            "1 screenshot could not be uploaded",
        ),
        "climb" => (
            Kind::Climb,
            "You climbed the leaderboard",
            "You are now #12 in Playtime this week.",
        ),
        "lead" => (
            Kind::Lead,
            "You took the lead",
            "You are now #1 in Playtime this week.",
        ),
        "friends" => (
            Kind::LeadFriends,
            "You took the lead among friends",
            "You are now #1 in Playtime this week.",
        ),
        "top3" => (
            Kind::Top3,
            "You made the top 3",
            "You are now #3 in Achievements this week.",
        ),
        "top100" => (
            Kind::Top100,
            "You made the top 100",
            "You are now #98 in Achievements this week.",
        ),
        "photo" => (
            Kind::MissingPhoto,
            "Only a profile photo away",
            "Add one to show up on the leaderboard",
        ),
        _ => return None,
    };
    let mut notice = Notice::new(kind, title, body);
    notice.classic = name.starts_with("classic");
    notice.hidden = name == "hidden";
    notice.tier = match name {
        "hidden" | "rare" | "classicRare" => Tier::Rare,
        "ultra" | "classicUltra" => Tier::Ultra,
        "platinum" | "classicPlatinum" => Tier::Platinum,
        _ => Tier::Common,
    };
    notice.picture = Some(picture.clone());
    match kind {
        Kind::Achievement => {
            notice.game = Some(GAME.into());
            notice.points = Some(462);
            notice.rarity = Some("9.7%".into());
            let headline = match notice.tier {
                Tier::Common => "Achievement unlocked",
                Tier::Rare => "Rare achievement",
                Tier::Ultra => "Ultra rare achievement",
                Tier::Platinum => "Platinum",
            };
            notice.headline = Some(Lines {
                title: headline.into(),
                body: "23 of 56 in Hollow Knight: Silksong".into(),
            });
            if notice.tier == Tier::Platinum {
                notice.roll = vec![55, 56];
                notice.total = Some(56);
                notice.others = vec![picture.clone(); 55];
                notice.art = Some(picture);
            }
        }
        Kind::Several | Kind::Across => notice.fan = vec![picture; 3],
        Kind::Playing => notice.thumb = Some(picture),
        Kind::Uploading => notice.percent = Some(66),
        Kind::Climb | Kind::Lead | Kind::LeadFriends | Kind::Top3 | Kind::Top100 => {
            notice.roll = match name {
                "climb" => vec![15, 14, 13, 12],
                "lead" => vec![3, 2, 1],
                "friends" => vec![2, 1],
                "top3" => vec![6, 5, 4, 3],
                _ => vec![101, 100, 99, 98],
            };
            notice.rivals = ["zagreus", "last.judge", "obol"]
                .into_iter()
                .map(|name| Rival {
                    name: name.into(),
                    picture: Some(picture.clone()),
                })
                .collect();
        }
        Kind::MissingPhoto => {
            notice.roll = vec![8];
            notice.picture = None;
        }
        _ => {}
    }
    Some(notice)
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
        let notices: Vec<Notice> = match kind.as_str() {
            "" => test(),
            "all" => KINDS.into_iter().filter_map(sample).collect(),
            name => sample(name).into_iter().collect(),
        };
        if notices.is_empty() {
            log::warn!(target: "notices", "unknown test kind {kind}");
        }
        if kind == "all" {
            super::append(notices, cx);
        } else {
            for notice in notices {
                super::push(notice, cx);
            }
        }
    });
}
