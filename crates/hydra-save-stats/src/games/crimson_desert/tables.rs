//! The main story: its 39 quest keys with the chapter each belongs to, and
//! the chapter titles.
//!
//! The keys and their quest group (1000 + chapter) are facts from the game's
//! quest table as NattKh's community `quest_database.json` lists them (its
//! "Main Story" category). Group 1000 is the prologue and 1013 the epilogue:
//! their quests are the ones the public walkthroughs place in the prologue
//! ("Ambush", "Unknown Space") and the epilogue ("Journey's End"), and the
//! groups in between match the twelve chapters' titles. Checked on real
//! saves: a player's main quests complete group by group, and the quest
//! the save shows as current always belongs to the group in progress.
//!
//! The titles are the ones two walkthroughs (Shacknews' main mission list,
//! PowerPyx's main quest walkthrough) give, word for word, for the prologue,
//! chapters 1 to 12 and the epilogue. PowerPyx also lists each chapter's
//! quests: every chapter has as many as the group with its number (two in
//! the prologue, "Ambush" and "Unknown Space", up to six in chapter 9), and
//! the quests NattKh's table names by title ("Golden Greed"'s "Unexpected
//! Gift", chapter 12's "The Void") are in the chapter of their group, so a
//! group's number is its chapter's.

/// Main story quests and their chapter (0 = prologue, 13 = epilogue), by key.
pub const MAIN_QUESTS: &[(u32, u8)] = &[
    (10001, 0),
    (1000004, 2),
    (1000009, 7),
    (1000027, 1),
    (1000099, 7),
    (1000112, 6),
    (1000118, 5),
    (1000123, 0),
    (1000135, 11),
    (1000139, 12),
    (1000142, 4),
    (1000180, 8),
    (1000212, 9),
    (1000267, 2),
    (1000281, 6),
    (1000292, 9),
    (1000305, 9),
    (1000319, 9),
    (1000354, 9),
    (1000355, 9),
    (1000358, 13),
    (1000509, 1),
    (1000579, 7),
    (1000597, 7),
    (1000724, 5),
    (1000725, 8),
    (1000726, 12),
    (1000741, 11),
    (1000767, 10),
    (1000776, 10),
    (1000781, 6),
    (1001048, 3),
    (1001076, 8),
    (1001216, 4),
    (10011000, 2),
    (10029000, 3),
    (10040400, 4),
    (10060100, 6),
    (11006000, 3),
];

/// Main story quests in all.
pub const MAIN_QUEST_COUNT: usize = MAIN_QUESTS.len();

/// The epilogue's quest, "Journey's End": done means the story is finished.
pub const FINAL_QUEST: u32 = 1000358;

/// The epilogue's chapter number, after the prologue (0) and chapters 1 to
/// 12.
pub const LAST_CHAPTER: u8 = 13;

/// Chapter titles, prologue to epilogue.
const CHAPTER_TITLES: [&str; LAST_CHAPTER as usize + 1] = [
    "Dead of Night",
    "The First Encounter",
    "Golden Greed",
    "Howling Hill",
    "The Price of Knowledge",
    "Guest Unbidden",
    "Cracks in the Shield",
    "Homecoming",
    "Blood Coronation",
    "The Sage of the Desert",
    "Counterattack",
    "Truth and Reality",
    "The Abyss",
    "Journey's End",
];

pub fn chapter_of(quest: u32) -> Option<u8> {
    MAIN_QUESTS
        .binary_search_by_key(&quest, |&(key, _)| key)
        .ok()
        .map(|index| MAIN_QUESTS[index].1)
}

/// The title of a chapter from 0 to 13 (higher reads as the epilogue).
pub fn chapter_title(chapter: u8) -> &'static str {
    CHAPTER_TITLES[usize::from(chapter.min(LAST_CHAPTER))]
}
