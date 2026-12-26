//! What quitting Hydra interrupts, for the power menu's question: one line
//! per game about what happens to its work.
//!
//! `HYDRA_BP_DEV_OPEN=quit-<name>` (test mode only) stands work in, see
//! [`sample`].

use std::time::Duration;

use gpui::{App, SharedString};
use serde_json::{Map, Value};

use crate::big_picture::prompts;
use crate::services::{downloads, game_transfer};

/// When the `ends` sample's download, then its extraction, are over.
const SAMPLE_DOWNLOAD: Duration = Duration::from_secs(4);
const SAMPLE_EXTRACTION: Duration = Duration::from_secs(8);

/// Work that quitting stops, or stops watching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Game { uploads_save: bool },
    SaveUpload,
    SaveRestore,
    Move,
    Extraction,
    Ps4Package,
    Download { resumes: bool },
    Finished,
}

impl Work {
    pub fn line(self) -> &'static str {
        match self {
            Work::Game { uploads_save: true } => {
                "It keeps running. Play time stops counting and its save is not uploaded."
            }
            Work::Game {
                uploads_save: false,
            } => "It keeps running. Play time stops counting.",
            Work::SaveUpload => "The save upload stops. The cloud keeps your older save.",
            Work::SaveRestore => "The save restore stops. Old and new save files can end up mixed.",
            // the copy is only removed by the move itself, and the next one
            // refuses a folder that exists
            Work::Move => {
                "The move stops. The game stays where it was. Delete the unfinished copy in the new folder."
            }
            Work::Extraction => {
                "The extraction stops. Use Extract files in Downloads to start it again."
            }
            Work::Ps4Package => "The extraction stops. You have to start it again.",
            Work::Download { resumes: true } => {
                "The download stops. It continues when you open Hydra again."
            }
            Work::Download { resumes: false } => {
                "The download stops. This server makes it start again from the beginning."
            }
            Work::Finished => "Finished. Quitting no longer affects it.",
        }
    }

    fn same_kind(self, other: Work) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// One game in the question.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// `shop:objectId`, or the name of an emulator save without a game.
    game: String,
    pub name: SharedString,
    pub picture: Option<String>,
    pub work: Work,
}

/// Brings the rows up to date with what runs `now`. A row stays where it is
/// and never goes away: its game's next work takes it over, else it says it
/// finished. New work is added at the end. True when something changed.
fn update(
    rows: &mut Vec<Row>,
    now: Vec<(String, Work)>,
    describe: impl Fn(&str) -> (SharedString, Option<String>),
) -> bool {
    let before = rows.clone();
    let mut taken = vec![false; rows.len()];
    let mut moved_on = Vec::new();
    for (game, work) in now {
        let same = (0..rows.len())
            .find(|&i| !taken[i] && rows[i].game == game && rows[i].work.same_kind(work));
        match same {
            Some(i) => {
                rows[i].work = work;
                taken[i] = true;
            }
            None => moved_on.push((game, work)),
        }
    }
    for (game, work) in moved_on {
        match (0..taken.len()).find(|&i| !taken[i] && rows[i].game == game) {
            Some(i) => {
                rows[i].work = work;
                taken[i] = true;
            }
            None => {
                let (name, picture) = describe(&game);
                rows.push(Row {
                    game,
                    name,
                    picture,
                    work,
                });
            }
        }
    }
    for (row, taken) in rows.iter_mut().zip(taken) {
        if !taken {
            row.work = Work::Finished;
        }
    }
    *rows != before
}

/// [`update`] with what runs in Hydra now.
pub fn refresh(rows: &mut Vec<Row>, cx: &App) -> bool {
    let now = sample().unwrap_or_else(|| running(rows, cx));
    update(rows, now, describe)
}

