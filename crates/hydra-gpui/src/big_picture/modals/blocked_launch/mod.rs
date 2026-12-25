//! What Big Picture shows when a game doesn't start: the save conflict
//! ([`conflict`]), a failed Epic launch ([`epic`]) and, through `game_settings::cloud_modals`, the save
//! folder and battery save questions.
//!
//! Every dialog opens with the focus on a button that changes nothing, and
//! asks again before it replaces a save.

pub(in crate::big_picture) mod conflict;
pub(crate) mod epic;

use gpui::{App, SharedString};

use crate::app::tr;
use crate::big_picture::components::exact;
use crate::big_picture::nav;

/// The question a blocked launch asks, from the game page's link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::big_picture) enum Link {
    Conflict,
    PathApproval,
    /// "local" or "legacy".
    Battery(&'static str),
}

/// The links' search parameters.
pub(in crate::big_picture) const PARAMS: [&str; 3] = [
    "openCloudSaveConflict",
    "openCloudSavePathApproval",
    "openCloudSaveBatteryConflict",
];

impl Link {
    pub(in crate::big_picture) fn from_search(search: &str) -> Option<Link> {
        let [conflict, approval, battery] =
            PARAMS.map(|name| crate::big_picture::router::search_param(search, name));
        if conflict.as_deref() == Some("1") {
            Some(Link::Conflict)
        } else if approval.as_deref() == Some("1") {
            Some(Link::PathApproval)
        } else {
            match battery.as_deref() {
                Some("local") => Some(Link::Battery("local")),
                Some("legacy") => Some(Link::Battery("legacy")),
                _ => None,
            }
        }
    }
}

fn t(key: &str) -> SharedString {
    exact(&tr(&format!("game_details.{key}")))
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Starts the game again once what stopped it is settled.
pub(in crate::big_picture) fn play(shop: &str, object_id: &str, cx: &mut App) {
    nav::audio::play(nav::audio::Cue::Launch);
    let classic = (shop == "launchbox")
        .then(|| {
            crate::big_picture::library::games()
                .iter()
                .find(|game| game.shop() == shop && game.object_id() == object_id)
                .cloned()
        })
        .flatten();
    match classic {
        // Big Picture's own disc choice and launch messages
        Some(game) => crate::big_picture::pages::play_classics(&game, cx),
        None => crate::services::games::play(shop, object_id, cx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_names_the_question() {
        let link = |search: &str| Link::from_search(search);
        assert_eq!(
            link("?title=A&openCloudSaveConflict=1"),
            Some(Link::Conflict)
        );
        assert_eq!(
            link("?openCloudSavePathApproval=1"),
            Some(Link::PathApproval)
        );
        assert_eq!(
            link("?openCloudSaveBatteryConflict=legacy"),
            Some(Link::Battery("legacy"))
        );
        assert_eq!(link("?openCloudSaveBatteryConflict=1"), None);
        assert_eq!(link("?title=A"), None);
    }
}
