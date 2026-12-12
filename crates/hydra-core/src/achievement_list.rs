//! The achievements page's search, status filter, sorting, set groups and
//! number formatting.

use crate::achievements::Achievement;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    MostCommon,
    MostRare,
    RecentlyUnlocked,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::MostCommon, Sort::MostRare, Sort::RecentlyUnlocked];

    /// The sort's id, as `parse` reads it.
    pub fn as_str(self) -> &'static str {
        match self {
            Sort::MostCommon => "most_common",
            Sort::MostRare => "most_rare",
            Sort::RecentlyUnlocked => "recently_unlocked",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "most_rare" => Sort::MostRare,
            "recently_unlocked" => Sort::RecentlyUnlocked,
            _ => Sort::MostCommon,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    All,
    Unlocked,
    Locked,
}

impl Status {
    pub const ALL: [Status; 3] = [Status::All, Status::Unlocked, Status::Locked];

    /// The filter's id, as `parse` reads it.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::All => "all",
            Status::Unlocked => "unlocked",
            Status::Locked => "locked",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "unlocked" => Status::Unlocked,
            "locked" => Status::Locked,
            _ => Status::All,
        }
    }
}

/// An achievement's id: its canonical id, else its name.
pub fn key(achievement: &Achievement) -> &str {
    achievement
        .canonical_id
        .as_deref()
        .unwrap_or(&achievement.name)
}

/// A hidden achievement still locked, while hidden ones aren't shown.
pub fn is_concealed(achievement: &Achievement, show_hidden: bool) -> bool {
    achievement.hidden && !achievement.unlocked && !show_hidden
}

/// The status filter's counts: (all, unlocked, locked)
pub fn status_counts(achievements: &[Achievement]) -> (usize, usize, usize) {
    let unlocked = achievements.iter().filter(|a| a.unlocked).count();
    (achievements.len(), unlocked, achievements.len() - unlocked)
}

/// How a window's achievement search folds text. The two windows differ:
/// they part on letters with no canonical decomposition, such as "ß" (kept
/// by both) and "Ł" (Big Picture keeps "ł", the main window folds it to "l").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchNormalization {
    /// Big Picture: NFD, `\p{Diacritic}` out, lower case.
    Nfd,
    /// The main window: the character map of `library::search_key`, lower
    /// case.
    CharMap,
}

/// `\p{Diacritic}` after NFD: the combining marks, the spacing accents of
/// Latin-1 and the spacing modifier letters.
fn is_diacritic(c: char) -> bool {
    unicode_normalization::char::is_combining_mark(c)
        || matches!(
            c,
            '^' | '`' | '\u{a8}' | '\u{af}' | '\u{b4}' | '\u{b7}' | '\u{b8}' | '\u{2b0}'
                ..='\u{2ff}'
        )
}

/// Folds `text` for a search, in the window's `mode`.
pub fn normalize_search_text(text: &str, mode: SearchNormalization) -> String {
    match mode {
        SearchNormalization::Nfd => {
            use unicode_normalization::UnicodeNormalization;
            text.nfd()
                .filter(|c| !is_diacritic(*c))
                .collect::<String>()
                .to_lowercase()
        }
        SearchNormalization::CharMap => crate::library::search_key(text),
    }
}

fn rarity_score(a: &Achievement) -> Option<f64> {
    a.global_unlock_percentage.map(|p| 100.0 - p)
}

fn points_score(a: &Achievement) -> Option<f64> {
    a.points.map(|p| p as f64)
}

fn compare_scores(a: Option<f64>, b: Option<f64>, sort: Sort) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => {
            let (x, y) = if sort == Sort::MostRare {
                (b, a)
            } else {
                (a, b)
            };
            x.partial_cmp(&y).unwrap_or(Ordering::Equal)
        }
    }
}