fn running(rows: &[Row], cx: &App) -> Vec<(String, Work)> {
    let mut now = Vec::new();
    for game in crate::big_picture::pages::running_games().running_game_ids() {
        // asked once per game: it reads the game's files
        let known = rows
            .iter()
            .find(|row| row.game == game && matches!(row.work, Work::Game { .. }));
        let work = known.map_or_else(
            || Work::Game {
                uploads_save: uploads_save(&game),
            },
            |row| row.work,
        );
        now.push((game, work));
    }
    for (game, transfer) in hydra_cloud_save::sync::transfers() {
        use hydra_cloud_save::sync::Transfer;
        now.push((
            game.level_key(),
            match transfer {
                Transfer::Upload => Work::SaveUpload,
                Transfer::Restore => Work::SaveRestore,
            },
        ));
    }
    for transfer in hydra_emulators::emulation_saves::transfers() {
        let game = transfer
            .object_id
            .map(|id| format!("launchbox:{id}"))
            .filter(|game| prompts::record(game).is_some());
        now.push((
            // a save without a game in the library goes by its own name
            game.unwrap_or(transfer.name),
            if transfer.restores {
                Work::SaveRestore
            } else {
                Work::SaveUpload
            },
        ));
    }
    now.extend(
        game_transfer::running()
            .into_iter()
            .map(|game| (game, Work::Move)),
    );
    for (game, work) in downloads::running(cx) {
        let work = match work {
            downloads::Running::Extraction => Work::Extraction,
            downloads::Running::Ps4Package => Work::Ps4Package,
            downloads::Running::Download => Work::Download {
                resumes: !game.split_once(':').is_some_and(|(shop, object_id)| {
                    downloads::requires_pause_confirmation(shop, object_id)
                }),
            },
        };
        now.push((game, work));
    }
    now
}

/// The game's save uploads when the game closes.
fn uploads_save(game: &str) -> bool {
    let Some((shop, object_id)) = game.split_once(':') else {
        return false;
    };
    let id = hydra_cloud_save::model::GameId::new(shop, object_id);
    hydra_cloud_save::ctx::try_ctx()
        .is_some_and(|ctx| hydra_cloud_save::automatic::can_run(&ctx, &id))
}

fn describe(game: &str) -> (SharedString, Option<String>) {
    if let Some(record) = prompts::record(game) {
        return (record.title().to_string().into(), prompts::picture(&record));
    }
    // not in the library, such as a port's own record
    let title = crate::app::db()
        .get_in::<Map<String, Value>>(hydra_db::keys::GAMES, game)
        .and_then(|record| Some(record.get("title")?.as_str()?.to_string()));
    (title.unwrap_or_else(|| game.to_string()).into(), None)
}

