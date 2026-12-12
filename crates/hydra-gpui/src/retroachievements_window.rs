//! The RetroAchievements connection window: a 600x640 modal window over the
//! main one (WindowKind::Dialog: the main window takes no input while it is
//! open), not resizable, with the username / password / Web API key form.
//! On Linux without the system's frame it is frameless with the 1px border
//! and the 34px window title bar (minimize, close) above the content, and
//! grows by them (602x675).
//! Submitting POSTs /profile/integrations/retroachievements/connect, saves
//! the key and the username in the preferences and tells the settings
//! card.

use std::cell::RefCell;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MotionDurationExt, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBounds, WindowKind,
    WindowOptions, actions, div, img, millis, prelude::FluentBuilder, px, size, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::{ApiError, Options};
use hydra_core::integrations::{
    RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT, RaStatus, ra_error_field, ra_error_key,
};
use serde_json::{Map, Value, json};

use crate::app::{self, tr, trans_part};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::text_field::{FieldTheme, field, text_state};
use crate::services::checkout::open_external;
use crate::services::prefs;
use crate::theme::{self, ease, hex};
use crate::ui_thread;

actions!(retroachievements_window, [FocusPrevious]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![gpui::KeyBinding::new(
        "shift-tab",
        FocusPrevious,
        Some("RaWindow"),
    )]
}

thread_local! {
    static OPEN: RefCell<Option<(AnyWindowHandle, Entity<RaWindow>)>> =
        const { RefCell::new(None) };
}

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Username,
    Password,
    WebApiKey,
}

pub struct RaWindow {
    username: Entity<EditableTextState>,
    password: Entity<EditableTextState>,
    web_api_key: Entity<EditableTextState>,
    password_revealed: bool,
    key_revealed: bool,
    initializing: bool,
    submitting: bool,
    password_error: Option<SharedString>,
    key_error: Option<SharedString>,
    form_error: Option<SharedString>,
    focus: FocusHandle,
    focused_once: bool,
    _subs: Vec<gpui::Subscription>,
}

/// Focus the open window, else create it.
pub fn open(cx: &mut App) {
    let open = OPEN.with(|o| o.borrow().clone());
    if let Some((window, _)) = open {
        if window.update(cx, |_, window, _| window.activate()).is_ok() {
            return;
        }
        OPEN.with(|o| o.borrow_mut().take());
    }
    // the window opens over the main one, modal (the platform takes the
    // focused window, the main one, as the parent)
    if crate::shell::main_window(cx).is_none() {
        return;
    }
    // the custom frame adds the border and the title bar; only it can
    // minimize
    let custom = crate::components::window_title_bar::has_custom_title_bar();
    let (width, height) = if custom {
        (
            CONTENT_WIDTH + BORDER_WIDTH * 2.,
            CONTENT_HEIGHT + crate::components::window_title_bar::HEIGHT + BORDER_WIDTH * 2.,
        )
    } else {
        (CONTENT_WIDTH, CONTENT_HEIGHT)
    };
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Hydra".into()),
            appears_transparent: custom,
            traffic_light_position: None,
        }),
        kind: WindowKind::Dialog,
        // not maximizable, not resizable, minimizable with the custom frame
        is_resizable: false,
        is_minimizable: custom,
        window_decorations: crate::services::prefs::window_decorations(),
        app_id: Some(crate::services::taskbar_identity::APP_ID.into()),
        ..Default::default()
    };
    let result = crate::services::taskbar_identity::open_window(cx, options, |window, cx| {
        window.on_window_should_close(cx, |_, cx| {
            OPEN.with(|o| o.borrow_mut().take());
            focus_main(cx);
            true
        });
        crate::services::analytics::watch(window, "window.retroachievements", cx);
        cx.new(|cx| RaWindow::new(window, cx))
    });
    match result {
        Ok(handle) => {
            if let Ok(entity) = handle.entity(cx) {
                OPEN.with(|o| *o.borrow_mut() = Some((handle.into(), entity.clone())));
                entity.update(cx, |w, cx| w.load_initial(cx));
            }
        }
        Err(error) => log::error!("RetroAchievements window: {error}"),
    }
}

/// Close the window (deferred: called from the window's own handlers, it
/// can't update itself), then give the main window the focus back.
pub fn close(cx: &mut App) {
    if let Some((window, _)) = OPEN.with(|o| o.borrow_mut().take()) {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| window.remove_window());
            focus_main(cx);
        });
    }
}

/// HYDRA_DEV_RA_WINDOW=<seconds>: the window opens that long after the
/// main one (once it has the focus, so it becomes the parent).
pub fn dev_hook(cx: &mut App) {
    let Some(seconds) = std::env::var("HYDRA_DEV_RA_WINDOW")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
    else {
        return;
    };
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs_f32(seconds))
            .await;
        let _ = cx.update(open);
    })
    .detach();
}

