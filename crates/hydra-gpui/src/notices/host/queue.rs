use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::SharedString;
use hydra_i18n::Arg;

use crate::app;

use super::super::model::{Kind, Notice, Tier};

const CAPACITY: usize = 20;
const FAN: usize = 3;
const PLAYING_LIFETIME: Duration = Duration::from_secs(60);
const SOCIAL_LIFETIME: Duration = Duration::from_secs(600);

pub struct Entry {
    pub notice: Notice,
    pub preview: bool,
    pub sample: bool,
    pub in_app: bool,
    queued: Instant,
    merged: Option<Merged>,
}

#[derive(Default)]
struct Merged {
    count: usize,
    games: Vec<SharedString>,
}

#[derive(Default)]
pub struct Queue {
    entries: VecDeque<Entry>,
}

fn achievement(kind: Kind) -> bool {
    matches!(kind, Kind::Achievement | Kind::Several | Kind::Across)
}

fn priority(kind: Kind) -> u8 {
    match kind {
        Kind::Playing => 0,
        Kind::Chat
        | Kind::Missed
        | Kind::Request
        | Kind::Climb
        | Kind::Lead
        | Kind::LeadFriends
        | Kind::Top3
        | Kind::Top100
        | Kind::MissingPhoto
        | Kind::Uploading
        | Kind::Uploaded
        | Kind::Captured
        | Kind::SavedLocally => 1,
        _ => 2,
    }
}

pub fn quiet_kind(kind: Kind) -> bool {
    !achievement(kind)
        && !matches!(
            kind,
            Kind::Captured | Kind::SavedLocally | Kind::CaptureFailed
        )
}

impl Queue {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn push(&mut self, notice: Notice, preview: bool) {
        if let Some(group) = &notice.group
            && let Some(entry) = self.entries.iter_mut().find(|entry| {
                entry.preview == preview && entry.notice.group.as_ref() == Some(group)
            })
        {
            entry.notice = notice;
            entry.queued = Instant::now();
            entry.merged = None;
            return;
        }
        self.entries.push_back(Entry {
            notice,
            preview,
            sample: false,
            in_app: false,
            queued: Instant::now(),
            merged: None,
        });
        while self.entries.iter().filter(|entry| !entry.sample).count() > CAPACITY {
            if !self.merge() && !self.drop_one() {
                break;
            }
        }
    }

    pub fn append_sample(&mut self, notice: Notice) {
        self.entries.push_back(Entry {
            notice,
            preview: false,
            sample: true,
            in_app: false,
            queued: Instant::now(),
            merged: None,
        });
    }

    pub fn push_in_app(&mut self, notice: Notice, sample: bool) {
        self.entries.push_front(Entry {
            notice,
            preview: false,
            sample,
            in_app: true,
            queued: Instant::now(),
            merged: None,
        });
    }

    pub fn put_back(&mut self, entry: Entry) {
        self.entries.push_front(entry);
    }

    pub fn take(&mut self, away: bool, quiet: bool, app_visible: bool) -> Option<Entry> {
        let ready = |entry: &Entry| app_visible || !entry.in_app;
        let index = self
            .entries
            .iter()
            .position(|entry| {
                !away
                    && !entry.sample
                    && ready(entry)
                    && (!quiet || entry.preview || !quiet_kind(entry.notice.kind))
            })
            .or_else(|| {
                self.entries
                    .iter()
                    .position(|entry| entry.sample && ready(entry))
            })?;
        self.entries.remove(index)
    }

    pub fn expire(&mut self) {
        self.entries.retain(|entry| {
            if entry.sample {
                return true;
            }
            let lifetime = match priority(entry.notice.kind) {
                0 => PLAYING_LIFETIME,
                1 => SOCIAL_LIFETIME,
                _ => return true,
            };
            entry.queued.elapsed() < lifetime
        });
    }

    pub fn keep_only(&mut self, kind: Kind) {
        self.entries
            .retain(|entry| !entry.sample && entry.notice.kind == kind);
    }

    pub fn has_samples(&self) -> bool {
        self.entries.iter().any(|entry| entry.sample)
    }

    pub fn discard_samples(&mut self) {
        self.entries.retain(|entry| !entry.sample);
    }

    pub fn discard_previews(&mut self) {
        self.entries.retain(|entry| !entry.preview);
    }

    fn drop_one(&mut self) -> bool {
        let lowest = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.sample && !achievement(entry.notice.kind))
            .min_by_key(|(index, entry)| (priority(entry.notice.kind), *index))
            .map(|(index, _)| index);
        lowest
            .and_then(|index| self.entries.remove(index))
            .is_some()
    }

    fn merge(&mut self) -> bool {
        let mergeable = |entry: &Entry| {
            !entry.preview
                && !entry.sample
                && (entry.merged.is_some()
                    || entry.notice.kind == Kind::Achievement && entry.notice.tier < Tier::Platinum)
        };
        if self.entries.iter().filter(|e| mergeable(e)).count() < 2 {
            return false;
        }
        let mut merged = Merged::default();
        let mut fan = Vec::new();
        let mut on_click = None;
        let mut silent = true;
        let mut classic = true;
        let mut first = None;
        let mut index = 0;
        while index < self.entries.len() {
            if !mergeable(&self.entries[index]) {
                index += 1;
                continue;
            }
            let Some(entry) = self.entries.remove(index) else {
                break;
            };
            first.get_or_insert(index);
            let notice = entry.notice;
            match entry.merged {
                Some(other) => {
                    merged.count += other.count;
                    for game in other.games {
                        if !merged.games.contains(&game) {
                            merged.games.push(game);
                        }
                    }
                    fan.extend(notice.fan);
                }
                None => {
                    merged.count += 1;
                    if let Some(game) = notice.game.clone()
                        && !merged.games.contains(&game)
                    {
                        merged.games.push(game);
                    }
                    fan.extend(notice.picture);
                }
            }
            on_click = notice.on_click.or(on_click);
            silent &= notice.silent;
            classic &= notice.classic;
        }
        fan.truncate(FAN);
        let across = merged.games.len() > 1;
        let title = app::tr_count(
            "notices.new_achievements",
            merged.count as f64,
            &[("count", Arg::Number(merged.count as f64))],
        );
        let body = if across {
            app::tr_count(
                "notices.across_games",
                merged.games.len() as f64,
                &[("count", Arg::Number(merged.games.len() as f64))],
            )
        } else {
            merged.games.first().cloned().unwrap_or_default()
        };
        let mut notice = Notice::new(
            if across { Kind::Across } else { Kind::Several },
            title,
            body,
        );
        notice.game = (!across).then(|| merged.games.first().cloned()).flatten();
        notice.fan = fan;
        notice.on_click = on_click.filter(|_| !across);
        notice.silent = silent;
        notice.classic = classic;
        self.entries.insert(
            first.unwrap_or(0).min(self.entries.len()),
            Entry {
                notice,
                preview: false,
                sample: false,
                in_app: false,
                queued: Instant::now(),
                merged: Some(merged),
            },
        );
        true
    }
}
