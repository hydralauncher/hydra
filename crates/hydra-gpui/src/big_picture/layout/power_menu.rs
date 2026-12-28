//! The power menu: Exit Big Picture, Quit Hydra, Suspend, Restart and Power
//! Off. The system actions ask first; quitting asks when it interrupts
//! something ([`running_work`]).
//!
//! Confirming a system action runs `hydra_core::system_power` on a worker; a
//! failure shows the error toast. Test mode refuses the command
//! (`test_mode::block`), and so does a Big Picture test window
//! (`HYDRA_BP_SIZE`): tests never get past the confirmation.

mod running_work;

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    ScrollHandle, SharedString, Styled, Task, Window, div, prelude::*, px,
};

use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::tv_dialog::{
    Hint, OUTLINE, Pad, Rows, Sizes, TvButton, TvDialog, game_list_row, hints, paragraph, scrolled,
    spinner,
};
use crate::big_picture::components::{css, exact, icon, outline_around_border};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme::{self, black, rgba8, white, with_alpha};
use crate::services::main_window;
use running_work::Row;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Suspend,
    Restart,
    PowerOff,
}

struct PowerOption {
    action: PowerAction,
    id: &'static str,
    label: &'static str,
    subtitle: &'static str,
    title: &'static str,
    description: &'static str,
    icon: &'static str,
}

/// The system actions, in menu order.
const POWER_OPTIONS: [PowerOption; 3] = [
    PowerOption {
        action: PowerAction::Suspend,
        id: "big-picture-power-suspend",
        label: "Suspend",
        subtitle: "Put the system to sleep",
        title: "Suspend the system?",
        description: "The system will sleep. Downloads will pause until it wakes up.",
        icon: "moon",
    },
    PowerOption {
        action: PowerAction::Restart,
        id: "big-picture-power-restart",
        label: "Restart",
        subtitle: "Restart your device",
        title: "Restart the system?",
        description: "The system will restart. Save your game and any open work before continuing.",
        icon: "arrow-clockwise",
    },
    PowerOption {
        action: PowerAction::PowerOff,
        id: "big-picture-power-power-off",
        label: "Power Off",
        subtitle: "Shut down your device",
        title: "Power off the system?",
        description: "The system will shut down. Save your game and any open work before continuing.",
        icon: "power",
    },
];

const EXIT_ID: &str = "big-picture-power-exit";
const QUIT_ID: &str = "big-picture-power-quit";
const CANCEL_ID: &str = "power-question-cancel";
const CONFIRM_ID: &str = "power-question-confirm";
const LAYER_ID: &str = "navigation-layer-power-menu";
const QUESTION_LAYER_ID: &str = "navigation-layer-power-confirmation";
/// More games than this scroll, to keep the buttons on a small screen.
const MAX_ROWS: usize = 5;
/// The rows that a scrolling list shows: the cut one says that more follow.
const ROWS_SHOWN: f32 = 4.5;
const LIST_ID: &str = "power-question-games";
/// How often the open question looks at what still runs.
const REFRESH: Duration = Duration::from_secs(1);
/// "Closing Hydra" shows at least this long: with no Epic operation to stop,
/// the window would go away on the press.
const CLOSING_SHOWN: Duration = Duration::from_millis(500);

enum Question {
    System(PowerAction),
    /// What quitting interrupts, kept up to date by the task.
    Quit(Vec<Row>, #[allow(dead_code)] Task<()>),
}

/// The open power menu.
pub struct PowerMenuState {
    motion: ModalMotion,
    question: Option<Question>,
    question_motion: ModalMotion,
    /// The question's games, when they don't fit.
    scroll: ScrollHandle,
    /// The confirmed system action runs.
    loading: bool,
    /// Hydra quits: nothing can be pressed.
    closing: bool,
    /// Only the question, for an update that restarts Hydra.
    update: bool,
}

impl PowerMenuState {
    pub fn new() -> Self {
        let mut motion = ModalMotion::new();
        motion.set_visible(true, Instant::now());
        PowerMenuState {
            motion,
            question: None,
            question_motion: ModalMotion::new(),
            scroll: ScrollHandle::new(),
            loading: false,
            closing: false,
            update: false,
        }
    }