/// The custom title bar's minimize.
fn minimize(window: &mut Window) {
    window.minimize_window();
}

/// The main window gets the focus once the window is gone.
fn focus_main(cx: &mut App) {
    if let Some(main) = crate::shell::main_window(cx) {
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, _| window.activate());
        });
    }
}

/// The content's size and the custom frame's border.
const CONTENT_WIDTH: f32 = 600.;
const CONTENT_HEIGHT: f32 = 640.;
const BORDER_WIDTH: f32 = 1.;

/// The API's `message` from an error response.
pub fn api_message(error: &ApiError) -> Option<String> {
    match error {
        ApiError::Status {
            body: Some(body), ..
        } => body
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string),
        ApiError::Network(message) => Some(message.clone()),
        _ => None,
    }
}

impl RaWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let username = text_state(cx);
        let password = text_state(cx);
        let web_api_key = text_state(cx);
        let mut subs = Vec::new();
        for (state, which) in [
            (&username, Field::Username),
            (&password, Field::Password),
            (&web_api_key, Field::WebApiKey),
        ] {
            subs.push(
                cx.subscribe(state, move |w: &mut RaWindow, _, _: &TextChanged, cx| {
                    // typing clears that field's error and the form error
                    match which {
                        Field::Password => w.password_error = None,
                        Field::WebApiKey => w.key_error = None,
                        Field::Username => {}
                    }
                    w.form_error = None;
                    cx.notify();
                }),
            );
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        RaWindow {
            username,
            password,
            web_api_key,
            password_revealed: false,
            key_revealed: false,
            initializing: true,
            submitting: false,
            password_error: None,
            key_error: None,
            form_error: None,
            focus,
            focused_once: false,
            _subs: subs,
        }
    }

    fn text(&self, which: Field, cx: &App) -> String {
        match which {
            Field::Username => self.username.read(cx),
            Field::Password => self.password.read(cx),
            Field::WebApiKey => self.web_api_key.read(cx),
        }
        .as_str()
        .to_string()
    }

    /// Every field has text (trimmed); else Connect is disabled.
    fn filled(&self, cx: &App) -> bool {
        [Field::Username, Field::Password, Field::WebApiKey]
            .iter()
            .all(|f| !self.text(*f, cx).trim().is_empty())
    }

    fn busy(&self) -> bool {
        self.initializing || self.submitting
    }

    /// The saved username (the linked one first) and Web API key.
    fn load_initial(&mut self, cx: &mut Context<Self>) {
        let preferences = prefs::get();
        let saved = |key: &str| {
            preferences
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let saved_username = saved("retroAchievementsUsername");
        let saved_key = saved("retroAchievementsWebApiKey");
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "ra-window-status",
            move || {
                api.get(
                    RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT,
                    &[],
                    Options::default(),
                )
                .ok()
                .map(|v| RaStatus::parse(&v))
            },
            move |status, cx| {
                let _ = weak.update(cx, |w, cx| {
                    let username = status
                        .filter(|s| s.connected && !s.username.is_empty())
                        .map_or(saved_username, |s| s.username);
                    w.username.update(cx, |t, cx| t.emplace(&username, cx));
                    w.web_api_key.update(cx, |t, cx| t.emplace(&saved_key, cx));
                    w.initializing = false;
                    cx.notify();
                    // dev hook: the error states (no request is sent), after the
                    // fills' TextChanged events have cleared the errors
                    if std::env::var("HYDRA_DEV_RA_ERRORS").is_ok_and(|v| v == "1") {
                        let weak = cx.entity().downgrade();
                        cx.defer(move |cx| {
                            let _ = weak.update(cx, |w, cx| {
                                w.password_error = Some(t("retroachievements_invalid_password"));
                                w.key_error = Some(t("retroachievements_invalid_web_api_key"));
                                w.form_error = Some(t("retroachievements_connect_error"));
                                cx.notify();
                            });
                        });
                    }
                });
            },
        );
    }

    /// Connect the account.
    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy() || !self.filled(cx) {
            return;
        }
        self.submitting = true;
        self.password_error = None;
        self.key_error = None;
        self.form_error = None;
        cx.notify();
        let username = self.text(Field::Username, cx).trim().to_string();
        let password = self.text(Field::Password, cx);
        let web_api_key = self.text(Field::WebApiKey, cx).trim().to_string();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "ra-connect",
            move || {
                let result = api.post(
                    &format!("{RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT}/connect"),
                    &json!({
                        "username": username,
                        "password": password,
                        "webApiKey": web_api_key,
                        "deleteAchievements": false,
                    }),
                    Options::default(),
                );
                (result, username, web_api_key, password)
            },
            move |(result, username, web_api_key, password), cx| match result {
                Ok(integration) => {
                    let link_user = username.clone();
                    let status = RaStatus::parse(&integration);
                    let linked_name = if status.connected {
                        status.username
                    } else {
                        username
                    };
                    prefs::update(
                        Map::from_iter([
                            ("retroAchievementsWebApiKey".to_string(), json!(web_api_key)),
                            ("retroAchievementsUsername".to_string(), json!(linked_name)),
                        ]),
                        cx,
                    );
                    // the emulators' own RA sign-in (the form's username, its
                    // password only in the request)
                    let db = app::db();
                    std::thread::spawn(move || {
                        let http = hydra_emulators::emulation_saves::transfer_client();
                        hydra_emulators::ra_credentials::link(
                            &db,
                            &http,
                            &link_user,
                            &password,
                            hydra_core::config::app_version(),
                        );
                    });
                    // the settings card hears it, then the window closes
                    crate::pages::settings::integrations::on_retroachievements_connected(cx);
                    close(cx);
                }
                Err(error) => {
                    let message = api_message(&error);
                    let text = t(ra_error_key(message.as_deref()));
                    let _ = weak.update(cx, |w, cx| {
                        match ra_error_field(message.as_deref()) {
                            "password" => w.password_error = Some(text),
                            "webApiKey" => w.key_error = Some(text),
                            _ => w.form_error = Some(text),
                        }
                        w.submitting = false;
                        cx.notify();
                    });
                }
            },
        );
    }

    fn states(&self) -> [&Entity<EditableTextState>; 3] {
        [&self.username, &self.password, &self.web_api_key]
    }

    /// Tab / Shift+Tab between the three fields.
    fn move_focus(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let handles: Vec<FocusHandle> = self
            .states()
            .iter()
            .map(|s| s.read(cx).focus_handle(cx))
            .collect();
        let current = handles.iter().position(|h| h.is_focused(window));
        let next = match current {
            Some(i) => (i as isize + step).rem_euclid(3) as usize,
            None if step > 0 => 0,
            None => 2,
        };
        window.focus(&handles[next], cx);
    }

    /// text-field (theme "primary"): label, the 40px field, then the error
    /// or the hint.
    #[allow(clippy::too_many_arguments)]
    fn form_field(
        &self,
        id: &'static str,
        which: Field,
        label: SharedString,
        error: Option<SharedString>,
        hint: Option<AnyHint>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let state = match which {
            Field::Username => &self.username,
            Field::Password => &self.password,
            Field::WebApiKey => &self.web_api_key,
        };
        let secret = which != Field::Username;
        let revealed = match which {
            Field::Password => self.password_revealed,
            Field::WebApiKey => self.key_revealed,
            Field::Username => true,
        };
        let len = state.read(cx).as_str().chars().count();
        let mask = (secret && !revealed).then_some(len);
        let has_error = error.is_some();
        let input = field(
            id,
            state,
            label.clone(),
            FieldTheme::Primary,
            mask,
            !self.busy(),
            has_error,
        )
        .relative()
        .when(secret, |d| d.pr(px(33.)))
        .when(secret, |d| {
            d.child(
                div()
                    .id(SharedString::from(format!("{id}-reveal")))
                    .absolute()
                    .right(px(0.))
                    .top(px(2.))
                    .w(px(32.))
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |w: &mut RaWindow, _, _, cx| {
                        match which {
                            Field::Password => w.password_revealed = !w.password_revealed,
                            Field::WebApiKey => w.key_revealed = !w.key_revealed,
                            Field::Username => {}
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(icon(if revealed { "eye-closed-16" } else { "eye-16" }))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    ),
            )
        });
        let below = match (error, hint) {
            (Some(error), _) => Some(
                div()
                    .text_size(px(11.67))
                    .text_color(hex(theme::ERROR))
                    .child(error)
                    .into_any_element(),
            ),
            (None, Some(hint)) => Some(
                div()
                    .h(px(15.))
                    .flex()
                    .items_center()
                    .text_size(px(11.67))
                    .text_color(hex(theme::MUTED))
                    .child(hint.before)
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-hint")))
                            .cursor_pointer()
                            .underline()
                            .text_color(hex(0xc0c1c7))
                            .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                            .hover(|s| s.text_color(hex(theme::MUTED)))
                            .on_click(move |_, _, _| open_external(hint.url))
                            .child(hint.link),
                    )
                    .child(hint.after)
                    .into_any_element(),
            ),
            (None, None) => None,
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .h(px(19.))
                    .flex()
                    .items_center()
                    .text_color(hex(theme::MUTED))
                    .child(label),
            )
            .child(input)
            .children(below)
    }
}

