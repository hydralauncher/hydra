use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, prelude::*, px,
};
use hydra_core::config::{self, Environment};
use serde_json::Value;

use super::{SettingsPage, group};
use crate::app::{self, tr, tr_with};
use crate::components::modal::{self, Confirm};
use crate::components::switch::switch;
use crate::components::toast;
use crate::theme::{self, hex};

pub(super) fn available(cx: &App) -> bool {
    let session = app::session(cx);
    let session = session.read(cx);
    let role = session
        .details
        .as_ref()
        .filter(|_| session.signed_in)
        .and_then(|user| user.get("role"))
        .and_then(Value::as_str);
    matches!(role, Some("TESTER" | "ADMIN"))
        || (config::can_switch_environment() && config::environment() == Environment::Staging)
}

fn name(environment: Environment) -> SharedString {
    match environment {
        Environment::Production => tr("settings.environment_production"),
        Environment::Staging => tr("settings.environment_staging"),
    }
}

fn restore_saved_environment() {
    if let Err(error) = config::save_environment(config::environment()) {
        log::error!("Failed to restore the environment: {error}");
    }
}

impl SettingsPage {
    fn shown_environment(&self) -> Environment {
        self.pending_environment.unwrap_or_else(config::environment)
    }

    fn revert_environment(&mut self, cx: &mut Context<Self>) {
        self.pending_environment = None;
        cx.notify();
    }

    fn apply_environment(&mut self, environment: Environment, cx: &mut Context<Self>) {
        match config::save_environment(environment) {
            Ok(()) => {
                let page = cx.entity().downgrade();
                let started = crate::services::app_update::restart_app(cx, move |cx| {
                    restore_saved_environment();
                    let _ = page.update(cx, |page, cx| page.revert_environment(cx));
                });
                if !started {
                    restore_saved_environment();
                    self.revert_environment(cx);
                }
            }
            Err(error) => {
                log::error!("Failed to save the environment: {error}");
                toast::error(tr("settings.environment_switch_failed"), cx);
                self.revert_environment(cx);
            }
        }
    }

    fn toggle_environment(&mut self, cx: &mut Context<Self>) {
        let environment = match self.shown_environment() {
            Environment::Production => Environment::Staging,
            Environment::Staging => Environment::Production,
        };
        self.pending_environment = Some(environment);
        cx.notify();
        let target = name(environment);
        let page = cx.entity().downgrade();
        let cancelled = page.clone();
        let mut confirm = Confirm::new(
            tr_with(
                "settings.environment_switch_title",
                &[("environment", target.as_ref().into())],
            ),
            tr_with(
                "settings.environment_switch_description",
                &[("environment", target.as_ref().into())],
            ),
            tr("settings.environment_switch_confirm"),
            tr("settings.cancel"),
            false,
            move |_, cx| {
                let _ = page.update(cx, |page, cx| page.apply_environment(environment, cx));
            },
        );
        confirm.on_cancel = Some(Box::new(move |_, cx| {
            let _ = cancelled.update(cx, |page, cx| page.revert_environment(cx));
        }));
        modal::confirm(confirm, cx);
    }

    pub(super) fn developer_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !available(cx) {
            return div().into_any_element();
        }
        let switchable = config::can_switch_environment();
        let api = config::api_url();
        let server = api
            .trim_end_matches('/')
            .trim_start_matches("https://")
            .to_string();
        let hint = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(theme::with_alpha(hex(theme::BODY), 0.6))
            .child(tr(if switchable {
                "settings.environment_hint"
            } else {
                "settings.environment_locked"
            }))
            .child(tr_with(
                "settings.environment_server",
                &[("server", server.into())],
            ));
        group(tr("settings.environment"))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        switch(
                            "settings-environment",
                            self.shown_environment() == Environment::Staging,
                            !switchable,
                        )
                        .when(switchable, |d| {
                            d.on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.toggle_environment(cx)
                            }))
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .min_h(px(21.))
                                    .text_color(hex(theme::BODY))
                                    .child(tr("settings.environment_use_staging")),
                            )
                            .child(hint),
                    ),
            )
            .into_any_element()
    }
}
