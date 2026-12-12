//! The journal: `CJournalManager > JActiveEntries`, one
//! `SJournalEntryStatus` per unlocked entry:
//!
//! ```text
//! BS SJournalEntryStatus
//!   BS path   (guid CGUID, resource String, flags Uint8) per level
//!   VL status EJournalStatus   JS_Active / JS_Success / JS_Failed / JS_Inactive
//!   VL JEntryUnread Bool
//! ```
//!
//! Level 1 is a category file (`gameplay\journal\quests\questact1.journal`),
//! level 2 a quest, creature or character file; deeper levels are phases
//! and objectives and leave `resource` empty (same file as the parent).

use super::doc::{Content, EntryStatus, QuestKind};
use super::payload::{Save, Tag};

pub struct Entry {
    /// Category file path (level 1).
    pub category: String,
    /// File path of the level-2 entry, when the entry is that deep.
    pub file: Option<String>,
    /// GUID of the level-2 entry.
    pub guid: Option<[u8; 16]>,
    pub depth: u32,
    pub status: Option<EntryStatus>,
}

pub fn entries(save: &Save) -> Option<Vec<Entry>> {
    let manager = save.top("CJournalManager")?;
    let active = save.child(manager, "JActiveEntries")?;
    let mut out = Vec::new();
    for entry in save.children(Some(active)) {
        if save.tag(entry) != Tag::Block || save.name(entry) != "SJournalEntryStatus" {
            continue;
        }
        let mut record = Entry {
            category: String::new(),
            file: None,
            guid: None,
            depth: 0,
            status: None,
        };
        let mut guid = None;
        for child in save.children(Some(entry)) {
            match (save.tag(child), save.name(child)) {
                (Tag::Block, "path") => {
                    for part in save.children(Some(child)) {
                        match save.name(part) {
                            "guid" => guid = save.value(part).try_into().ok(),
                            "resource" => {
                                record.depth += 1;
                                let resource = save.string_of(part).unwrap_or_default();
                                if record.depth == 1 {
                                    record.category = resource;
                                } else if record.depth == 2 {
                                    record.guid = guid;
                                    if !resource.is_empty() {
                                        record.file = Some(resource);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                (Tag::Var, "status") => {
                    record.status = save.cname_of(child).and_then(status);
                }
                _ => {}
            }
        }
        out.push(record);
    }
    Some(out)
}

fn status(name: &str) -> Option<EntryStatus> {
    Some(match name {
        "JS_Active" => EntryStatus::Active,
        "JS_Success" => EntryStatus::Success,
        "JS_Failed" => EntryStatus::Failed,
        "JS_Inactive" => EntryStatus::Inactive,
        _ => return None,
    })
}

/// File stem of a backslash path: `...\questact1.journal` -> `questact1`.
pub fn stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.split_once('.').map_or(file, |(stem, _)| stem).trim()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Quests,
    Bestiary,
    Characters,
    Storybook,
    Tutorial,
    Glossary,
    Other,
}

pub fn section(category: &str) -> Section {
    let lower = category.to_ascii_lowercase().replace('/', "\\");
    if lower.contains("\\journal\\quests\\") {
        Section::Quests
    } else if lower.contains("\\journal\\bestiary\\") {
        Section::Bestiary
    } else if lower.contains("\\journal\\characters\\") {
        Section::Characters
    } else if lower.contains("\\journal\\storybook\\") {
        Section::Storybook
    } else if lower.contains("\\journal\\tutorial\\") {
        Section::Tutorial
    } else if lower.contains("\\journal\\glossary\\") {
        Section::Glossary
    } else {
        Section::Other
    }
}

pub fn content(category: &str) -> Content {
    let lower = category.to_ascii_lowercase().replace('/', "\\");
    if lower.starts_with("gameplay\\") {
        Content::Base
    } else if lower.starts_with("dlc\\ep1\\") {
        Content::HeartsOfStone
    } else if lower.starts_with("dlc\\bob\\") {
        Content::BloodAndWine
    } else if lower.starts_with("dlc\\dlc") {
        Content::FreeDlc
    } else {
        Content::Other
    }
}

/// Quest kind from its category file, then from the quest id prefix for
/// the mixed categories.
pub fn kind(category_stem: &str, quest: &str) -> QuestKind {
    match category_stem {
        "questactprologue" | "questact1" | "questact2" | "questact3" | "questactepilogue"
        | "bobmainquests" => {
            return QuestKind::Main;
        }
        "sidequests" | "bobsidequests" => return QuestKind::Secondary,
        "minorquests" | "bobminorquests" => return QuestKind::Minor,
        "bobmonsterhunts" => return QuestKind::Contract,
        "tresurehuntings" => return QuestKind::TreasureHunt,
        "gwintquests" => return QuestKind::Gwent,
        "livingworld" | "boblw" => return QuestKind::LivingWorld,
        _ => {}
    }
    let id = quest.to_ascii_lowercase();
    let digits_after = |prefix: &str| {
        id.strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    if digits_after("mh") {
        QuestKind::Contract
    } else if digits_after("th") {
        QuestKind::TreasureHunt
    } else if id.starts_with("cg") || id.contains("gwent") || id.contains("gwint") {
        QuestKind::Gwent
    } else if digits_after("hr") || id.contains("horserace") {
        QuestKind::HorseRace
    } else if digits_after("ff") || id.contains("fistfight") {
        QuestKind::Fistfight
    } else if id.contains("poi") {
        QuestKind::PlaceOfInterest
    } else if digits_after("sq") {
        QuestKind::Secondary
    } else if digits_after("mq") || id.starts_with("dlcmq") {
        QuestKind::Minor
    } else if digits_after("q") {
        QuestKind::Main
    } else if digits_after("lw") {
        QuestKind::LivingWorld
    } else {
        QuestKind::Other
    }
}