    fn ask(&mut self, question: Question) {
        self.question = Some(question);
        self.question_motion = ModalMotion::new();
        self.scroll = ScrollHandle::new();
        self.question_motion.set_visible(true, Instant::now());
    }
}

impl PowerAction {
    fn option(self) -> &'static PowerOption {
        &POWER_OPTIONS[self as usize]
    }

    fn system(self) -> hydra_core::system_power::SystemPowerAction {
        use hydra_core::system_power::SystemPowerAction;
        match self {
            PowerAction::Suspend => SystemPowerAction::Suspend,
            PowerAction::Restart => SystemPowerAction::Restart,
            PowerAction::PowerOff => SystemPowerAction::PowerOff,
        }
    }
}

/// The app's one `SystemPower`: it refuses an action while another is
/// pending.
fn system_power() -> &'static hydra_core::system_power::SystemPower {
    static POWER: std::sync::OnceLock<hydra_core::system_power::SystemPower> =
        std::sync::OnceLock::new();
    POWER.get_or_init(hydra_core::system_power::SystemPower::new)
}

/// The system actions work here: a desktop build on Windows, Linux or
/// macOS.
fn can_control_system() -> bool {
    hydra_core::system_power::PowerPlatform::current().can_control_system()
}

/// Runs `hydra-core`'s command for this platform, on a worker (it waits
/// for the command).
/// Test mode refuses it there (`test_mode::block("power action")`), and a
/// Big Picture test window never gets this far.
fn execute(action: PowerAction) -> Result<(), String> {
    if crate::big_picture::dev::fixed_size().is_some() {
        log::warn!("big picture: power action {action:?} refused in a test window");
        return Err("Big Picture test window: no power action".into());
    }
    system_power()
        .execute(action.system())
        .map_err(|error| error.to_string())
}

impl BigPicture {
    fn power_close(&mut self, cx: &mut Context<Self>) {
        // an open question keeps the menu open
        if let Some(menu) = &self.sidebar.power
            && (menu.question.is_some() || menu.loading || menu.closing)
        {
            return;
        }
        self.sidebar.power = None;
        cx.notify();
    }

    fn power_exit(&mut self, cx: &mut Context<Self>) {
        if self.sidebar.power.take_if(|menu| !menu.closing).is_some() {
            cx.notify();
            // close the Big Picture window
            cx.defer(super::super::close);
        }
    }

    fn power_select(&mut self, action: PowerAction, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.sidebar.power
            && !menu.closing
        {
            menu.ask(Question::System(action));
            cx.notify();
        }
    }

    /// Quits, or asks first when that interrupts something.
    fn power_quit(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.sidebar.power else {
            return;
        };
        if menu.closing {
            return;
        }
        let mut rows = Vec::new();
        running_work::refresh(&mut rows, cx);
        if rows.is_empty() {
            self.power_quit_now(cx);
            return;
        }
        menu.ask(Question::Quit(rows, power_refreshes(cx)));
        cx.notify();
    }

    /// Restarts Hydra into its update, or asks first when that interrupts
    /// something. The question opens over the notifications.
    pub(super) fn update_restart(&mut self, cx: &mut Context<Self>) {
        if self.sidebar.power.is_some() {
            return;
        }
        let mut rows = Vec::new();
        running_work::refresh(&mut rows, cx);
        if rows.is_empty() {
            cx.defer(|cx| {
                crate::services::app_update::restart_or(cx, update_refused);
            });
            return;
        }
        let mut menu = PowerMenuState {
            motion: ModalMotion::new(),
            update: true,
            ..PowerMenuState::new()
        };
        menu.ask(Question::Quit(rows, power_refreshes(cx)));
        self.sidebar.power = Some(menu);
        cx.notify();
    }