/// `HYDRA_BP_DEV_OPEN=quit-<game|game-off|upload|restore|move|extraction|package|download|zip|many|all|ends|refused>`:
/// made-up work about the library's first games. `ends` finishes by itself
/// and adds a game, `refused` has a running game and the quit fails.
fn sample() -> Option<Vec<(String, Work)>> {
    use std::time::Instant;
    static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let open = |name: &str| crate::big_picture::pages::game_dev_open(&format!("quit-{name}"));
    let game = Work::Game { uploads_save: true };
    let download = Work::Download { resumes: true };
    let singles = [
        ("game", game),
        (
            "game-off",
            Work::Game {
                uploads_save: false,
            },
        ),
        ("upload", Work::SaveUpload),
        ("restore", Work::SaveRestore),
        ("move", Work::Move),
        ("extraction", Work::Extraction),
        ("package", Work::Ps4Package),
        ("download", download),
        ("zip", Work::Download { resumes: false }),
    ];
    let work: Vec<Work> = if let Some((_, work)) = singles.iter().find(|(name, _)| open(name)) {
        vec![*work]
    } else if open("many") {
        vec![game, Work::SaveUpload, download]
    } else if open("all") {
        singles.iter().map(|(_, work)| *work).collect()
    } else if open("refused") {
        vec![game]
    } else if open("ends") {
        let elapsed = STARTED.get_or_init(Instant::now).elapsed();
        match elapsed {
            t if t < SAMPLE_DOWNLOAD => vec![download],
            t if t < SAMPLE_EXTRACTION => vec![Work::Extraction, game],
            _ => Vec::new(),
        }
    } else {
        return None;
    };
    let games = crate::big_picture::library::games();
    Some(
        games
            .iter()
            .map(|game| game.id().to_string())
            .zip(work)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWNLOAD: Work = Work::Download { resumes: true };
    const GAME: Work = Work::Game { uploads_save: true };

    fn step(rows: &mut Vec<Row>, now: &[(&str, Work)]) -> bool {
        let now = now.iter().map(|(g, w)| (g.to_string(), *w)).collect();
        update(rows, now, |game| (game.to_uppercase().into(), None))
    }

    fn shown(rows: &[Row]) -> Vec<(&str, Work)> {
        rows.iter().map(|r| (r.game.as_str(), r.work)).collect()
    }

    #[test]
    fn nothing_running_asks_nothing() {
        let mut rows = Vec::new();
        assert!(!step(&mut rows, &[]));
        assert!(rows.is_empty());
    }

    #[test]
    fn finished_work_keeps_its_row() {
        let mut rows = Vec::new();
        assert!(step(&mut rows, &[("a", GAME), ("b", DOWNLOAD)]));
        assert_eq!(rows[0].name.as_ref(), "A");
        assert!(!step(&mut rows, &[("a", GAME), ("b", DOWNLOAD)]));
        assert!(step(&mut rows, &[("b", DOWNLOAD)]));
        assert_eq!(shown(&rows), [("a", Work::Finished), ("b", DOWNLOAD)]);
        assert!(!step(&mut rows, &[("b", DOWNLOAD)]));
    }

    #[test]
    fn a_row_follows_its_game() {
        let mut rows = Vec::new();
        step(&mut rows, &[("a", DOWNLOAD)]);
        step(&mut rows, &[("a", Work::Extraction)]);
        assert_eq!(shown(&rows), [("a", Work::Extraction)]);
        step(&mut rows, &[]);
        step(&mut rows, &[("a", GAME)]);
        assert_eq!(shown(&rows), [("a", GAME)]);
    }

    #[test]
    fn new_work_goes_last() {
        let mut rows = Vec::new();
        step(&mut rows, &[("b", DOWNLOAD)]);
        step(&mut rows, &[("a", GAME), ("b", DOWNLOAD)]);
        assert_eq!(shown(&rows), [("b", DOWNLOAD), ("a", GAME)]);
    }

    #[test]
    fn one_game_can_have_two_rows() {
        let mut rows = Vec::new();
        step(&mut rows, &[("a", GAME), ("a", DOWNLOAD)]);
        assert_eq!(shown(&rows), [("a", GAME), ("a", DOWNLOAD)]);
        // the game closed: its upload takes the game's row, not the download's
        step(&mut rows, &[("a", Work::SaveUpload), ("a", DOWNLOAD)]);
        assert_eq!(shown(&rows), [("a", Work::SaveUpload), ("a", DOWNLOAD)]);
    }

    #[test]
    fn a_line_changes_with_its_details() {
        let mut rows = Vec::new();
        step(&mut rows, &[("a", DOWNLOAD)]);
        let zip = Work::Download { resumes: false };
        assert!(step(&mut rows, &[("a", zip)]));
        assert_eq!(shown(&rows), [("a", zip)]);
        assert_ne!(zip.line(), DOWNLOAD.line());
        assert_ne!(
            GAME.line(),
            Work::Game {
                uploads_save: false
            }
            .line()
        );
    }

    #[test]
    fn every_line_is_translated() {
        for work in [
            GAME,
            Work::Game {
                uploads_save: false,
            },
            Work::SaveUpload,
            Work::SaveRestore,
            Work::Move,
            Work::Extraction,
            Work::Ps4Package,
            DOWNLOAD,
            Work::Download { resumes: false },
            Work::Finished,
        ] {
            for language in hydra_i18n::big_picture::languages().filter(|l| *l != "en") {
                assert_ne!(
                    hydra_i18n::big_picture::translate_exact(language, work.line()),
                    work.line(),
                    "{language}"
                );
            }
        }
    }
}
