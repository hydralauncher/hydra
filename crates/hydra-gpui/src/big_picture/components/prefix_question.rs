//! "Use this game's older folder?": what the question before a launch and the
//! one in the game settings show (`services::epic_prefix`).

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div};

use super::exact;
use super::tv_dialog::{Sizes, TvButton, paragraph};
use super::tv_section::small_text;
use crate::app::tr;
use crate::big_picture::nav::Handler;
use crate::services::epic_prefix::{Folder, Repair};

/// The button that changes nothing, which B does too.
pub const KEEP: &str = "Keep current folder";

/// Both folders with their dates, and what an answer does.
pub fn content(repair: &Repair, sizes: &Sizes) -> Vec<AnyElement> {
    let folder = |name: &str, folder: &Folder| {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(small_text(tr(name), sizes))
            .child(paragraph(folder.path.clone(), sizes))
            .child(small_text(folder.changed_text(), sizes))
            .into_any_element()
    };
    vec![
        paragraph(tr("game_details.epic_prefix_question"), sizes),
        folder("game_details.epic_prefix_current", &repair.current),
        folder("game_details.epic_prefix_older", &repair.older),
        paragraph(tr("game_details.epic_prefix_question_saves"), sizes),
    ]
}

/// Keep, then use the older folder; `choose` gets whether it is the older.
pub fn buttons(ids: (&str, &str), choose: impl Fn(bool) -> Handler) -> Vec<TvButton> {
    vec![
        TvButton::new(ids.0, exact(KEEP)).on_click(choose(false)),
        TvButton::new(ids.1, tr("game_details.epic_prefix_use_older")).on_click(choose(true)),
    ]
}