    fn power_refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.sidebar.power
            && !menu.closing
            && let Some(Question::Quit(rows, _)) = &mut menu.question
            && running_work::refresh(rows, cx)
        {
            cx.notify();
        }
    }

    fn power_quit_now(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.sidebar.power else {
            return;
        };
        if std::mem::replace(&mut menu.closing, true) {
            return;
        }
        let update = menu.update;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CLOSING_SHOWN).await;
            let started = cx.update(|cx| {
                if update {
                    crate::services::app_update::restart_or(cx, update_refused)
                } else {
                    main_window::quit_or(cx, Box::new(quit_refused))
                }
            });
            // another quit runs, and it may end with Hydra still open
            if !started {
                let _ = this.update(cx, |root, cx| {
                    if let Some(menu) = &mut root.sidebar.power {
                        menu.closing = false;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn power_question_close(&mut self, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.sidebar.power
            && !menu.loading
            && !menu.closing
        {
            menu.question = None;
            if menu.update {
                self.sidebar.power = None;
                self.notifications_refocus_row();
            }
            cx.notify();
        }
    }

    fn power_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.sidebar.power else {
            return;
        };
        let action = match &menu.question {
            Some(Question::System(action)) => *action,
            Some(Question::Quit(..)) => return self.power_quit_now(cx),
            None => return,
        };
        // no second action while one runs, none where the system can't be
        // controlled
        if menu.loading || !can_control_system() {
            return;
        }
        menu.loading = true;
        cx.notify();
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "big-picture-power-action",
            move || execute(action),
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    if let Some(menu) = &mut root.sidebar.power {
                        menu.question = None;
                        menu.loading = false;
                    }
                    match result {
                        // done: the menu closes
                        Ok(()) => root.sidebar.power = None,
                        Err(error) => {
                            log::error!("Failed to execute system power action {action:?} {error}");
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Error,
                                exact("Could not change the system power state").to_string(),
                                hydra_bp_data::toast::ToastOptions {
                                    message: Some(
                                        exact(
                                            "The system may have blocked the request or require additional permissions.",
                                        )
                                        .to_string(),
                                    ),
                                    ..Default::default()
                                },
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The power menu and its question: portals for the root to draw last.
    pub(in crate::big_picture) fn render_power_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(menu) = &self.sidebar.power else {
            return Vec::new();
        };
        let this = cx.entity().downgrade();
        let handler = |f: fn(&mut BigPicture, &mut Context<BigPicture>)| {
            let this = this.clone();
            Handler::new(move |_, cx| {
                let _ = this.update(cx, f);
            })
        };
        let sizes = Sizes::of(window);
        // in the menu itself: the question has its own closing button
        let closing = menu.closing && menu.question.is_none();
        let options: Vec<PowerRow> = [
            PowerRow {
                id: EXIT_ID,
                label: "Exit Big Picture",
                subtitle: "Return to desktop mode",
                icon: "sign-out",
                danger: false,
                busy: false,
                on_click: handler(BigPicture::power_exit),
            },
            PowerRow {
                id: QUIT_ID,
                label: "Quit Hydra",
                subtitle: if closing {
                    "Closing Hydra"
                } else {
                    "Close Hydra completely"
                },
                icon: "x-circle",
                danger: false,
                busy: closing,
                on_click: handler(BigPicture::power_quit),
            },
        ]
        .into_iter()
        .chain(POWER_OPTIONS.iter().map(|option| {
            let this = this.clone();
            let action = option.action;
            PowerRow {
                id: option.id,
                label: option.label,
                subtitle: option.subtitle,
                icon: option.icon,
                danger: action == PowerAction::PowerOff,
                busy: false,
                on_click: Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.power_select(action, cx));
                }),
            }
        }))
        .collect();

        let mut portals = Vec::new();
        let menu_modal = Modal {
            layer_id: LAYER_ID.into(),
            title: exact("Power"),
            description: Some(exact("Choose what to do with Hydra or your system.")),
            initial_focus_id: Some(EXIT_ID.into()),
            on_close: handler(BigPicture::power_close),
            close_on_backdrop: false,
            close_on_b: true,
            busy: menu.closing,
            style: menu_style(&sizes, window),
            cover_image: None,
        }
        .render(&menu.motion, window, |window| {
            let rows = Group::vertical("big-picture-power-options").scope(|| {
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px((sizes.gap / 3.).round()))
                    .w_full()
                    .child(nav::elements::region_probe("big-picture-power-options"))
                    .children(options.into_iter().map(|row| row.render(&sizes, window)))
            });
            let footer = if closing {
                div().h(px((sizes.small * 1.6).round())).into_any_element()
            } else {
                hints(
                    vec![
                        Hint::new(Pad::Confirm, "Select"),
                        Hint::new(Pad::Back, "Close"),
                    ],
                    &sizes,
                )
            };
            div()
                .flex()
                .flex_col()
                .gap(px(sizes.gap))
                .child(rows)
                .child(footer)
                .into_any_element()
        });
        // the question takes the menu's place
        let hidden = match menu.question {
            Some(_) => menu.question_motion.opacity(Instant::now()),
            None => 0.,
        };
        portals.extend(menu_modal.map(|modal| {
            div()
                .absolute()
                .inset_0()
                .when(hidden > 0., |d| d.opacity(1. - hidden).opacity_group())
                .child(modal)
                .into_any_element()
        }));

        let Some(question) = &menu.question else {
            return portals;
        };
        let (title, label, glyph) = match question {
            Question::System(action) => {
                let option = action.option();
                (option.title, option.label, option.icon)
            }
            Question::Quit(..) if menu.update => (
                "Restart Hydra to update?",
                if menu.closing {
                    "Closing Hydra"
                } else {
                    "Update Now"
                },
                "arrow-clockwise",
            ),
            Question::Quit(..) if menu.closing => ("Quit Hydra?", "Closing Hydra", "x-circle"),
            Question::Quit(..) => ("Quit Hydra?", "Quit Hydra", "x-circle"),
        };
        let on_close = handler(BigPicture::power_question_close);
        let busy = menu.loading || menu.closing;
        portals.extend(
            TvDialog {
                layer_id: QUESTION_LAYER_ID,
                title: exact(title),
                initial_focus: CANCEL_ID.into(),
                back_label: "Cancel",
                on_close: on_close.clone(),
                busy,
                narrow: true,
                // the focus stays on the button that says what happens
                rows: Rows::new(if busy {
                    vec![vec![CONFIRM_ID.to_string()]]
                } else {
                    let mut rows: Vec<_> = (0..scrolling_rows(question))
                        .map(|at| vec![game_id(at)])
                        .collect();
                    rows.push(vec![CANCEL_ID.into(), CONFIRM_ID.into()]);
                    rows
                }),
                footer: vec![
                    TvButton::new(CANCEL_ID, exact("Cancel")).on_click(on_close),
                    TvButton::new(CONFIRM_ID, exact(label))
                        .icon(glyph)
                        .loading(busy)
                        .on_click(handler(BigPicture::power_confirm)),
                ],
            }
            .element(&menu.question_motion, window, |sizes, buttons, window| {
                match question {
                    Question::System(action) => {
                        vec![paragraph(exact(action.option().description), sizes)]
                    }
                    Question::Quit(rows, _) if rows.len() > MAX_ROWS => {
                        vec![game_list(rows, &menu.scroll, buttons, sizes, window)]
                    }
                    Question::Quit(rows, _) => rows
                        .iter()
                        .map(|row| quit_row(row, sizes, window))
                        .collect(),
                }
            }),
        );
        portals
    }
}

