//! What a press on a GameMode, MangoHud or Proton logs row explains when it
//! can't just switch it: the tool isn't installed, or it is on for all games
//! already. The Compatibility settings and a game's Compatibility tab open
//! it.

use std::time::Instant;

use gpui::{AnyElement, App, Context, IntoElement, SharedString, Window};
use hydra_bp_data::toast::ToastOptions;
use serde_json::Value;

use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tv_dialog::{
    Rows, Tone, TvButton, TvDialog, notice, paragraph,
};
use crate::big_picture::components::tv_section::text_box;
use crate::big_picture::components::{exact, toast};
use crate::big_picture::nav::Handler;
use crate::game::compat::{self, Tools};

const AGAIN_ID: &str = "compat-tool-again";
const OFF_ID: &str = "compat-tool-off";
const CLOSE_ID: &str = "compat-tool-close";
const SETTINGS_ID: &str = "compat-tool-settings";

/// A switch of the Compatibility settings and tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    GameMode,
    MangoHud,
    ProtonLogs,
}

impl Switch {
    pub const ALL: [Switch; 3] = [Switch::GameMode, Switch::MangoHud, Switch::ProtonLogs];

    /// Its key in the preferences and on a game's record.
    pub fn key(self) -> &'static str {
        match self {
            Switch::GameMode => "autoRunGamemode",
            Switch::MangoHud => "autoRunMangohud",
            Switch::ProtonLogs => "protonLogEnabled",
        }
    }

    /// Its row in the Compatibility settings.
    pub fn settings_id(self) -> &'static str {
        match self {
            Switch::GameMode => "compatibility-gamemode",
            Switch::MangoHud => "compatibility-mangohud",
            Switch::ProtonLogs => "compatibility-proton-logs",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Switch::GameMode => "GameMode",
            Switch::MangoHud => "MangoHud",
            Switch::ProtonLogs => "Proton logs",
        }
    }

    pub fn label(self) -> SharedString {
        match self {
            Switch::GameMode => exact("Run with GameMode"),
            Switch::MangoHud => exact("Run with MangoHud"),
            Switch::ProtonLogs => exact(&tr("game_details.save_proton_logs")),
        }
    }

    fn address(self) -> &'static str {
        match self {
            Switch::GameMode => "github.com/FeralInteractive/gamemode",
            Switch::MangoHud => "github.com/flightlessmango/MangoHud",
            Switch::ProtonLogs => "",
        }
    }

    /// Not on this device. False until the tools were looked for.
    fn missing(self, tools: Option<&Tools>) -> bool {
        tools.is_some_and(|tools| match self {
            Switch::GameMode => !tools.gamemode,
            Switch::MangoHud => !tools.mangohud,
            Switch::ProtonLogs => false,
        })
    }

    fn missing_note(self) -> SharedString {
        exact(&tr(match self {
            Switch::MangoHud => "game_details.mangohud_not_available_tooltip",
            _ => "game_details.gamemode_not_available_tooltip",
        }))
    }

    fn global_note(self) -> SharedString {
        exact(&tr(match self {
            Switch::GameMode => "game_details.gamemode_disabled_due_to_global_setting_tooltip",
            Switch::MangoHud => "game_details.mangohud_disabled_due_to_global_setting_tooltip",
            Switch::ProtonLogs => "game_details.proton_logs_disabled_due_to_global_setting_tooltip",
        }))
    }

    fn global(self) -> bool {
        crate::app::preference(self.key())
    }
}

/// What a press on a switch's row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Toggle,
    Explain(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    Missing,
    Global,
}

/// `global`: on for all games, as a game's own row sees it.
fn press(missing: bool, global: bool) -> Press {
    if missing {
        Press::Explain(Reason::Missing)
    } else if global {
        Press::Explain(Reason::Global)
    } else {
        Press::Toggle
    }
}

/// A switch's row: on the settings page (`game` is None), or on a game's tab
/// with the game's own value. `toggle` gets the new value.
pub fn row(
    switch: Switch,
    id: &'static str,
    game: Option<bool>,
    tools: Option<&Tools>,
    toggle: impl Fn(bool, &mut App) + 'static,
) -> TvButton {
    let own = game.unwrap_or_else(|| switch.global());
    let global = game.is_some() && switch.global();
    let on = own || global;
    let press = press(switch.missing(tools), global);
    let note = match press {
        Press::Toggle => None,
        Press::Explain(Reason::Global) => Some(switch.global_note()),
        Press::Explain(Reason::Missing) if on => Some(tr_with(
            "big_picture.compat_on_but",
            &[("reason", switch.missing_note().to_string().into())],
        )),
        Press::Explain(Reason::Missing) => Some(switch.missing_note()),
    };
    let button = TvButton::new(id, switch.label())
        .checkbox(on)
        .detail(note)
        .locked(press != Press::Toggle)
        .on_click(Handler::new(move |_, cx| match press {
            Press::Toggle => toggle(!own, cx),
            Press::Explain(reason) => update(cx, |dialog| {
                dialog.open(Explained {
                    switch,
                    reason,
                    in_game: game.is_some(),
                })
            }),
        }));
    if press == Press::Explain(Reason::Missing) {
        button.trailing_icon("warning-circle-fill")
    } else {
        button
    }
}

#[derive(Clone, Copy)]
struct Explained {
    switch: Switch,
    reason: Reason,
    in_game: bool,
}

#[derive(Default)]
pub struct ToolDialog {
    motion: ModalMotion,
    about: Option<Explained>,
    /// Looking for the tool again.
    checking: bool,
    /// It was looked for again and is still missing.
    still_missing: bool,
    /// Bumped on every opening: late answers are dropped.
    session: u64,
}

fn update(cx: &mut App, f: impl FnOnce(&mut ToolDialog)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.tool_dialog);
            cx.notify();
        });
    }
}

