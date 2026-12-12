//! The power menu: Exit Big Picture, Suspend, Restart and Power Off in a
//! modal over a blurred backdrop; the system actions ask first in a
//! confirmation modal.
//!
//! Confirming runs `hydra_core::system_power` on a worker; a failure shows
//! the error toast. Test mode refuses the command (`test_mode::block`), and
//! so does a Big Picture test window (`HYDRA_BP_SIZE`): tests never get past
//! the confirmation.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::NavigationNodeState;

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::{css, exact, icon, outline_around_border};
use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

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
const LAYER_ID: &str = "navigation-layer-power-menu";
const CONFIRMATION_LAYER_ID: &str = "navigation-layer-power-confirmation";

/// The open power menu.
pub struct PowerMenuState {
    motion: ModalMotion,
    selected: Option<PowerAction>,
    confirmation: ModalMotion,
    loading: bool,
}

impl PowerMenuState {
    pub fn new() -> Self {
        let mut motion = ModalMotion::new();
        motion.set_visible(true, Instant::now());
        PowerMenuState {
            motion,
            selected: None,
            confirmation: ModalMotion::new(),
            loading: false,
        }
    }
}

/// The power menu's modal style (its confirmation's too).
fn power_style(window: &Window) -> ModalStyle {
    let viewport_w = f32::from(window.viewport_size().width);
    ModalStyle {
        width: 420f32.min(viewport_w - theme::spacing(8.)),
        background: theme::surface(),
        border: theme::secondary_border(),
        radius: 16.,
        header_padding: (24., 24., 16., 24.),
        title_size: 22.,
        title_opacity: 1.,
        description_size: 13.,
        description_line_height: Some(13. * 1.5),
        content_padding: (4., 16., 16., 16.),
        divider: false,
        backdrop_blur: Some(12.),
        ..ModalStyle::default()
    }
}

impl PowerAction {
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
        // a pending confirmation keeps the menu open
        if let Some(menu) = &self.sidebar.power
            && (menu.selected.is_some() || menu.loading)
        {
            return;
        }
        self.sidebar.power = None;
        cx.notify();
    }

    fn power_select(&mut self, action: PowerAction, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.sidebar.power {
            menu.selected = Some(action);
            menu.confirmation = ModalMotion::new();
            menu.confirmation.set_visible(true, Instant::now());
            cx.notify();
        }
    }

    fn power_confirmation_close(&mut self, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.sidebar.power
            && !menu.loading
        {
            menu.selected = None;
            cx.notify();
        }
    }

    fn power_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.sidebar.power else {
            return;
        };
        let Some(action) = menu.selected else {
            return;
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
                        menu.selected = None;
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

    /// The power menu and its confirmation: portals for the root to draw
    /// last.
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
                let _ = this.update(cx, |root, cx| f(root, cx));
            })
        };
        let pointer = nav::pointer_events();
        // always a desktop build on Windows, Linux or macOS
        let can_control = true;
        let style = power_style(window);
        let mut portals = Vec::new();

        let exit = {
            let this = this.clone();
            Handler::new(move |_, cx| {
                let _ = this.update(cx, |root, cx| {
                    root.sidebar.power = None;
                    cx.notify();
                });
                // close the Big Picture window
                cx.defer(super::super::close);
            })
        };
        let options: Vec<(
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            bool,
            bool,
            Handler,
        )> = std::iter::once((
            EXIT_ID,
            "Exit Big Picture",
            "Return to desktop mode",
            "sign-out",
            false,
            false,
            exit,
        ))
        .chain(POWER_OPTIONS.iter().map(|option| {
            let this = this.clone();
            let action = option.action;
            (
                option.id,
                option.label,
                option.subtitle,
                option.icon,
                option.action == PowerAction::PowerOff,
                !can_control,
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.power_select(action, cx));
                }),
            )
        }))
        .collect();

        let menu_modal = Modal {
            layer_id: LAYER_ID.into(),
            title: exact("Power"),
            description: Some(exact("Choose what to do with Hydra or your system.")),
            initial_focus_id: Some(EXIT_ID.into()),
            on_close: handler(BigPicture::power_close),
            close_on_backdrop: false,
            close_on_b: true,
            busy: false,
            style: style.clone(),
            cover_image: None,
        }
        .render(&menu.motion, window, |_| {
            Group::vertical("big-picture-power-options").scope(|| {
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .w_full()
                    .child(nav::elements::region_probe("big-picture-power-options"))
                    .children(options.into_iter().map(
                        |(id, label, subtitle, glyph, danger, disabled, on_click)| {
                            power_option(
                                id, label, subtitle, glyph, danger, disabled, on_click, pointer,
                            )
                        },
                    ))
                    .into_any_element()
            })
        });
        portals.extend(menu_modal);

        if let Some(action) = menu.selected
            && let Some(option) = POWER_OPTIONS.iter().find(|o| o.action == action)
        {
            let confirmation = ConfirmationModal {
                layer_id: CONFIRMATION_LAYER_ID.into(),
                title: exact(option.title),
                description: exact(option.description),
                confirm_label: exact(option.label),
                cancel_label: exact("Cancel"),
                on_close: handler(BigPicture::power_confirmation_close),
                on_confirm: handler(BigPicture::power_confirm),
                loading: menu.loading,
                danger: action != PowerAction::Suspend,
                close_on_backdrop: true,
                style: ModalStyle { ..style },
                power_buttons: true,
            }
            .render(&menu.confirmation, window);
            let _ = confirmation::CANCEL_BUTTON_ID;
            portals.extend(confirmation);
        }
        portals
    }
}

/// One option row of the power menu.
#[allow(clippy::too_many_arguments)]
fn power_option(
    id: &'static str,
    label: &'static str,
    subtitle: &'static str,
    glyph: &'static str,
    danger: bool,
    disabled: bool,
    on_click: Handler,
    pointer: bool,
) -> AnyElement {
    let focus_visible = nav::is_focus_visible(id);
    let icon_color: Rgba = if danger {
        theme::error()
    } else {
        theme::text()
    };
    let el = div()
        .id(SharedString::from(id))
        .relative()
        .flex()
        .items_center()
        .w_full()
        .min_h(px(60.))
        .py(px(8.))
        .px(px(12.))
        .gap(px(12.))
        .border_1()
        .border_color(crate::big_picture::theme::black(0.))
        .rounded(px(12.))
        .text_color(theme::text())
        .transitions(|t| t.bg(css(150, crate::theme::ease)))
        .when(disabled, |d| d.opacity(0.4))
        .when(pointer && !disabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(theme::secondary_hover()))
        })
        .child(
            // the icon's tile: the text colour at 6%
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(12.))
                .bg(crate::big_picture::theme::with_alpha(icon_color, 0.06))
                .child(icon(glyph, 22., icon_color)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(theme::normal_line_height(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(exact(label)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(12. * 1.4))
                        .text_color(theme::text_secondary())
                        .child(exact(subtitle)),
                ),
        )
        .child(
            div()
                .flex_none()
                .opacity(0.5)
                .child(icon("caret-right", 16., theme::text())),
        )
        .when(focus_visible, |d| {
            d.child(outline_around_border(1., 2., 12., 1., theme::primary()))
        });
    FocusItem::new(id)
        .label(exact(label).to_string())
        .navigation_state(if disabled {
            NavigationNodeState::Disabled
        } else {
            NavigationNodeState::Active
        })
        .primary(on_click.clone())
        .on_click(on_click)
        .wrap(el)
        .into_any_element()
}
