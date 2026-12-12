//! Resident Evil 4 (2023 remake), Steam app 2050650, with Separate Ways and
//! The Mercenaries.
//!
//! Saves live in `win64_save/`: `data00-1.bin` (system: clears, best
//! records, challenges, Extra Content shop, castellans, shooting gallery and
//! Mercenaries bests, unlocks), `data000.bin` (main-story auto save),
//! `data001Slot.bin`-`data020Slot.bin` (main-story slots),
//! `data100Slot.bin` (Separate Ways auto save) and `data101Slot.bin` up
//! (Separate Ways slots). The game writes no save date into a file, so slots
//! carry the file's modification time.
//!
//! Every file is a "Lime" DSSS container (see `formats::re_engine_lime`):
//! AES-128-OFB with a key bound to the Steam account. The key comes from the
//! account the snapshot names when it opens the file, otherwise from the key
//! fragments the file carries. The body is an object tree of the game's
//! manager save classes (see `formats::re_engine_tree`), found by the
//! murmur3 hash of their type and field names.
//!
//! Sources (facts re-implemented, licenses noted):
//! - mi5hmash/LimebrellaSharp (MIT): the Lime container and key scheme.
//!   <https://github.com/mi5hmash/LimebrellaSharp>
//! - kvasszn/ree-save-editor (GPL-3.0, facts only): the object tree layout,
//!   and its RE4 RSZ and enum dumps (`rszre4.json`, `enumsre4.json`, data
//!   dumped from the game) for every type, field and enum name.
//!   <https://github.com/kvasszn/ree-save-editor>
//! - biorand/re4r (MIT): the 326 item ids, item families, two item names
//!   and the case upgrade sizes. <https://github.com/biorand/re4r>
//! - SirCabby/RE4CabbyCodes (GPL-3.0, facts only): the game's caps on
//!   pesetas, spinels, save count, chapter counters, the run clock and the
//!   Mercenaries score; the English item names and each item's footprint
//!   in the attache case (its `items.h`, generated from the game's item
//!   catalog). <https://github.com/SirCabby/RE4CabbyCodes>
//! - Fandom wiki, Game8, PowerPyx and Evil Resource (facts only): stage and
//!   character order of The Mercenaries, request, gallery and charm counts,
//!   the case upgrade sizes and the attache case skin perks (Evil Resource
//!   quotes each case's in-game description).
//!   <https://www.evilresource.com/resident-evil-4-remake/equipment>
//! - Chapter numbering, the play-time formula, the current-chapter rule,
//!   every upgrade category, the case grid sizes, `SlotIndex` order (row,
//!   then column) and the turned footprint were checked on the corpus.

mod document;
mod read;
mod tables;

use crate::formats::re_engine_lime::{self, Secret};
use crate::formats::re_engine_tree;
use crate::{Game, SaveFile};

use document::{Document, FileCheck, FileKind, KeySource};

