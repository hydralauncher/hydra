//! The story missions, from the Townfall save editor's `missions.json`
//! (mbouron/townfall-save-editor, MIT-0), which takes them from the game's
//! own data. Two test missions in that table (998 `Persist_Test`, 889
//! `Test Cinematic`, order -1) are left out.
//!
//! Checked on real saves: the mission ids the saves use are exactly these
//! (plus the two test ids); the one `Active` mission always equals
//! `TimePlayed_CurrentMissionID`; its order is always the number of
//! `Completed` missions plus one; and the playable character matches the
//! mission's name (Zoe in the Zoe missions, Richard in Richard's).

/// `(mission id, story order, English name)`.
pub const MISSIONS: &[(u32, u32, &str)] = &[
    (1, 1, "Cold Open"),
    (3, 2, "Escape"),
    (5, 3, "A Connection"),
    (6, 4, "Searching For Zoe"),
    (7, 5, "Zoe: Rounds"),
    (10, 6, "Journey to Medical"),
    (40, 7, "Zoe: The Patient"),
    (11, 8, "Many Into One"),
    (12, 9, "Begin Again"),
    (13, 10, "Missing Parts"),
    (14, 11, "Inside CEG HQ"),
    (8, 12, "Richard: Getting Inside"),
    (17, 13, "Richard: Another Attempt"),
    (18, 14, "Fix This"),
    (21, 15, "Trying Again"),
    (23, 16, "Eraser"),
    (29, 17, "Returning"),
    (34, 18, "Ending"),
    (35, 19, "End Credits"),
];

/// `(story order, name)` of a mission id.
pub fn mission(id: u32) -> Option<(u32, &'static str)> {
    MISSIONS
        .iter()
        .find(|(mission, _, _)| *mission == id)
        .map(|&(_, order, name)| (order, name))
}
