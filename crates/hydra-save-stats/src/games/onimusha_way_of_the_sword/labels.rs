//! English achievement names, by internal name: boyl/onimusha-achievement-tracker
//! (MIT) `catalog.lua`, taken from the game's Steam achievement text. No
//! permissive source gives English item or charm names, so those keep their
//! internal names only, except the six Lion Dog sword skins below. Sorted by
//! internal name.

pub const ACHIEVEMENTS: &[(&str, &str)] = &[
    ("ACHIEVEMENT_001", "Peerless"),
    ("ACHIEVEMENT_002", "Onimusha Showdown"),
    ("ACHIEVEMENT_003", "Get Stuffed"),
    ("ACHIEVEMENT_004", "Twisted Fates"),
    ("ACHIEVEMENT_005", "Howling Wind"),
    ("ACHIEVEMENT_006", "Dokyo's Fixation"),
    ("ACHIEVEMENT_007", "Benkei: Out, but Not Down"),
    ("ACHIEVEMENT_008", "Crashing Lightning"),
    ("ACHIEVEMENT_009", "Wide Awake"),
    ("ACHIEVEMENT_010", "The Perfect Storm"),
    ("ACHIEVEMENT_011", "We Done Here?"),
    ("ACHIEVEMENT_012", "End This Madness"),
    ("ACHIEVEMENT_013", "Baited by Benkei"),
    ("ACHIEVEMENT_014", "Truly, Thank You"),
    ("ACHIEVEMENT_015", "Mystery Solved"),
    ("ACHIEVEMENT_016", "Demystified"),
    ("ACHIEVEMENT_017", "Life-Saver"),
    ("ACHIEVEMENT_018", "No Job Too Small"),
    ("ACHIEVEMENT_019", "Serves You Right"),
    ("ACHIEVEMENT_020", "Citizen Savior"),
    ("ACHIEVEMENT_021", "Selfish Selflessness"),
    ("ACHIEVEMENT_022", "No Dog Left Behind"),
    ("ACHIEVEMENT_023", "For the Love of Dog"),
    ("ACHIEVEMENT_024", "Genma-ologist"),
    ("ACHIEVEMENT_025", "True Onimusha"),
    ("ACHIEVEMENT_026", "Second Helping"),
    ("ACHIEVEMENT_027", "Glutton for Punishment"),
    ("ACHIEVEMENT_028", "The Winding Way of the Sword"),
    ("ACHIEVEMENT_029", "Well-Rounded"),
    ("ACHIEVEMENT_030", "Looking Sharp"),
    ("ACHIEVEMENT_031", "Dressed to Kill"),
    ("ACHIEVEMENT_032", "Oni Armory"),
    ("ACHIEVEMENT_033", "Health Is Wealth"),
    ("ACHIEVEMENT_034", "Medical Marvel"),
    ("ACHIEVEMENT_035", "A Real Charmer"),
    ("ACHIEVEMENT_036", "Charmed Life"),
    ("ACHIEVEMENT_037", "Burning Blade"),
    ("ACHIEVEMENT_038", "Stop Motion"),
    ("ACHIEVEMENT_039", "Wielder of Oni Armaments"),
    ("ACHIEVEMENT_040", "Oni's Oni"),
    ("ACHIEVEMENT_041", "Brutalist"),
    ("ACHIEVEMENT_042", "Flow State"),
    ("ACHIEVEMENT_043", "Silent Violence"),
    ("ACHIEVEMENT_044", "Pinch Hitter"),
    ("ACHIEVEMENT_045", "Deadeye"),
    ("ACHIEVEMENT_046", "Winning Is What Matters"),
    ("ACHIEVEMENT_047", "Untouchable"),
    ("ACHIEVEMENT_048", "Coming Through!"),
    ("ACHIEVEMENT_049", "Helm Splitter"),
    ("ACHIEVEMENT_050", "Get This Thing Off Me"),
    ("ACHIEVEMENT_051", "Berserker"),
    ("ACHIEVEMENT_052", "Genma Griller"),
];

/// The sword skins Lady Murasaki gives for every six Lion Dogs reported, by
/// internal name. The names and thresholds are the guides' (Sakurahime at 6,
/// Shishioh 12, Myogo 18, Ura-giri 24, Mooncrossed 30, Kikoku 36; facts
/// only). Which id is which comes from real saves: on 39 of 40 accounts,
/// `Cosmetics` holds `SWORDSKIN_00` up to `_<k-1>` and no other of the six,
/// where `k` is the most Lion Dogs a slot has reported
/// (`ReportSubMysteryFlags`) divided by six. The 40th holds every skin and
/// has no slot that reported any.
pub const SWORD_SKINS: &[(&str, &str)] = &[
    ("SWORDSKIN_00", "Sakurahime"),
    ("SWORDSKIN_01", "Shishioh"),
    ("SWORDSKIN_02", "Myogo"),
    ("SWORDSKIN_03", "Ura-giri"),
    ("SWORDSKIN_04", "Mooncrossed"),
    ("SWORDSKIN_05", "Kikoku"),
];