/// The <small> hint: before / link / after (a string with one <0> tag).
struct AnyHint {
    before: String,
    link: String,
    after: String,
    url: &'static str,
}

impl Render for RaWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the username field takes focus once the window is up
        if !self.focused_once {
            self.focused_once = true;
            let handle = self.username.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        let busy = self.busy();
        let connect_disabled = busy || !self.filled(cx);
        let hint = tr("settings.retroachievements_web_api_key_hint").to_string();
        let username = self.form_field(
            "ra-username",
            Field::Username,
            t("retroachievements_username"),
            None,
            None,
            cx,
        );
        let password = self.form_field(
            "ra-password",
            Field::Password,
            t("retroachievements_password"),
            self.password_error.clone(),
            None,
            cx,
        );
        let key = self.form_field(
            "ra-web-api-key",
            Field::WebApiKey,
            t("retroachievements_web_api_key"),
            self.key_error.clone(),
            Some(AnyHint {
                before: trans_part(&hint, 0),
                link: trans_part(&hint, 1),
                after: trans_part(&hint, 2),
                url: "https://retroachievements.org/settings?tab=applications",
            }),
            cx,
        );
        let header = div()
            .flex()
            .gap(px(16.))
            .child(
                img(SharedString::from("icons/retroachievements.png"))
                    .size(px(40.))
                    .flex_none(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .h(px(33.))
                            .flex()
                            .items_center()
                            .text_size(px(24.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(t("retroachievements_connect_title")),
                    )
                    .child(
                        div()
                            .line_height(px(21.))
                            .text_color(hex(theme::BODY))
                            .child(t("retroachievements_description")),
                    ),
            );
        // only the text takes the pointer (create-touch); the icon follows
        // its hover
        let create = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                svg()
                    .path(icon("link-external-14"))
                    .size(px(14.))
                    .text_color(hex(0xc0c1c7))
                    .group_hover("ra-create", |s| s.text_color(hex(theme::MUTED))),
            )
            .child(
                div()
                    .id("ra-create-account")
                    .group("ra-create")
                    .cursor_pointer()
                    .on_click(|_, _, _| open_external("https://retroachievements.org"))
                    .h(px(19.))
                    .flex()
                    .items_center()
                    .underline()
                    .text_color(hex(0xc0c1c7))
                    .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                    .group_hover("ra-create", |s| s.text_color(hex(theme::MUTED)))
                    .child(t("retroachievements_create_account")),
            );
        let actions = div()
            .pt(px(8.))
            .flex()
            .justify_end()
            .gap(px(8.))
            .child(
                button("ra-cancel", ButtonTheme::Outline)
                    .label(t("cancel"))
                    .disabled(self.submitting)
                    .on_click(|_, _, cx| close(cx)),
            )
            .child(
                button("ra-connect", ButtonTheme::Primary)
                    .label(t("integration_connect"))
                    .disabled(connect_disabled)
                    .on_click(cx.listener(|w: &mut RaWindow, _, _, cx| w.submit(cx))),
            );
        div()
            .id("ra-window")
            .key_context("RaWindow")
            .track_focus(&self.focus)
            .on_action(cx.listener(
                |w: &mut RaWindow, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                    w.submit(cx)
                },
            ))
            .on_action(cx.listener(
                |w: &mut RaWindow, _: &gpui_elements::editable_text::actions::Tab, window, cx| {
                    w.move_focus(1, window, cx)
                },
            ))
            .on_action(
                cx.listener(|w: &mut RaWindow, _: &FocusPrevious, window, cx| {
                    w.move_focus(-1, window, cx)
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(hex(theme::DARK_BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .text_color(hex(theme::BODY))
            .map(theme::root_font)
            // the custom frame: the border and the window title bar
            .when(
                crate::components::window_title_bar::has_custom_title_bar(),
                |d| {
                    d.border_1().border_color(theme::border()).child(
                        crate::components::window_title_bar::window_title_bar(
                            "ra-title-bar",
                            |window, _| minimize(window),
                            |_, cx| close(cx),
                        ),
                    )
                },
            )
            .child(
                // __content
                div()
                    .id("ra-window-content")
                    .flex_1()
                    .min_h(px(0.))
                    .p(px(32.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .overflow_y_scroll()
                    .child(header)
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(username)
                            .child(password)
                            .child(key)
                            .children(self.form_error.clone().map(|e| {
                                div()
                                    .min_h(px(18.))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::ERROR))
                                    .child(e)
                            }))
                            .child(div().h(px(1.)).flex_none().bg(theme::border()))
                            .child(
                                div()
                                    .line_height(px(18.))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(t("retroachievements_emulator_note")),
                            )
                            .child(create)
                            .child(div().flex_1())
                            .child(actions),
                    ),
            )
    }
}