/// The achievements the search and status filter keep: indices into
/// `achievements`, in display order. `concealed` says whether a row shows as
/// "Hidden achievement" (it then never matches a search); `mode` is the
/// window's search normalization.
pub fn filter_and_sort(
    achievements: &[Achievement],
    search: &str,
    status: Status,
    sort: Sort,
    concealed: impl Fn(&Achievement) -> bool,
    mode: SearchNormalization,
) -> Vec<usize> {
    let normalize = |text: &str| normalize_search_text(text, mode);
    let needle = normalize(search.trim());
    // rarity: percentages when any row has one, else points
    let score: fn(&Achievement) -> Option<f64> = if achievements
        .iter()
        .any(|a| a.global_unlock_percentage.is_some())
    {
        rarity_score
    } else {
        points_score
    };
    let by_rarity = |a: &Achievement, b: &Achievement, sort: Sort| {
        compare_scores(score(a), score(b), sort)
            .then_with(|| compare_scores(points_score(a), points_score(b), sort))
    };
    let mut visible: Vec<usize> = (0..achievements.len())
        .filter(|&i| {
            let a = &achievements[i];
            let status_ok = match status {
                Status::All => true,
                Status::Unlocked => a.unlocked,
                Status::Locked => !a.unlocked,
            };
            let search_ok = needle.is_empty()
                || (!concealed(a)
                    && (normalize(&a.display_name).contains(&needle)
                        || normalize(&a.description).contains(&needle)));
            status_ok && search_ok
        })
        .collect();
    // sort_by is stable: equal rows keep their order
    visible.sort_by(|&i, &j| {
        let (a, b) = (&achievements[i], &achievements[j]);
        if sort == Sort::RecentlyUnlocked {
            if a.unlocked != b.unlocked {
                return if a.unlocked {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            if !a.unlocked {
                return by_rarity(a, b, Sort::MostCommon);
            }
            return b.unlock_time.unwrap_or(0).cmp(&a.unlock_time.unwrap_or(0));
        }
        by_rarity(a, b, sort)
    });
    visible
}

// ---- achievement sets ---------------------------------------------------

const NO_SET_KEY: &str = "none";

/// The key of an achievement's set (`none` without one).
pub fn set_key(achievement: &Achievement) -> String {
    achievement
        .set
        .as_ref()
        .map_or_else(|| NO_SET_KEY.to_string(), |s| s.id.to_string())
}

/// One set's achievements: indices into the full list.
#[derive(Clone, Debug, PartialEq)]
pub struct SetGroup {
    pub key: String,
    pub set: Option<crate::achievements::AchievementSet>,
    pub members: Vec<usize>,
}

/// The achievements grouped by set: None unless there are at least two sets;
/// sets by order then id, achievements without a set last.
pub fn group_by_set(achievements: &[Achievement]) -> Option<Vec<SetGroup>> {
    let mut groups: Vec<SetGroup> = Vec::new();
    for (index, achievement) in achievements.iter().enumerate() {
        let key = set_key(achievement);
        match groups.iter_mut().find(|g| g.key == key) {
            Some(group) => group.members.push(index),
            None => groups.push(SetGroup {
                key,
                set: achievement.set.clone(),
                members: vec![index],
            }),
        }
    }
    let without_set = groups
        .iter()
        .position(|g| g.set.is_none())
        .map(|i| groups.remove(i));
    if groups.len() < 2 {
        return None;
    }
    groups.sort_by(|a, b| {
        let (a, b) = (a.set.as_ref().unwrap(), b.set.as_ref().unwrap());
        a.order.cmp(&b.order).then(a.id.cmp(&b.id))
    });
    groups.extend(without_set);
    Some(groups)
}

/// A set with the achievements the filters keep.
#[derive(Clone, Debug, PartialEq)]
pub struct VisibleSet {
    pub key: String,
    pub set: Option<crate::achievements::AchievementSet>,
    pub total: usize,
    pub unlocked: usize,
    /// visible achievements of this set, in display order
    pub visible: Vec<usize>,
}

/// Each set with its visible achievements (empty sets dropped).
/// `unlocked` says whether an achievement counts as unlocked for the progress.
pub fn visible_sets(
    groups: &[SetGroup],
    visible: &[usize],
    achievements: &[Achievement],
    unlocked: impl Fn(&Achievement) -> bool,
) -> Vec<VisibleSet> {
    groups
        .iter()
        .map(|group| VisibleSet {
            key: group.key.clone(),
            set: group.set.clone(),
            total: group.members.len(),
            unlocked: group
                .members
                .iter()
                .filter(|&&i| unlocked(&achievements[i]))
                .count(),
            visible: visible
                .iter()
                .copied()
                .filter(|&i| set_key(&achievements[i]) == group.key)
                .collect(),
        })
        .filter(|g| !g.visible.is_empty())
        .collect()
}

/// A list row: a set header (index into the visible sets) or an achievement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Set { set: usize, expanded: bool },
    Achievement(usize),
}

/// The list's rows: headers followed by their achievements unless collapsed.
pub fn list_entries(
    sets: Option<&[VisibleSet]>,
    visible: &[usize],
    collapsed: &std::collections::HashSet<String>,
) -> Vec<Entry> {
    let Some(sets) = sets else {
        return visible.iter().map(|&i| Entry::Achievement(i)).collect();
    };
    let mut entries = Vec::new();
    for (index, set) in sets.iter().enumerate() {
        let expanded = !collapsed.contains(&set.key);
        entries.push(Entry::Set {
            set: index,
            expanded,
        });
        if expanded {
            entries.extend(set.visible.iter().map(|&i| Entry::Achievement(i)));
        }
    }
    entries
}

/// Whether the app's language writes decimals with a comma.
fn decimal_comma(language: &str) -> bool {
    let base = language
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_lowercase();
    matches!(
        base.as_str(),
        "pt" | "es"
            | "fr"
            | "de"
            | "it"
            | "ru"
            | "pl"
            | "tr"
            | "hu"
            | "uk"
            | "cs"
            | "da"
            | "nb"
            | "sv"
            | "fi"
            | "nl"
            | "ro"
            | "be"
            | "kk"
            | "bg"
            | "id"
            | "et"
            | "ca"
            | "sk"
            | "sl"
            | "hr"
            | "sr"
            | "lt"
            | "lv"
    )
}

fn format_number(value: f64, language: &str) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    let text = if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.1}")
    };
    if decimal_comma(language) {
        text.replace('.', ",")
    } else {
        text
    }
}

/// An unlock percentage: one decimal at most, "<0.1%" for tiny shares.
pub fn format_percentage(percentage: f64, language: &str) -> String {
    if percentage > 0.0 && percentage < 0.1 {
        return format!("<{}%", format_number(0.1, language));
    }
    format!("{}%", format_number(percentage, language))
}