fn game_id(at: usize) -> String {
    format!("{LIST_ID}-{at}")
}

/// How many of the question's rows take the focus: all, when they scroll.
fn scrolling_rows(question: &Question) -> usize {
    match question {
        Question::Quit(rows, _) if rows.len() > MAX_ROWS => rows.len(),
        _ => 0,
    }
}

fn quit_row(row: &Row, sizes: &Sizes, window: &Window) -> AnyElement {
    game_list_row(
        row.picture.clone(),
        row.name.clone(),
        exact(row.work.line()),
        sizes,
        window,
    )
}

/// The games in a box that scrolls with the focus.
fn game_list(
    rows: &[Row],
    scroll: &ScrollHandle,
    buttons: &Rows,
    sizes: &Sizes,
    window: &Window,
) -> AnyElement {
    const RADIUS: f32 = 4.;
    let games: Vec<AnyElement> = nav::elements::in_scroll(LIST_ID, || {
        rows.iter()
            .enumerate()
            .map(|(at, row)| {
                let id = game_id(at);
                let el = div()
                    .id(SharedString::from(id.clone()))
                    .relative()
                    .flex_none()
                    .rounded(px(RADIUS))
                    .child(quit_row(row, sizes, window))
                    .when(nav::is_focus_visible(&id), |d| {
                        d.child(outline_around_border(3., 4., RADIUS, 0., white(1.)))
                    });
                FocusItem::new(id.clone())
                    .label(row.name.to_string())
                    .navigation_overrides(buttons.overrides(&id))
                    .wrap(el)
                    .into_any_element()
            })
            .collect()
    });
    let content = div()
        .flex()
        .flex_col()
        .gap(px(sizes.gap))
        .p(px(OUTLINE))
        .children(games)
        .into_any_element();
    div()
        .flex()
        .flex_col()
        .max_h(px(((sizes.picture() + sizes.gap) * ROWS_SHOWN).round()))
        .child(scrolled(LIST_ID, scroll, 0., content))
        .into_any_element()
}

