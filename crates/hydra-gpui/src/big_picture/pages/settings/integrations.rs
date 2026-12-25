//! The Integrations settings tab: Real-Debrid, Premiumize, AllDebrid and
//! TorBox, each with its checkbox, the API token field (show / hide), Save
//! and the helper line.
//!
//! A provider reads as connected when its token preference is set. The
//! checkbox toggles the form and, unchecked, clears the saved token; Save
//! (or Enter in the field) checks the token with the provider through
//! hydra-core's `debrid::authenticate` (the main settings page's), saves
//! it through the main app's preferences update and shows the toast with
//! confetti, or the error line and toast. Tests never press Save or
//! uncheck a linked provider. A provider whose feature flag is off isn't
//! shown.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::repacks::Downloader;
use serde_json::Value;

use super::section::{header_return, settings_section, text};
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::{fx, icon};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

/// One provider.
struct Provider {
    downloader: Downloader,
    id: &'static str,
    title: &'static str,
    description: &'static str,
    checkbox_label: &'static str,
    token_key: &'static str,
    token_url: &'static str,
    /// The checkbox's focus id (`<provider id>-enabled`), the input's and
    /// Save's.
    checkbox_id: &'static str,
    input_id: &'static str,
    save_id: &'static str,
}

const PROVIDERS: [Provider; 4] = [
    Provider {
        downloader: Downloader::RealDebrid,
        id: "real-debrid",
        title: "Real-Debrid",
        description: "Real-Debrid is an unrestricted downloader that allows you to quickly download files, only limited by your internet speed.",
        checkbox_label: "Enable Real-Debrid",
        token_key: "realDebridApiToken",
        token_url: "https://real-debrid.com/apitoken",
        checkbox_id: "real-debrid-enabled",
        input_id: "integrations-real-debrid-input",
        save_id: "integrations-real-debrid-save",
    },
    Provider {
        downloader: Downloader::Premiumize,
        id: "premiumize",
        title: "Premiumize",
        description: "Premiumize is an unrestricted downloader service that supports fast downloads and cloud transfers.",
        checkbox_label: "Enable Premiumize",
        token_key: "premiumizeApiToken",
        token_url: "https://www.premiumize.me/account",
        checkbox_id: "premiumize-enabled",
        input_id: "integrations-premiumize-input",
        save_id: "integrations-premiumize-save",
    },
    Provider {
        downloader: Downloader::AllDebrid,
        id: "all-debrid",
        title: "AllDebrid",
        description: "AllDebrid is an unrestricted downloader service for premium links and magnet downloads.",
        checkbox_label: "Enable AllDebrid",
        token_key: "allDebridApiToken",
        token_url: "https://alldebrid.com/apikeys/",
        checkbox_id: "all-debrid-enabled",
        input_id: "integrations-all-debrid-input",
        save_id: "integrations-all-debrid-save",
    },
    Provider {
        downloader: Downloader::TorBox,
        id: "torbox",
        title: "TorBox",
        description: "TorBox is your premium seedbox service rivaling even the best servers on the market.",
        checkbox_label: "Enable TorBox",
        token_key: "torBoxApiToken",
        token_url: "https://torbox.app/settings",
        checkbox_id: "torbox-enabled",
        input_id: "integrations-torbox-input",
        save_id: "integrations-torbox-save",
    },
];

/// The providers that aren't turned off, with their index in [`PROVIDERS`].
fn shown() -> Vec<(usize, &'static Provider)> {
    PROVIDERS
        .iter()
        .enumerate()
        .filter(|(_, p)| crate::services::features::downloader_enabled(p.downloader))
        .collect()
}

/// The tab's initial focus: the first provider's checkbox. None with every
/// provider turned off (the tab is hidden then).
pub fn first_checkbox() -> Option<&'static str> {
    shown().first().map(|(_, p)| p.checkbox_id)
}

/// A provider's status.
#[derive(Clone, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Error(String),
    /// The identity the provider gave (none for a token read from the
    /// preferences) and the token it was for.
    Success(Option<String>, String),
}

/// The sections' state while the tab is mounted.
#[derive(Default)]
pub struct IntegrationsState {
    /// The token fields, made when the tab mounts.
    pub inputs: Vec<InputState>,
    /// The checkbox once toggled (else: a token is saved).
    pub enabled: [Option<bool>; 4],
    /// The token shows.
    pub visible: [bool; 4],
    /// The provider's check runs.
    pub loading: [bool; 4],
    /// The status once set by a toggle, an edit or a save (else: from the
    /// saved token).
    pub status: [Option<Status>; 4],
    /// The field's text last seen (an edit sets the status back to idle).
    pub seen: [String; 4],
}

pub(super) fn settings_toast() -> hydra_bp_data::toast::ToastOptions<Handler> {
    let mut options: hydra_bp_data::toast::ToastOptions<Handler> = Default::default();
    options.fallback_visual = Some(hydra_bp_data::toast::FallbackVisual::Settings);
    options
}

