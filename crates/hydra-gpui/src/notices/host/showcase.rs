use std::collections::HashSet;

use hydra_core::achievement_store::definition_key;
use hydra_core::achievement_watcher::{
    UnlockNotice, notification_info, other_icons, unlock_percentages,
};
use serde_json::{Value, json};

use crate::app;
use crate::services::achievement_samples::{self, Played};
use crate::services::announce;

use super::super::model::{Kind, Lines, Notice, Picture, Rival, Tier};

macro_rules! asset {
    ($name:literal) => {
        Picture::Embedded(asset!(bytes $name))
    };
    (bytes $name:literal) => {
        include_bytes!(concat!("../../../../../assets/notices/samples/", $name)) as &'static [u8]
    };
}

type Named = (&'static str, Notice);

const SEVERAL: usize = 5;
const FAN: usize = 3;

struct Card {
    name: &'static str,
    tier: Tier,
    hidden: bool,
    picture: Picture,
    title: &'static str,
    body: &'static str,
    points: i64,
    rarity: &'static str,
    unlocked: usize,
}

struct Fallback {
    title: &'static str,
    classic: bool,
    total: usize,
    cards: Vec<Card>,
    platinum: &'static str,
    art: Picture,
    others: Vec<Picture>,
}

pub struct Game {
    played: Played,
    definitions: Vec<Value>,
    unlocked: HashSet<String>,
    art: Option<Picture>,
}

#[derive(Default)]
pub struct Games {
    pc: Option<Game>,
    classic: Option<Game>,
}

impl Games {
    pub fn load(played: [Option<Played>; 2]) -> Self {
        let [pc, classic] = played.map(|played| played.and_then(Game::load));
        Self { pc, classic }
    }
}

impl Game {
    fn load(played: Played) -> Option<Self> {
        let entry = achievement_samples::entry(&played.shop, &played.object_id);
        if entry.definitions.is_empty() {
            return None;
        }
        let art = crate::services::achievements::platinum_art(
            &app::db(),
            &app::api(),
            &played.shop,
            &played.object_id,
        );
        Some(Self {
            unlocked: entry
                .unlocked
                .iter()
                .map(|unlock| unlock.name.to_uppercase())
                .collect(),
            definitions: entry.definitions,
            art: art.as_deref().and_then(announce::picture),
            played,
        })
    }

    fn classic(&self) -> bool {
        self.played.shop == "launchbox"
    }

    fn pick(&self, tier: Option<Tier>, hidden: bool) -> Option<&Value> {
        let matching: Vec<&Value> = self
            .definitions
            .iter()
            .filter(|definition| {
                let Some(info) = notification_info(&[*definition], false).pop() else {
                    return false;
                };
                let rate = unlock_percentages(&[*definition]).pop().flatten();
                !info.title.trim().is_empty()
                    && info.hidden == hidden
                    && (!hidden || self.unlocked.contains(&definition_key(definition)))
                    && tier.is_none_or(|tier| {
                        announce::unlock_tier(self.classic(), &info, rate) == tier
                    })
            })
            .collect();
        let index = uuid::Uuid::new_v4().as_u128() % matching.len().max(1) as u128;
        matching.get(index as usize).copied()
    }

    fn progress(&self, share: f32) -> usize {
        let total = self.definitions.len();
        ((total as f32 * share).round() as usize).clamp(1, (total - 1).max(1))
    }

    fn achievement(&self, definition: &Value, platinum: bool, share: f32) -> Notice {
        let picked = [definition];
        let unlock = UnlockNotice {
            game_title: self.played.title.clone(),
            game_icon: self.played.icon.clone().filter(|url| !url.is_empty()),
            achievements: notification_info(&picked, platinum),
            unlocked_count: if platinum {
                self.definitions.len()
            } else {
                self.progress(share)
            },
            total_count: self.definitions.len(),
            shop: self.played.shop.clone(),
            object_id: self.played.object_id.clone(),
            unlock_percentages: unlock_percentages(&picked),
            other_icons: if platinum {
                other_icons(&self.definitions, Some(definition))
            } else {
                Vec::new()
            },
        };
        announce::achievement(&unlock, 0, unlock.unlocked_count, self.art.as_ref())
    }

    fn card(&self, card: &Card, total: usize) -> Option<Notice> {
        let tier = (!card.hidden).then_some(card.tier);
        let definition = self.pick(tier, card.hidden)?;
        Some(self.achievement(definition, false, card.unlocked as f32 / total as f32))
    }

    fn platinum(&self) -> Option<Notice> {
        let definition = [Some(Tier::Ultra), Some(Tier::Rare), None]
            .into_iter()
            .find_map(|tier| self.pick(tier, false))?;
        Some(self.achievement(definition, true, 1.0))
    }

    fn several(&self) -> Option<Notice> {
        let visible: Vec<_> = self
            .definitions
            .iter()
            .filter_map(|definition| notification_info(&[definition], false).pop())
            .filter(|info| !info.hidden)
            .collect();
        if visible.len() < SEVERAL {
            return None;
        }
        let start = uuid::Uuid::new_v4().as_u128() % visible.len() as u128;
        let fan = visible
            .iter()
            .cycle()
            .skip(start as usize)
            .take(FAN)
            .filter_map(|info| announce::picture(&info.icon_url))
            .collect();
        Some(several(
            &self.played.title,
            self.progress(0.375).max(SEVERAL),
            self.definitions.len(),
            fan,
        ))
    }
}

fn several(game: &str, unlocked: usize, total: usize, fan: Vec<Picture>) -> Notice {
    let mut notice = Notice::new(
        Kind::Several,
        announce::count("notices.new_achievements", SEVERAL),
        announce::progress(unlocked, total, game),
    );
    notice.game = Some(game.to_string().into());
    notice.fan = fan;
    notice
}

impl Fallback {
    fn achievement(&self, card: &Card) -> Notice {
        let mut notice = Notice::new(Kind::Achievement, card.title, card.body);
        notice.tier = card.tier;
        notice.hidden = card.hidden;
        notice.classic = self.classic;
        notice.game = Some(self.title.into());
        notice.picture = Some(card.picture.clone());
        notice.points = Some(card.points);
        notice.rarity = Some(card.rarity.into());
        notice.headline = Some(Lines {
            title: app::tr(announce::headline_key(card.tier, card.hidden)),
            body: announce::progress(card.unlocked, self.total, self.title),
        });
        notice
    }

    fn platinum(&self) -> Option<Notice> {
        let mut notice = self.achievement(self.cards.last()?);
        let total = self.total as i64;
        notice.tier = Tier::Platinum;
        notice.headline = None;
        notice.points = None;
        notice.roll = vec![total - 1, total];
        notice.total = Some(total);
        notice.others = self.others.clone();
        notice.art = Some(self.art.clone());
        Some(notice)
    }

    fn cards(&self, game: Option<&Game>) -> Vec<Named> {
        let mut cards: Vec<Named> = self
            .cards
            .iter()
            .map(|card| {
                let notice = game
                    .and_then(|game| game.card(card, self.total))
                    .unwrap_or_else(|| self.achievement(card));
                (card.name, notice)
            })
            .collect();
        cards.extend(
            game.and_then(Game::platinum)
                .or_else(|| self.platinum())
                .map(|notice| (self.platinum, notice)),
        );
        cards
    }
}

fn silksong() -> Fallback {
    let tiles = asset!(bytes "silksong-icons.jpg");
    Fallback {
        title: "Hollow Knight: Silksong",
        classic: false,
        total: 56,
        cards: vec![
            Card {
                name: "common",
                tier: Tier::Common,
                hidden: false,
                picture: asset!("last-dance.jpg"),
                title: "Last Dance",
                body: "Defeat the Cogwork Dancers",
                points: 462,
                rarity: "57%",
                unlocked: 23,
            },
            Card {
                name: "hidden",
                tier: Tier::Rare,
                hidden: true,
                picture: asset!("depths.jpg"),
                title: "Daughter of the Depths",
                body: "Defeat Plasmidia",
                points: 2204,
                rarity: "6.1%",
                unlocked: 41,
            },
            Card {
                name: "rare",
                tier: Tier::Rare,
                hidden: false,
                picture: asset!("true-hunter.jpg"),
                title: "True Hunter",
                body: "Receive the Hunter’s Memento",
                points: 2039,
                rarity: "9.7%",
                unlocked: 47,
            },
            Card {
                name: "ultra",
                tier: Tier::Ultra,
                hidden: false,
                picture: asset!("steel-heart.jpg"),
                title: "Steel Heart",
                body: "Achieve 100% game completion and finish the game in Steel Soul mode",
                points: 2343,
                rarity: "3.2%",
                unlocked: 54,
            },
        ],
        platinum: "platinum",
        art: asset!("silksong-art.webp"),
        others: (0..56)
            .filter(|index| *index != 3)
            .map(|index| Picture::Tile {
                sheet: tiles,
                cell: 72,
                index,
            })
            .collect(),
    }
}

fn mario() -> Fallback {
    let tiles = asset!(bytes "mario-icons.webp");
    let card = |name, tier, picture, (title, body), points, rarity, unlocked| Card {
        name,
        tier,
        hidden: false,
        picture,
        title,
        body,
        points,
        rarity,
        unlocked,
    };
    Fallback {
        title: "Super Mario World",
        classic: true,
        total: 89,
        cards: vec![
            card(
                "classic",
                Tier::Common,
                asset!("dragon.png"),
                ("Unleash The Dragon", "Collect 5 Dragon Coins in a level"),
                2,
                "84.1%",
                11,
            ),
            card(
                "classicRare",
                Tier::Rare,
                asset!("yoshi.png"),
                (
                    "Color by Yoshi - Blue",
                    "Riding BLUE YOSHI press the BLUE SWITCH",
                ),
                10,
                "8.4%",
                54,
            ),
            card(
                "classicUltra",
                Tier::Ultra,
                asset!("mini-mario.png"),
                (
                    "Mini-Mario vs the World SPECIAL",
                    "From Gnarly reach and beat Funky in one Session without using Power-Ups except the P-Balloon",
                ),
                50,
                "1.9%",
                87,
            ),
        ],
        platinum: "classicPlatinum",
        art: asset!("mario-art.webp"),
        others: (0..88)
            .map(|index| Picture::Tile {
                sheet: tiles,
                cell: 64,
                index,
            })
            .collect(),
    }
}

fn leaderboard(name: &'static str, kind: Kind, vars: Value, roll: &[i64]) -> Option<Named> {
    let photo = kind == Kind::MissingPhoto;
    let (title, body, _) = crate::pages::notifications_data::leaderboard_text(&json!({
        "type": if photo { "LEADERBOARD_MISSING_PHOTO" } else { "LEADERBOARD_RANK_CHANGED" },
        "variables": vars,
    }))?;
    let mut notice = Notice::new(kind, title, body);
    notice.roll = roll.to_vec();
    if !photo {
        notice.picture = Some(asset!("silkstep.jpg"));
        notice.rivals = [
            ("zagreus", asset!("zagreus.jpg")),
            ("last.judge", asset!("last-judge.jpg")),
            ("obol", asset!("charon.jpg")),
        ]
        .into_iter()
        .map(|(name, picture)| Rival {
            name: name.into(),
            picture: Some(picture),
        })
        .collect();
    }
    Some((name, notice))
}

fn system() -> Vec<Named> {
    let silksong = "Hollow Knight: Silksong";
    let named =
        |key: &str, name: &'static str, value: &str| app::tr_with(key, &[(name, value.into())]);
    let titled = |key: &str, game: &str| named(key, "title", game);
    let with = |kind, title, body, picture: Option<Picture>| {
        let mut notice = Notice::new(kind, title, body);
        notice.picture = picture;
        notice
    };
    let mut playing = with(
        Kind::Playing,
        named("notices.started_playing", "displayName", "silkstep"),
        "Hades".into(),
        Some(asset!("silkstep.jpg")),
    );
    playing.thumb = Some(asset!("hades.jpg"));
    let mut uploading = with(
        Kind::Uploading,
        app::tr("screenshots_capture.uploading_title"),
        app::tr_with(
            "notices.uploads_progress",
            &[("done", 2_i64.into()), ("total", 3_i64.into())],
        ),
        None,
    );
    uploading.percent = Some(66);
    let mut notices = vec![
        (
            "download",
            with(
                Kind::Download,
                app::tr("notifications.download_complete"),
                titled("notifications.game_ready_to_install", "ELDEN RING"),
                Some(asset!("elden-ring.jpg")),
            ),
        ),
        (
            "halted",
            with(
                Kind::Halted,
                app::tr("notifications.download_halted"),
                titled(
                    "notifications.download_halted_no_disk_space",
                    "Cyberpunk 2077",
                ),
                Some(asset!("cyberpunk.jpg")),
            ),
        ),
        (
            "extracted",
            with(
                Kind::Extracted,
                app::tr("notifications.extraction_complete"),
                titled("notifications.game_extracted", "Hades"),
                Some(asset!("hades.jpg")),
            ),
        ),
        (
            "update",
            with(
                Kind::Update,
                named("notifications.new_update_available", "version", "5.0.5"),
                app::tr("notifications.restart_to_install_update"),
                None,
            ),
        ),
        (
            "request",
            with(
                Kind::Request,
                app::tr("notifications.new_friend_request_title"),
                named(
                    "notifications.new_friend_request_description",
                    "displayName",
                    "zagreus",
                ),
                Some(asset!("zagreus.jpg")),
            ),
        ),
        ("playing", playing),
        (
            "chat",
            with(
                Kind::Chat,
                named("notifications.chat_message_title", "displayName", "zagreus"),
                "one more run and I’m off, join?".into(),
                Some(asset!("zagreus.jpg")),
            ),
        ),
        (
            "missed",
            with(
                Kind::Missed,
                announce::count("notifications.chat_unread_summary_title", 7),
                announce::count("notifications.chat_unread_summary_body", 3),
                None,
            ),
        ),
        (
            "support",
            with(
                Kind::Support,
                app::tr("notices.support_replied"),
                "Your save is back. Can you check?".into(),
                Some(asset!("support.svg")),
            ),
        ),
        (
            "captured",
            with(
                Kind::Captured,
                app::tr("screenshots_capture.captured"),
                silksong.into(),
                Some(asset!("screenshot.jpg")),
            ),
        ),
        (
            "local",
            with(
                Kind::SavedLocally,
                app::tr("screenshots_capture.saved_locally"),
                silksong.into(),
                Some(asset!("screenshot.jpg")),
            ),
        ),
        (
            "capfail",
            with(
                Kind::CaptureFailed,
                app::tr("screenshots_capture.capture_failed"),
                app::tr("screenshots_capture.capture_error_disk_full"),
                None,
            ),
        ),
        ("uploading", uploading),
        (
            "uploaded",
            with(
                Kind::Uploaded,
                app::tr("screenshots_capture.uploaded_title"),
                announce::count("screenshots_capture.uploaded_body", 3),
                None,
            ),
        ),
        (
            "upfail",
            with(
                Kind::UploadFailed,
                app::tr("screenshots_capture.upload_failed_title"),
                announce::count("screenshots_capture.upload_failed_body", 1),
                None,
            ),
        ),
    ];
    let rank = |metric: &str, rank: i64, moment: &str, scope: &str| json!({"metric": metric, "newRank": rank, "moment": moment, "scope": scope, "direction": "up"});
    notices.extend(
        [
            leaderboard(
                "climb",
                Kind::Climb,
                rank("playtime", 12, "", "global"),
                &[15, 14, 13, 12],
            ),
            leaderboard(
                "lead",
                Kind::Lead,
                rank("playtime", 1, "leader", "global"),
                &[3, 2, 1],
            ),
            leaderboard(
                "friends",
                Kind::LeadFriends,
                rank("playtime", 1, "leader", "friends"),
                &[2, 1],
            ),
            leaderboard(
                "top3",
                Kind::Top3,
                rank("achievements", 3, "top3", "global"),
                &[6, 5, 4, 3],
            ),
            leaderboard(
                "top100",
                Kind::Top100,
                rank("achievements", 98, "top100", "global"),
                &[101, 100, 99, 98],
            ),
            leaderboard(
                "photo",
                Kind::MissingPhoto,
                json!({"metric": "playtime", "missingPhotoRank": 8}),
                &[8],
            ),
        ]
        .into_iter()
        .flatten(),
    );
    notices
}

pub fn named(games: &Games) -> Vec<Named> {
    let mut notices = silksong().cards(games.pc.as_ref());
    let many = games
        .pc
        .as_ref()
        .and_then(Game::several)
        .unwrap_or_else(|| {
            several(
                "Hollow Knight: Silksong",
                21,
                56,
                vec![
                    asset!("last-judge.jpg"),
                    asset!("last-dance.jpg"),
                    asset!("depths.jpg"),
                ],
            )
        });
    let mut across = Notice::new(
        Kind::Across,
        announce::count("notices.new_achievements", 12),
        announce::count("notices.across_games", 3),
    );
    across.fan = vec![
        asset!("charon.jpg"),
        asset!("last-judge.jpg"),
        asset!("fate.jpg"),
    ];
    notices.splice(1..1, [("several", many), ("across", across)]);
    notices.extend(mario().cards(games.classic.as_ref()));
    notices.extend(system());
    notices
}

pub fn notices(games: &Games) -> Vec<Notice> {
    named(games).into_iter().map(|(_, notice)| notice).collect()
}