/// Looks at what still runs while the question is open.
fn power_refreshes(cx: &mut Context<BigPicture>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(REFRESH).await;
            if this.update(cx, BigPicture::power_refresh).is_err() {
                return;
            }
        }
    })
}

/// Hydra stays open: the message takes the menu's place.
fn quit_refused(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.sidebar.power = None;
            cx.notify();
        });
    }
    crate::big_picture::prompts::show_quit_refused(nav::layout::BIG_PICTURE_SIDEBAR_POWER_ID, cx);
}

/// [`quit_refused`] for an update: the notifications close too.
fn update_refused(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.sidebar.power = None;
            root.notifications_set_open(false, cx);
            cx.notify();
        });
    }
    crate::big_picture::prompts::show_quit_refused(
        nav::layout::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID,
        cx,
    );
}

fn menu_style(sizes: &Sizes, window: &Window) -> ModalStyle {
    let width = if Sizes::is_tv(window) { 720. } else { 560. };
    let pad = sizes.pad;
    ModalStyle {
        width,
        radius: 18.,
        inset: pad,
        // the rows scroll in a box that cuts the first one's outline
        header_padding: (pad, pad + 60., sizes.gap - OUTLINE, pad),
        content_padding: (OUTLINE, pad, pad, pad),
        title_size: sizes.title,
        title_opacity: 1.,
        description_size: sizes.small,
        divider: false,
        follow_focus: true,
        ..ModalStyle::default()
    }
}

/// One row of the menu.
struct PowerRow {
    id: &'static str,
    label: &'static str,
    subtitle: &'static str,
    icon: &'static str,
    danger: bool,
    /// A spinner in place of the icon.
    busy: bool,
    on_click: Handler,
}

impl PowerRow {
    fn render(self, sizes: &Sizes, window: &mut Window) -> AnyElement {
        const RADIUS: f32 = 12.;
        let focused = nav::is_focus_visible(self.id);
        let (background, color, detail, tile) = if focused {
            (
                white(1.),
                theme::background(),
                rgba8(61, 61, 61, 1.),
                black(0.08),
            )
        } else {
            (
                white(0.),
                theme::text(),
                theme::text_secondary(),
                white(0.06),
            )
        };
        let icon_color = match (self.danger, focused) {
            (true, true) => rgba8(163, 19, 42, 1.),
            (true, false) => theme::error(),
            (false, _) => color,
        };
        let tile_size = (sizes.button * 0.75).round();
        let el = div()
            .id(SharedString::from(self.id))
            .relative()
            .flex()
            .items_center()
            .w_full()
            .p(px(sizes.gap / 2.))
            .gap(px((sizes.gap * 0.7).round()))
            .border_1()
            .border_color(with_alpha(background, 0.))
            .rounded(px(RADIUS))
            .bg(background)
            .text_color(color)
            .when(nav::pointer_events(), |d| {
                d.cursor_pointer()
                    .transitions(|t| t.bg(css(150, crate::theme::ease)))
                    .when(!focused, |d| d.hover(|s| s.bg(theme::secondary_hover())))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(tile_size))
                    .rounded(px(RADIUS))
                    .bg(tile)
                    .child(if self.busy {
                        spinner(sizes.icon, icon_color, window).into_any_element()
                    } else {
                        icon(self.icon, sizes.icon, icon_color).into_any_element()
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(sizes.body))
                            .line_height(px(sizes.body * 1.3))
                            .font_weight(FontWeight::MEDIUM)
                            .child(exact(self.label)),
                    )
                    .child(
                        div()
                            .text_size(px(sizes.small))
                            .line_height(px(sizes.small * 1.3))
                            .text_color(detail)
                            .child(exact(self.subtitle)),
                    ),
            )
            .when(focused, |d| {
                d.child(outline_around_border(3., 4., RADIUS, 1., white(1.)))
            });
        let mut item = FocusItem::new(self.id).label(exact(self.label).to_string());
        if self.busy {
            // nothing else can be pressed: the focus stays
            item = item.navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, FocusOverrideTarget::Block)
                    .with(FocusDirection::Down, FocusOverrideTarget::Block),
            );
        }
        item.primary(self.on_click.clone())
            .on_click(self.on_click)
            .wrap(el)
            .into_any_element()
    }
}