impl ToolDialog {
    fn open(&mut self, about: Explained) {
        self.about = Some(about);
        self.checking = false;
        self.still_missing = false;
        self.session += 1;
        self.motion.set_visible(true, Instant::now());
    }

    fn close(&mut self) {
        self.session += 1;
        self.motion.set_visible(false, Instant::now());
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) {
        if !self.motion.mounted(Instant::now()) {
            self.about = None;
            return;
        }
        let Some(about) = self.about else {
            return;
        };
        match about.reason {
            Reason::Missing => self.render_missing(about, window),
            Reason::Global => self.render_global(about, window, cx),
        }
    }

    fn render_missing(&self, about: Explained, window: &mut Window) {
        let Explained {
            switch, in_game, ..
        } = about;
        let own = if in_game {
            compat::flag(switch.key())
        } else {
            switch.global()
        };
        let session = self.session;
        let close = Handler::new(|_, cx| update(cx, ToolDialog::close));
        let mut buttons = vec![
            TvButton::new(AGAIN_ID, exact("Check again"))
                .loading(self.checking)
                .on_click(Handler::new(move |_, cx| check_again(about, session, cx))),
        ];
        if own {
            buttons.push(
                TvButton::new(OFF_ID, exact("Turn off")).on_click(Handler::new(move |_, cx| {
                    update(cx, ToolDialog::close);
                    set(switch, in_game, false, cx);
                })),
            );
        }
        buttons.push(TvButton::new(CLOSE_ID, exact("Close")).on_click(close.clone()));
        let named = |key: &str| tr_with(key, &[("tool", switch.name().into())]);
        let still_missing = self.still_missing;
        TvDialog {
            layer_id: "compat-tool",
            title: named("big_picture.compat_tool_missing"),
            initial_focus: AGAIN_ID.into(),
            back_label: "Close",
            on_close: close,
            busy: false,
            narrow: true,
            rows: Rows::new([buttons.iter().map(|b| b.id().to_string()).collect::<Vec<_>>()]),
            footer: buttons,
        }
        .render(&self.motion, window, |sizes, _, _| {
            let mut content: Vec<AnyElement> = vec![
                paragraph(format!("{}.", switch.missing_note()), sizes),
                paragraph(
                    exact(
                        "Hydra can't install it. Install it in desktop mode, then check again. Games run without it.",
                    ),
                    sizes,
                ),
                text_box(switch.address().into(), None, sizes).into_any_element(),
            ];
            if still_missing {
                content.push(notice(
                    Tone::Warning,
                    named("big_picture.compat_tool_still_missing"),
                    sizes,
                ));
            }
            content
        });
    }

    fn render_global(&self, about: Explained, window: &mut Window, _cx: &mut Context<BigPicture>) {
        let switch = about.switch;
        let close = Handler::new(|_, cx| update(cx, ToolDialog::close));
        TvDialog {
            layer_id: "compat-tool",
            title: match switch {
                Switch::ProtonLogs => exact("Proton logs are on for all games"),
                _ => tr_with(
                    "big_picture.compat_tool_global",
                    &[("tool", switch.name().into())],
                ),
            },
            initial_focus: CLOSE_ID.into(),
            back_label: "Close",
            on_close: close.clone(),
            busy: false,
            narrow: true,
            rows: Rows::new([vec![CLOSE_ID, SETTINGS_ID]]),
            footer: vec![
                TvButton::new(CLOSE_ID, exact("Close")).on_click(close),
                TvButton::new(SETTINGS_ID, exact("Open Settings")).on_click(Handler::new(
                    move |_, cx| {
                        update(cx, |dialog| dialog.motion.hide_now());
                        let id = switch.settings_id();
                        crate::big_picture::navigate(
                            &format!("/settings?tab=compatibility&focus={id}"),
                            cx,
                        );
                    },
                )),
            ],
        }
        .render(&self.motion, window, |sizes, _, _| {
            vec![paragraph(format!("{}.", switch.global_note()), sizes)]
        });
    }
}

/// Writes a switch: the preference, or the open game's own value.
fn set(switch: Switch, in_game: bool, on: bool, cx: &mut App) {
    if in_game {
        compat::bp_set_flag(switch.key(), on, cx);
        crate::big_picture::library::reload(cx);
    } else {
        crate::big_picture::pages::settings::update_preference(switch.key(), Value::Bool(on), cx);
    }
}

fn check_again(about: Explained, session: u64, cx: &mut App) {
    update(cx, |dialog| {
        dialog.checking = true;
        dialog.still_missing = false;
    });
    compat::check_tools(move |tools, cx| {
        let switch = about.switch;
        let missing = switch.missing(Some(tools));
        let mut answered = false;
        update(cx, |dialog| {
            if dialog.session != session {
                return;
            }
            dialog.checking = false;
            dialog.still_missing = missing;
            if !missing {
                dialog.close();
                answered = true;
            }
        });
        if !answered {
            return;
        }
        let on = switch.global() || (about.in_game && compat::flag(switch.key()));
        let message = if on {
            "Games will start with it."
        } else {
            "You can turn it on now."
        };
        toast::show_success(
            tr_with(
                "big_picture.compat_tool_ready",
                &[("tool", switch.name().into())],
            ),
            ToastOptions {
                message: Some(exact(message).to_string()),
                ..Default::default()
            },
            cx,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_explains_what_it_cannot_switch() {
        assert_eq!(press(false, false), Press::Toggle);
        assert_eq!(press(false, true), Press::Explain(Reason::Global));
        // the tool has to be there first
        assert_eq!(press(true, true), Press::Explain(Reason::Missing));
        assert_eq!(press(true, false), Press::Explain(Reason::Missing));
    }
}
