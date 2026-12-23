//! The debrid services (Real-Debrid, Premiumize, AllDebrid, TorBox):
//! collapsible provider sections (the chevron turns 200ms), the enable
//! checkbox and the API token checked against the provider before it is
//! saved.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Transformation, div, millis, prelude::*, px, radians, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::debrid::{self, AuthError, Provider};
use hydra_core::repacks::Downloader;
use serde_json::{Map, Value, json};

use super::{SettingsPage, group_title};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::text_field::{FieldTheme, password_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::services::checkout::open_external;
use crate::services::prefs;
use crate::theme::{self, Tween, ease, hex, white};
use crate::ui_thread;

/// The collapsed sections' `localStorage` key (the Electron app's)
const COLLAPSED_KEY: &str = "settings-collapsed-sections";

struct Spec {
    key: &'static str,
    downloader: Downloader,
    /// translation key stem: real_debrid / premiumize / alldebrid / torbox
    stem: &'static str,
    title: &'static str,
    url: &'static str,
    token_url: &'static str,
}

const SPECS: &[Spec] = &[
    Spec {
        key: "realDebrid",
        downloader: Downloader::RealDebrid,
        stem: "real_debrid",
        title: "debrid_provider_real_debrid",
        url: "https://real-debrid.com",
        token_url: "https://real-debrid.com/apitoken",
    },
    Spec {
        key: "premiumize",
        downloader: Downloader::Premiumize,
        stem: "premiumize",
        title: "debrid_provider_premiumize",
        url: "https://www.premiumize.me",
        token_url: "https://www.premiumize.me/account",
    },
    Spec {
        key: "allDebrid",
        downloader: Downloader::AllDebrid,
        stem: "alldebrid",
        title: "debrid_provider_alldebrid",
        url: "https://alldebrid.com",
        token_url: "https://alldebrid.com/apikeys/",
    },
    Spec {
        key: "torbox",
        downloader: Downloader::TorBox,
        stem: "torbox",
        title: "debrid_provider_torbox",
        url: "https://torbox.app",
        token_url: "https://torbox.app/settings",
    },
];

/// The form state that isn't stored yet: enabled without a saved token,
/// the token field, a check in flight, the chevron.
pub struct Form {
    enabled: Option<bool>,
    token: Entity<EditableTextState>,
    token_text: String,
    /// The token shows (the field's eye)
    token_visible: bool,
    busy: bool,
    chevron: Tween,
    _sub: gpui::Subscription,
}

pub type Forms = HashMap<&'static str, Form>;

fn token_key(spec: &Spec) -> &'static str {
    Provider::parse(spec.key)
        .map(Provider::token_key)
        .unwrap_or_default()
}

