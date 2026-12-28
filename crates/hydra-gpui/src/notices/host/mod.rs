use gpui::App;

use super::model::Notice;

pub fn install(_cx: &mut App) {}

pub fn push(notice: Notice, _cx: &mut App) {
    log::info!(target: "notices", "{:?}: {}", notice.kind, notice.lines.title);
}

pub fn show_test(_cx: &mut App) {}

pub fn dispose(_cx: &mut App) {}