/// Saves the token preference through the main app's preferences update.
fn persist(provider: &Provider, token: Option<&str>, cx: &mut App) {
    crate::services::prefs::update(
        serde_json::Map::from_iter([(
            provider.token_key.to_string(),
            token.map_or(Value::Null, |t| Value::String(t.to_string())),
        )]),
        cx,
    );
}

/// Save: the provider's check (hydra-core's `debrid::authenticate`, the
/// main app's), then the token saved, the status and the toast with
/// confetti; a free Real-Debrid account or a bad token is an error.
fn save_token(index: usize, token: String, cx: &mut App) {
    let provider = &PROVIDERS[index];
    let kind = match provider.id {
        "real-debrid" => hydra_core::debrid::Provider::RealDebrid,
        "premiumize" => hydra_core::debrid::Provider::Premiumize,
        "all-debrid" => hydra_core::debrid::Provider::AllDebrid,
        _ => hydra_core::debrid::Provider::TorBox,
    };
    with_state(cx, |state| state.loading[index] = true);
    crate::ui_thread::spawn(
        "bp-debrid-auth",
        {
            let token = token.clone();
            move || {
                let client = hydra_store::http_client();
                hydra_core::debrid::authenticate(
                    &client,
                    kind,
                    &token,
                    hydra_core::config::app_version(),
                )
            }
        },
        move |result, cx| {
            use crate::big_picture::components::toast;
            let provider = &PROVIDERS[index];
            let status = match result {
                Ok(identity) => {
                    persist(provider, Some(&token), cx);
                    let identity = (!identity.is_empty()).then_some(identity);
                    let message = match &identity {
                        Some(name) => format!("{} is connected as {name}.", provider.title),
                        None => format!("{} is connected.", provider.title),
                    };
                    let mut options = settings_toast();
                    options.message = Some(message);
                    options.celebration = Some(hydra_bp_data::toast::Celebration::Confetti);
                    toast::show_success(format!("{} connected", provider.title), options, cx);
                    Status::Success(identity, token)
                }
                Err(hydra_core::debrid::AuthError::FreeAccount(name)) => {
                    let message = format!(
                        "The account \"{name}\" is a free account. Please subscribe to Real-Debrid."
                    );
                    let mut options = settings_toast();
                    options.message = Some(message.clone());
                    toast::show_error("Invalid API token", options, cx);
                    Status::Error(message)
                }
                Err(hydra_core::debrid::AuthError::Invalid) => {
                    toast::show_error("Invalid API token", settings_toast(), cx);
                    Status::Error("Invalid API Token.".into())
                }
            };
            with_state(cx, |state| {
                state.loading[index] = false;
                state.status[index] = Some(status);
            });
        },
    );
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut IntegrationsState)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.integrations);
            cx.notify();
        });
    }
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

