//! The achievements page's search, status filter, sort and set grouping,
//! and its number formats.
//!
//! Most of it is shared with the main window (`hydra_core::achievement_list`):
//! the status and sort options, the key, the concealment and status counts,
//! the set key, the set grouping and list entries, the unlock percentage,
//! and the filter and sort, with Big Picture's search normalization
//! (`SearchNormalization::Nfd`: NFD minus the diacritics; the main window
//! passes `CharMap`, and the two differ on letters such as "Ł"); the unlock
//! date is `hydra_i18n::date`'s. What stays here: the references over the
//! shared indices, and the progress percentage of the set headers.

use std::collections::{BTreeSet, HashMap, HashSet};

use hydra_core::achievement_list::{self as shared, SearchNormalization};
use hydra_core::achievements::{Achievement, AchievementSet};

pub use hydra_core::achievement_list::{Sort, Status, is_concealed, key, set_key, status_counts};

/// [`filter_and_sort_with`] with no search and nothing concealed.
pub fn filter_and_sort(list: &[Achievement], status: Status, sort: Sort) -> Vec<&Achievement> {
    filter_and_sort_with(list, "", status, sort, |_| false)
}

/// One fraction digit at most, "<0.1%" below 0.1.
pub fn format_unlock_percentage(percentage: f64) -> String {
    shared::format_percentage(percentage, "en")
}

/// A 2-digit day and month and the short time, joined by " · " (local
/// time). English is "04/26/2024 · 3:10 AM"; Russian puts dots between the
/// date's parts; the other languages are day first, 24 hours.
pub fn format_unlock_date_time(language: &str, ms: i64) -> String {
    hydra_i18n::date::format_achievement_unlock(language, ms)
}

/// The set header's and the summary's percentage: "0%", a whole number as
/// it is, else one decimal.
pub fn format_progress_percentage(percentage: f64) -> String {
    if percentage == 0. || percentage.fract() == 0. {
        format!("{percentage:.0}%")
    } else {
        format!("{percentage:.1}%")
    }
}

/// `hydra_core::achievement_list::filter_and_sort` with Big Picture's `Nfd`
/// search: the status filter and the search (on the display name and
/// description, never on a concealed one), then the stable sort, as
/// references.
pub fn filter_and_sort_with<'a>(
    list: &'a [Achievement],
    search: &str,
    status: Status,
    sort: Sort,
    is_concealed: impl Fn(&Achievement) -> bool,
) -> Vec<&'a Achievement> {
    shared::filter_and_sort(
        list,
        search,
        status,
        sort,
        is_concealed,
        SearchNormalization::Nfd,
    )
    .into_iter()
    .map(|i| &list[i])
    .collect()
}

/// One entry of the list.
pub enum Entry<'a> {
    Set {
        key: String,
        set: Option<&'a AchievementSet>,
        total: usize,
        unlocked: usize,
        expanded: bool,
    },
    Achievement(&'a Achievement),
}

/// With fewer than two sets the visible list as it is; otherwise the sets by
/// order then id (the ones without a set last), each header followed by its
/// visible rows unless collapsed.
pub fn entries<'a>(
    all: &'a [Achievement],
    visible: &[&'a Achievement],
    collapsed: &BTreeSet<String>,
) -> Vec<Entry<'a>> {
    // the main window's grouping, over indices into `all`
    let Some(groups) = shared::group_by_set(all) else {
        return visible.iter().map(|a| Entry::Achievement(a)).collect();
    };
    let index_of: HashMap<*const Achievement, usize> = all
        .iter()
        .enumerate()
        .map(|(i, a)| (a as *const Achievement, i))
        .collect();
    let visible_indices: Vec<usize> = visible
        .iter()
        .filter_map(|a| index_of.get(&(*a as *const Achievement)).copied())
        .collect();
    let sets = shared::visible_sets(&groups, &visible_indices, all, |a| a.unlocked);
    let collapsed: HashSet<String> = collapsed.iter().cloned().collect();
    // a set header's record, borrowed from the list (the first member's)
    let set_of = |key: &str| -> Option<&'a AchievementSet> {
        groups
            .iter()
            .find(|g| g.key == key)
            .and_then(|g| g.members.first())
            .and_then(|&i| all[i].set.as_ref())
    };
    shared::list_entries(Some(&sets), &visible_indices, &collapsed)
        .into_iter()
        .map(|entry| match entry {
            shared::Entry::Set { set, expanded } => {
                let group = &sets[set];
                Entry::Set {
                    key: group.key.clone(),
                    set: set_of(&group.key),
                    total: group.total,
                    unlocked: group.unlocked,
                    expanded,
                }
            }
            shared::Entry::Achievement(i) => Entry::Achievement(&all[i]),
        })
        .collect()
}
