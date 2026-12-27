//! macOS: the app's menu in the menu bar, and with it Cmd+Q, Cmd+W, Cmd+M
//! and Cmd+H. The text fields bind their own shortcuts.

use gpui::{App, KeyBinding, Menu, MenuItem, actions};

use crate::app::tr;

actions!(hydra_menu, [Quit, CloseWindow, Minimize, Hide]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| super::quit::request(cx, false));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &Minimize, cx| {
        on_active_window(cx, |window, _| window.minimize_window());
    });
    cx.on_action(|_: &CloseWindow, cx| {
        let main = crate::shell::main_window(cx);
        let is_main = main.is_some() && cx.active_window() == main;
        on_active_window(cx, move |window, cx| {
            // the main window's close button may quit or keep it open
            if !is_main || super::main_window::on_close(window, cx) {
                window.remove_window();
            }
        });
    });
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-h", Hide, None),
    ]);
    // after the bindings: the items show their shortcuts
    cx.set_menus([Menu::new("Hydra").items([
        MenuItem::action(tr("chat_window.minimize"), Minimize),
        MenuItem::action(tr("chat_window.close_window"), CloseWindow),
        MenuItem::separator(),
        MenuItem::action(tr("game_details.hide"), Hide),
        MenuItem::separator(),
        MenuItem::action(tr("system_tray.quit"), Quit),
    ])]);
}

/// Deferred: the shortcut's window is still handling the key.
fn on_active_window(cx: &mut App, act: impl FnOnce(&mut gpui::Window, &mut App) + 'static) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, cx| act(window, cx));
        }
    });
}