/// The Integrations settings section.
pub fn render(state: &IntegrationsState, window: &mut Window, cx: &App) -> AnyElement {
    let prefs = crate::app::preferences();
    let shown = shown();
    let sections: Vec<AnyElement> = shown
        .iter()
        .enumerate()
        .map(|(position, &(index, provider))| {
            let up = match position {
                0 => header_return(),
                _ => item(shown[position - 1].1.checkbox_id),
            };
            let down = match shown.get(position + 1) {
                Some((_, next)) => item(next.checkbox_id),
                None => FocusOverrideTarget::Block,
            };
            let saved = prefs
                .get(provider.token_key)
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
                .map(str::to_string);
            render_provider(state, index, provider, saved, up, down, window, cx)
        })
        .collect();
    // the sections: 32px apart
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .children(sections)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_provider(
    state: &IntegrationsState,
    index: usize,
    provider: &'static Provider,
    saved: Option<String>,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let enabled = state.enabled[index].unwrap_or(saved.is_some());
    let visible = state.visible[index];
    let loading = state.loading[index];
    let input = state.inputs.get(index);
    let typed = input.map(|i| i.value(cx)).unwrap_or_default();
    // an edit sets the status back to idle
    if typed != state.seen[index] {
        let typed = typed.clone();
        window.on_next_frame(move |_, cx| {
            with_state(cx, |state| {
                if state.seen[index] != typed {
                    state.seen[index] = typed;
                    if state.status[index].is_some() {
                        state.status[index] = Some(Status::Idle);
                    }
                }
            })
        });
    }
    // the form's token: the saved one until the field is edited
    let token = if typed.is_empty() {
        saved.clone().unwrap_or_default()
    } else {
        typed
    };
    // a saved token reads as connected
    let status = state.status[index].clone().unwrap_or(match &saved {
        Some(token) => Status::Success(None, token.clone()),
        None => Status::Idle,
    });
    let input_disabled = !enabled || loading;
    let save_disabled = !enabled || token.trim().is_empty();

    let region = format!("integrations-{}-region", provider.id);
    let content = Group::vertical(region.clone()).scope(|| {
        let checkbox = Checkbox::new(provider.checkbox_id, enabled)
            .label(provider.checkbox_label)
            .block(true)
            .navigation_overrides(FocusOverrides::new().with(FocusDirection::Up, up).with(
                FocusDirection::Down,
                if enabled {
                    item(provider.input_id)
                } else {
                    down.clone()
                },
            ))
            // the status back to idle; unchecked clears the saved token (the
            // main app's preferences update)
            .on_change(move |checked, _, cx| {
                with_state(cx, |state| {
                    state.enabled[index] = Some(checked);
                    state.status[index] = Some(Status::Idle);
                });
                if !checked {
                    persist(provider, None, cx);
                }
            })
            .render();

        // the show / hide toggle (a plain button: the mouse only)
        let toggle_key = format!("{}-visibility", provider.id);
        let toggle_hover = !input_disabled && nav::pointer_events() && fx::hovered(&toggle_key);
        let toggle = fx::track_hover(div().id(SharedString::from(toggle_key.clone())), toggle_key)
            .flex()
            .items_center()
            .justify_center()
            .when(input_disabled, |d| d.opacity(0.45))
            .when(!input_disabled, |d| {
                d.cursor_pointer().on_click(move |_, _, cx| {
                    with_state(cx, |state| state.visible[index] = !state.visible[index])
                })
            })
            .child(icon(
                if visible { "eye-closed" } else { "eye" },
                20.,
                theme::white(if toggle_hover { 0.92 } else { 0.72 }),
            ))
            .into_any_element();
        let field = input.map(|input_state| {
            InputField {
                input: Input {
                    state: input_state,
                    focus_id: provider.input_id,
                    placeholder: "API Token".into(),
                    icon_left: None,
                    navigation_overrides: Some(
                        FocusOverrides::new()
                            .with(FocusDirection::Up, item(provider.checkbox_id))
                            .with(FocusDirection::Right, item(provider.save_id))
                            .with(FocusDirection::Down, down.clone()),
                    ),
                    collapsed: false,
                },
                extras: InputExtras {
                    label: Some("API Token".into()),
                    disabled: input_disabled,
                    icon_right: Some(toggle),
                    masked: (!visible).then(|| token.chars().count()),
                    icon_left_size: None,
                    ..Default::default()
                },
            }
            .render(window)
        });
        let save = Button::new(provider.save_id, "Save")
            .variant(Variant::Secondary)
            .icon("floppy-disk", 18.)
            .loading(loading)
            .disabled(save_disabled)
            .full_width()
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(provider.checkbox_id))
                    .with(FocusDirection::Left, item(provider.input_id))
                    .with(FocusDirection::Down, down.clone()),
            )
            .on_click({
                let token = token.trim().to_string();
                Handler::new(move |_, cx| {
                    if !token.is_empty() && !loading {
                        save_token(index, token.clone(), cx);
                    }
                })
            })
            .render(window);
        // Enter in the field (the keyboard's too) saves
        if let Some(input_state) = input {
            let token = token.trim().to_string();
            input_state.info_mut().submit = Some(Handler::new(move |_, cx| {
                if enabled && !token.is_empty() {
                    save_token(index, token.clone(), cx);
                }
            }));
        }

        // the helper line: the error, "connected", or the link
        let helper = match &status {
            // the error
            Status::Error(message) => div()
                .text_color(crate::theme::hex(0xff7373))
                .child(message.clone()),
            Status::Success(identity, _) => {
                div().text_color(theme::white(0.92)).child(match identity {
                    Some(name) => format!("{} is connected as {name}.", provider.title),
                    None => format!("{} is connected.", provider.title),
                })
            }
            Status::Idle => {
                let url = provider.token_url;
                div()
                    .flex()
                    .text_color(theme::white(0.72))
                    .child("You can find your API Token\u{a0}")
                    .child(
                        div()
                            .id(SharedString::from(format!("{}-token-link", provider.id)))
                            .underline()
                            .when(nav::pointer_events(), |d| {
                                d.cursor_pointer()
                                    .on_click(move |_, _, cx| cx.open_url(url))
                            })
                            .child("here"),
                    )
                    .child(".")
            }
        };

        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .child(nav::elements::region_probe(&region))
            .child(checkbox)
            // the token row: the field takes the rest, Save 220px
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(theme::spacing(2.)))
                    .w_full()
                    .child(div().flex_1().min_w_0().children(field))
                    .child(div().flex_none().w(px(220.)).child(save)),
            )
            .child(
                helper
                    .text_size(px(crate::big_picture::components::copy_size::note(14.)))
                    .line_height(gpui::relative(1.4)),
            )
            .into_any_element()
    });
    settings_section(provider.title, text(provider.description), Some(content))
}