pub const GAME: Game = Game {
    slug: "resident-evil-4-remake",
    contract_version: 1,
    steam_app_ids: &["2050650"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// More save files than any real profile has (1 system, 2 auto saves, 30
/// slots); the rest are ignored.
const MAX_FILES: usize = 64;
/// The plain body starts at this file offset; the tree aligns from the file
/// start.
const BODY_BASE: usize = 0x10;
/// The largest save seen is about 4 MiB; anything far beyond is not a save.
/// 16 MiB keeps the segment count under the document's bound of 4096.
const MAX_FILE_LEN: u64 = 16 * 1024 * 1024;

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    serde_json::to_value(document(files)?).ok()
}

/// What a file name says the file is: kind and save number.
fn classify(name: &str) -> Option<(FileKind, u32)> {
    let name = name.to_ascii_lowercase();
    let stem = name.strip_prefix("data")?.strip_suffix(".bin")?;
    if stem == "00-1" {
        return Some((FileKind::System, 0));
    }
    let digits = stem.strip_suffix("slot").unwrap_or(stem);
    if digits.len() != 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number: u32 = digits.parse().ok()?;
    let kind = match number {
        0 => FileKind::AutoSave,
        1..=99 => FileKind::Slot,
        100 => FileKind::SeparateWaysAutoSave,
        _ => FileKind::SeparateWaysSlot,
    };
    Some((kind, number))
}

/// Secrets tried so far in this snapshot: each store id once, and every
/// secret the key fragments gave (one account usually writes every file).
#[derive(Default)]
struct Keys {
    store: Vec<(String, Option<Secret>)>,
    found: Vec<Secret>,
}

impl Keys {
    fn store_secret(&mut self, id: &str) -> Option<Secret> {
        if let Some((_, secret)) = self.store.iter().find(|(known, _)| known == id) {
            return *secret;
        }
        let secret = re_engine_lime::secret_from_account(id);
        self.store.push((id.to_owned(), secret));
        secret
    }
}

fn document(files: &[SaveFile]) -> Option<Document> {
    let mut candidates: Vec<(&SaveFile, FileKind, u32)> = files
        .iter()
        .filter_map(|file| {
            let (kind, number) = classify(file.file_name())?;
            Some((file, kind, number))
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by(|a, b| (a.2, &a.0.relative_path).cmp(&(b.2, &b.0.relative_path)));
    candidates.truncate(MAX_FILES);

    let mut document = Document::default();
    let mut keys = Keys::default();
    let mut systems = Vec::new();
    for (file, kind, number) in candidates {
        let mut check = FileCheck {
            file: file.relative_path.clone(),
            kind,
            file_modified_at_ms: file.modified_at_ms,
            container_valid: false,
            footer_valid: false,
            key_source: None,
            store_account_matches: None,
            segments: 0,
            segments_valid: 0,
            tree_valid: false,
            validate: None,
        };
        let bytes = file
            .read_prefix(MAX_FILE_LEN + 1)
            .ok()
            .filter(|bytes| bytes.len() as u64 <= MAX_FILE_LEN);
        let container = bytes.as_deref().and_then(re_engine_lime::parse);
        if let Some(container) = container {
            check.container_valid = true;
            check.footer_valid = container.footer_valid;
            let mut secret = None;
            if let Some(id) = &file.store_user_id
                && let Some(store) = keys.store_secret(id)
            {
                let matches = container.accepts(store);
                check.store_account_matches = Some(matches);
                if matches {
                    secret = Some((store, KeySource::StoreUserId));
                }
            }
            if secret.is_none() {
                secret = keys
                    .found
                    .iter()
                    .copied()
                    .find(|known| container.accepts(*known))
                    .or_else(|| {
                        let found = container.secret_from_fragments()?;
                        keys.found.push(found);
                        Some(found)
                    })
                    .map(|found| (found, KeySource::KeyFragments));
            }
            if let Some((secret, source)) = secret {
                check.key_source = Some(source);
                let plain = container.decrypt(secret);
                check.segments = plain.segments;
                check.segments_valid = plain.segments_valid;
                if let Some(objects) = re_engine_tree::parse_objects(&plain.body, BODY_BASE) {
                    let sections = read::Sections::new(&objects);
                    check.validate = sections.validate();
                    let is_system = sections.is_system();
                    check.tree_valid = is_system == (kind == FileKind::System);
                    if check.tree_valid {
                        if is_system {
                            systems.push(read::system(
                                &sections,
                                file.relative_path.clone(),
                                file.modified_at_ms,
                            ));
                        } else {
                            document.slots.push(read::slot(
                                &sections,
                                read::SlotFile {
                                    file: file.relative_path.clone(),
                                    modified: file.modified_at_ms,
                                    number,
                                },
                            ));
                        }
                    }
                }
            }
        }
        document.integrity.files.push(check);
    }

    let integrity = &mut document.integrity;
    integrity.files_checked = integrity.files.len() as u32;
    integrity.files_valid = integrity
        .files
        .iter()
        .filter(|check| {
            check.container_valid
                && check.footer_valid
                && check.key_source.is_some()
                && check.segments_valid == check.segments
                && check.tree_valid
        })
        .count() as u32;
    integrity.checksum_valid = integrity.files_valid == integrity.files_checked;
    // Copies of the system file from several emulator folders: keep the newest.
    document.system = systems
        .into_iter()
        .max_by_key(|system| system.file_modified_at_ms);
    Some(document)
}