fn saved_token(spec: &Spec) -> String {
    prefs::get()
        .get(token_key(spec))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn collapsed_sections() -> Map<String, Value> {
    app::storage_get(COLLAPSED_KEY)
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn is_collapsed(spec: &Spec) -> bool {
    collapsed_sections()
        .get(spec.key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| saved_token(spec).is_empty())
}

/// "You can get your API token <0>here</0>" split around the link.
fn hint_parts() -> (String, String, String) {
    let text = tr("settings.debrid_api_token_hint").to_string();
    match (text.find("<0>"), text.find("</0>")) {
        (Some(open), Some(close)) if close > open => (
            text[..open].to_string(),
            text[open + 3..close].to_string(),
            text[close + 4..].to_string(),
        ),
        _ => (text, String::new(), String::new()),
    }
}

impl SettingsPage {
    fn debrid_form(&mut self, spec: &'static Spec, cx: &mut Context<Self>) -> &mut Form {
        if !self.debrid.contains_key(spec.key) {
            let token = text_state(cx);
            let saved = saved_token(spec);
            token.update(cx, |t, cx| t.emplace(&saved, cx));
            let key = spec.key;
            let sub = cx.subscribe(
                &token,
                move |page: &mut SettingsPage, state, _: &TextChanged, cx| {
                    let text = state.read(cx).as_str().to_string();
                    if let Some(f) = page.debrid.get_mut(key) {
                        f.token_text = text;
                    }
                    cx.notify();
                },
            );
            let open = if is_collapsed(spec) { 0.0 } else { 1.0 };
            self.debrid.insert(
                spec.key,
                Form {
                    enabled: None,
                    token,
                    token_text: saved,
                    token_visible: false,
                    busy: false,
                    chevron: Tween::new(open, 200.0, ease),
                    _sub: sub,
                },
            );
        }
        self.debrid.get_mut(spec.key).expect("debrid form")
    }

    fn enabled_of(&self, spec: &Spec) -> bool {
        self.debrid
            .get(spec.key)
            .and_then(|f| f.enabled)
            .unwrap_or_else(|| !saved_token(spec).is_empty())
    }

    fn debrid_collapse(&mut self, spec: &'static Spec, cx: &mut Context<Self>) {
        let mut stored = collapsed_sections();
        let current = is_collapsed(spec);
        stored.insert(spec.key.into(), json!(!current));
        app::storage_set(COLLAPSED_KEY, &Value::Object(stored).to_string());
        let form = self.debrid_form(spec, cx);
        form.chevron
            .set(if current { 1.0 } else { 0.0 }, Instant::now());
        cx.notify();
    }

    fn debrid_enable(&mut self, spec: &'static Spec, cx: &mut Context<Self>) {
        let enabled = self.enabled_of(spec);
        self.debrid_form(spec, cx).enabled = Some(!enabled);
        if enabled {
            // toggling off clears the saved token right away
            prefs::update(
                Map::from_iter([(token_key(spec).to_string(), Value::Null)]),
                cx,
            );
            let form = self.debrid_form(spec, cx);
            let token = form.token.clone();
            form.token_text.clear();
            token.update(cx, |t, cx| t.emplace("", cx));
        }
        cx.notify();
    }

    /// Checks the token with the provider, then saves it.
    fn debrid_save(&mut self, spec: &'static Spec, cx: &mut Context<Self>) {
        let Some(provider) = Provider::parse(spec.key) else {
            return;
        };
        let form = self.debrid_form(spec, cx);
        let token = form.token_text.trim().to_string();
        if token.is_empty() || form.busy {
            return;
        }
        form.busy = true;
        let (stem, key) = (spec.stem, spec.key);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "debrid-auth",
            {
                let token = token.clone();
                move || {
                    let client = hydra_store::http_client();
                    debrid::authenticate(
                        &client,
                        provider,
                        &token,
                        hydra_core::config::app_version(),
                    )
                }
            },
            move |result, cx| {
                match result {
                    Ok(name) => {
                        toast::show(
                            toast::Kind::Success,
                            tr(&format!("settings.{stem}_account_linked")),
                            Some(tr_with(
                                "settings.debrid_linked_message",
                                &[("username", name.as_str().into())],
                            )),
                            toast::DEFAULT_MS,
                            cx,
                        );
                        prefs::update(
                            Map::from_iter([(provider.token_key().to_string(), json!(token))]),
                            cx,
                        );
                        let _ = weak.update(cx, |page, _| {
                            if let Some(f) = page.debrid.get_mut(key) {
                                f.enabled = None;
                            }
                        });
                    }
                    Err(AuthError::FreeAccount(username)) => toast::error(
                        tr_with(
                            "settings.real_debrid_free_account_error",
                            &[("username", username.as_str().into())],
                        ),
                        cx,
                    ),
                    Err(AuthError::Invalid) => {
                        toast::error(tr("settings.debrid_invalid_token"), cx)
                    }
                }
                let _ = weak.update(cx, |page, cx| {
                    if let Some(f) = page.debrid.get_mut(key) {
                        f.busy = false;
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    pub(super) fn debrid_running(&self, now: Instant) -> bool {
        self.debrid.values().any(|f| f.chevron.running(now))
    }

    /// None with every service turned off.
    pub(super) fn debrid_panel(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (before, link, after) = hint_parts();
        let specs: Vec<&'static Spec> = SPECS
            .iter()
            .filter(|s| crate::services::features::downloader_enabled(s.downloader))
            .collect();
        let count = specs.len();
        if count == 0 {
            return None;
        }
        let mut sections = Vec::new();
        for (i, spec) in specs.into_iter().enumerate() {
            let collapsed = is_collapsed(spec);
            let linked = !saved_token(spec).is_empty();
            let enabled = self.enabled_of(spec);
            let form = self.debrid_form(spec, cx);
            let open_t = form.chevron.value(now);
            let busy = form.busy;
            let token_state = form.token.clone();
            let can_save = !form.token_text.trim().is_empty() && !busy;
            let token_len = form.token_text.chars().count();
            let token_visible = form.token_visible;
            let header = div()
                .pb(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id(SharedString::from(format!("debrid-collapse-{}", spec.key)))
                        .group("debrid-collapse")
                        .size(px(24.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(white(0.0))
                        .hover(|s| s.bg(white(0.1)))
                        .cursor_pointer()
                        .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                            page.debrid_collapse(spec, cx)
                        }))
                        .child(
                            svg()
                                .path(icon("chevron-right"))
                                .size(px(16.))
                                .text_color(white(0.7))
                                .group_hover("debrid-collapse", |s| s.text_color(white(0.9)))
                                .with_transformation(Transformation::rotate(radians(
                                    std::f32::consts::FRAC_PI_2 * open_t,
                                ))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(hex(theme::MUTED))
                        .child(tr(&format!("settings.{}", spec.title))),
                )
                .when(linked, |d| {
                    d.child(
                        svg()
                            .path(icon("check-circle-fill"))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    )
                });
            let body = (!collapsed).then(|| {
                let token_url = spec.token_url;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_color(hex(theme::BODY))
                                    .child(tr(&format!("settings.{}_description", spec.stem))),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("debrid-create-{}", spec.key)))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .on_click(move |_, _, _| open_external(spec.url))
                                    .child(
                                        svg()
                                            .path(icon("link-external"))
                                            .size(px(16.))
                                            .text_color(hex(theme::BODY)),
                                    )
                                    .child(div().text_color(hex(theme::BODY)).child(tr(&format!(
                                        "settings.create_{}_account",
                                        spec.stem
                                    )))),
                            ),
                    )
                    .child(
                        checkbox(
                            SharedString::from(format!("debrid-enable-{}", spec.key)),
                            enabled,
                            tr(&format!("settings.enable_{}", spec.stem)),
                            false,
                        )
                        .on_click(cx.listener(
                            move |page: &mut SettingsPage, _, _, cx| page.debrid_enable(spec, cx),
                        )),
                    )
                    .when(enabled, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_color(hex(theme::BODY))
                                        .child(tr("settings.api_token")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.))
                                        .child(
                                            password_field(
                                                SharedString::from(format!(
                                                    "debrid-token-{}",
                                                    spec.key
                                                )),
                                                &token_state,
                                                token_len,
                                                token_visible,
                                                tr("settings.api_token"),
                                                FieldTheme::Primary,
                                                {
                                                    let (page, key) =
                                                        (cx.entity().downgrade(), spec.key);
                                                    move |_, cx| {
                                                        let _ = page.update(cx, |page, cx| {
                                                            if let Some(f) =
                                                                page.debrid.get_mut(key)
                                                            {
                                                                f.token_visible = !f.token_visible;
                                                            }
                                                            cx.notify();
                                                        });
                                                    }
                                                },
                                            )
                                            .flex_1(),
                                        )
                                        .child(
                                            button(
                                                SharedString::from(format!(
                                                    "debrid-save-{}",
                                                    spec.key
                                                )),
                                                ButtonTheme::Primary,
                                            )
                                            .flex_none()
                                            .disabled(!can_save)
                                            .label(tr("settings.save_changes"))
                                            .on_click(
                                                cx.listener(
                                                    move |page: &mut SettingsPage, _, _, cx| {
                                                        page.debrid_save(spec, cx)
                                                    },
                                                ),
                                            ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .text_size(px(11.67))
                                        .text_color(hex(theme::BODY))
                                        .child(before.clone())
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "debrid-hint-{}",
                                                    spec.key
                                                )))
                                                .underline()
                                                .cursor_pointer()
                                                .on_click(move |_, _, _| open_external(token_url))
                                                .child(link.clone()),
                                        )
                                        .child(after.clone()),
                                ),
                        )
                    })
            });
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .when(!collapsed && i + 1 < count, |d| d.pb(px(24.)))
                    .child(header)
                    .children(body)
                    .into_any_element(),
            );
        }
        let _ = millis;
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .pt(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .map(super::group_box)
                        .child(group_title(tr("settings.debrid_services")))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .text_color(hex(theme::BODY))
                                        .child(tr("settings.debrid_description")),
                                )
                                .children(sections),
                        ),
                )
                .into_any_element(),
        )
    }
}
